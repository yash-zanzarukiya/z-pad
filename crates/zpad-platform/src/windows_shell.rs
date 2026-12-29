//! Windows native shell: real CreateNamedPipeW single-instance IPC, system tray,
//! DWM dark/light & backdrop sync, IsIconic-safe bring-to-front, and CREATE_NO_WINDOW autostart.

use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::Duration;

const PIPE_NAME: &str = r"\\.\pipe\zpad-gpui-single-instance-v2";
const MUTEX_NAME: &str = "Local\\ZPadGPUI_SingleInstance_v2";

#[derive(Debug, Clone)]
pub enum ShellEvent {
    ShowPanel,
    OpenFile(PathBuf),
    QuitRequested,
}

fn parse_ipc_line(line: &str) -> Option<ShellEvent> {
    let line = line.trim_end_matches(['\r', '\n']);
    if let Some(path) = line.strip_prefix("OPEN:") {
        let p = PathBuf::from(path.trim());
        if !p.as_os_str().is_empty() {
            return Some(ShellEvent::OpenFile(p));
        }
        None
    } else if line.trim() == "SHOW" {
        Some(ShellEvent::ShowPanel)
    } else {
        None
    }
}

/// Checks single-instance ownership.
/// Returns `true` if this process is the primary instance, or `false` after forwarding
/// `startup_file` (if any) to the already-running instance via named pipe.
pub fn ensure_single_instance(startup_file: Option<&PathBuf>, tx: Sender<ShellEvent>) -> bool {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Foundation::{
            CloseHandle, ERROR_ALREADY_EXISTS, ERROR_PIPE_CONNECTED, GetLastError,
            INVALID_HANDLE_VALUE,
        };
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_OVERLAPPED, PIPE_ACCESS_INBOUND, ReadFile,
        };
        use windows_sys::Win32::System::Pipes::{
            ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
            PIPE_TYPE_BYTE, PIPE_WAIT,
        };
        use windows_sys::Win32::System::Threading::CreateMutexW;

        let mutex_wide: Vec<u16> = MUTEX_NAME.encode_utf16().chain(std::iter::once(0)).collect();
        let handle = unsafe { CreateMutexW(std::ptr::null(), 1, mutex_wide.as_ptr()) };
        if handle.is_null() {
            return true;
        }
        let already_exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        if already_exists {
            let payload = match startup_file {
                Some(p) => format!("OPEN:{}\n", p.display()),
                None => "SHOW\n".to_string(),
            };
            // Retry briefly in case primary instance is still creating pipe
            for _ in 0..10 {
                if let Ok(mut pipe) = std::fs::OpenOptions::new().write(true).open(PIPE_NAME) {
                    let _ = pipe.write_all(payload.as_bytes());
                    let _ = pipe.flush();
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            unsafe { CloseHandle(handle) };
            return false;
        }

        // Keep mutex owned for process lifetime
        let _ = handle;

        std::thread::spawn(move || {
            let pipe_wide: Vec<u16> = PIPE_NAME.encode_utf16().chain(std::iter::once(0)).collect();
            let _ = FILE_FLAG_OVERLAPPED;
            loop {
                let pipe = unsafe {
                    CreateNamedPipeW(
                        pipe_wide.as_ptr(),
                        PIPE_ACCESS_INBOUND,
                        PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                        1,
                        0,
                        4096,
                        0,
                        std::ptr::null(),
                    )
                };
                if pipe == INVALID_HANDLE_VALUE {
                    std::thread::sleep(Duration::from_millis(500));
                    continue;
                }

                let connected = unsafe { ConnectNamedPipe(pipe, std::ptr::null_mut()) } != 0
                    || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED;

                if connected {
                    let mut collected = Vec::new();
                    let mut buf = [0u8; 1024];
                    loop {
                        let mut read = 0u32;
                        let ok = unsafe {
                            ReadFile(
                                pipe,
                                buf.as_mut_ptr(),
                                buf.len() as u32,
                                &mut read,
                                std::ptr::null_mut(),
                            )
                        };
                        if ok == 0 || read == 0 {
                            break;
                        }
                        collected.extend_from_slice(&buf[..read as usize]);
                        if collected.len() > 64 * 1024 {
                            break;
                        }
                    }

                    let text = String::from_utf8_lossy(&collected);
                    for line in text.lines() {
                        if let Some(ev) = parse_ipc_line(line) {
                            match ev {
                                ShellEvent::OpenFile(p) => {
                                    if p.is_file() {
                                        let _ = tx.send(ShellEvent::OpenFile(p));
                                    }
                                }
                                other => {
                                    let _ = tx.send(other);
                                }
                            }
                        }
                    }
                    unsafe { DisconnectNamedPipe(pipe) };
                }

                unsafe { CloseHandle(pipe) };
            }
        });

        true
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (startup_file, tx);
        true
    }
}

/// Applies Windows 11 dark/light DWM chrome mode (and optional Mica backdrop).
#[cfg(target_os = "windows")]
pub fn apply_window_theme(hwnd_raw: isize, is_dark: bool) {
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute,
    };

    let hwnd = hwnd_raw as *mut core::ffi::c_void;
    let dark_val: i32 = if is_dark { 1 } else { 0 };
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&dark_val as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        );
    }
}

/// Checks if the given window rectangle intersects any active monitor work area.
#[cfg(target_os = "windows")]
pub fn is_rect_on_screen(x: f32, y: f32, w: f32, h: f32) -> bool {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromRect};

    if w < 300.0 || h < 200.0 || x < -10_000.0 || y < -10_000.0 {
        return false;
    }
    let rect = RECT {
        left: x as i32,
        top: y as i32,
        right: (x + w) as i32,
        bottom: (y + h) as i32,
    };
    let hmon = unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONULL) };
    !hmon.is_null()
}

#[cfg(not(target_os = "windows"))]
pub fn is_rect_on_screen(_x: f32, _y: f32, w: f32, h: f32) -> bool {
    w >= 300.0 && h >= 200.0
}

/// Brings window to front without un-maximizing an already-maximized window.
#[cfg(target_os = "windows")]
pub fn bring_to_front(hwnd_raw: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsIconic, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
    };

    let hwnd = hwnd_raw as *mut core::ffi::c_void;
    unsafe {
        if IsIconic(hwnd) != 0 {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        } else {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Registers the current executable in HKCU Run on first release run only (no console flash).
#[cfg(target_os = "windows")]
pub fn ensure_release_autostart(marker_path: &std::path::Path) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    if !crate::should_initialize_autostart(marker_path) {
        return;
    }
    if let Ok(exe) = std::env::current_exe() {
        let value = format!("\"{}\"", exe.display());
        let ok = std::process::Command::new("reg")
            .args([
                "add",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                "ZPad",
                "/t",
                "REG_SZ",
                "/d",
                &value,
                "/f",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .is_ok_and(|s| s.success());
        if ok {
            let _ = crate::mark_autostart_initialized(marker_path);
        }
    }
}

/// Creates a Windows system tray icon with Open / Quit menu entries and an optional PNG icon.
/// Returns the `TrayIcon` handle, which must remain alive on the main UI thread.
#[cfg(target_os = "windows")]
pub fn start_system_tray(
    tx: Sender<ShellEvent>,
    icon_png_bytes: Option<&[u8]>,
) -> anyhow::Result<tray_icon::TrayIcon> {
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    let menu = Menu::new();
    let open_item = MenuItem::with_id("open", "Open Z Pad", true, None);
    let sep = PredefinedMenuItem::separator();
    let quit_item = MenuItem::with_id("quit", "Quit", true, None);
    let _ = menu.append(&open_item);
    let _ = menu.append(&sep);
    let _ = menu.append(&quit_item);

    let mut builder = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("Z Pad");

    if let Some(bytes) = icon_png_bytes
        && let Ok(img) = image::load_from_memory(bytes)
    {
        let rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();
        if let Ok(icon) = tray_icon::Icon::from_rgba(rgba.into_raw(), w, h) {
            builder = builder.with_icon(icon);
        }
    }

    let tray = builder.build()?;

    let tx_menu = tx.clone();
    std::thread::spawn(move || {
        let menu_rx = MenuEvent::receiver();
        let tray_rx = TrayIconEvent::receiver();
        loop {
            while let Ok(ev) = menu_rx.try_recv() {
                match ev.id.0.as_str() {
                    "open" => {
                        let _ = tx_menu.send(ShellEvent::ShowPanel);
                    }
                    "quit" => {
                        let _ = tx_menu.send(ShellEvent::QuitRequested);
                    }
                    _ => {}
                }
            }
            while let Ok(ev) = tray_rx.try_recv() {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = ev
                {
                    let _ = tx.send(ShellEvent::ShowPanel);
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    });

    Ok(tray)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_ipc_line_handles_spaces_crlf_and_show() {
        match parse_ipc_line("OPEN:C:\\My Notes\\draft file.md\r\n") {
            Some(ShellEvent::OpenFile(p)) => {
                assert_eq!(p, PathBuf::from(r"C:\My Notes\draft file.md"));
            }
            other => panic!("unexpected event: {other:?}"),
        }
        assert!(matches!(parse_ipc_line("SHOW\r\n"), Some(ShellEvent::ShowPanel)));
        assert!(parse_ipc_line("OPEN:   \r\n").is_none());
        assert!(parse_ipc_line("UNKNOWN").is_none());
    }
}
