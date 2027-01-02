//! Windows native shell: real CreateNamedPipeW single-instance IPC, system tray,
//! DWM dark/light sync, IsIconic-safe bring-to-front, and monitor bounds checks.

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
                                    if !p.is_dir() {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowToggleResult {
    Shown,
    Hidden,
}

/// Ensures a non-maximized, non-minimized window lies on an active monitor before showing.
#[cfg(target_os = "windows")]
unsafe fn ensure_window_on_screen(hwnd: *mut core::ffi::c_void) {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL, MONITORINFO,
        MonitorFromRect,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowRect, IsIconic, IsZoomed, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
    };

    unsafe {
        if IsIconic(hwnd) != 0 || IsZoomed(hwnd) != 0 {
            return;
        }
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return;
        }
        if !MonitorFromRect(&rect, MONITOR_DEFAULTTONULL).is_null() {
            return;
        }
        let hmon = MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !hmon.is_null() && GetMonitorInfoW(hmon, &mut info) != 0 {
            let work = info.rcWork;
            let w = (rect.right - rect.left).max(320);
            let h = (rect.bottom - rect.top).max(240);
            let x = work.left + ((work.right - work.left) - w) / 2;
            let y = work.top + ((work.bottom - work.top) - h) / 2;
            let _ = SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                x,
                y,
                0,
                0,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSIZE,
            );
        }
    }
}

/// Brings window to front without un-maximizing an already-maximized window
/// and without synthesizing `VK_MENU` via `SendInput`.
#[cfg(target_os = "windows")]
pub fn bring_to_front(hwnd_raw: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowPlacement, IsIconic, IsWindowVisible, IsZoomed, SW_RESTORE, SW_SHOW,
        SW_SHOWMAXIMIZED, SetForegroundWindow, ShowWindow, WINDOWPLACEMENT, WPF_RESTORETOMAXIMIZED,
    };

    let hwnd = hwnd_raw as *mut core::ffi::c_void;
    unsafe {
        if IsIconic(hwnd) != 0 {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        } else if IsWindowVisible(hwnd) == 0 {
            let mut placement = WINDOWPLACEMENT {
                length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            let restore_max = IsZoomed(hwnd) != 0
                || (GetWindowPlacement(hwnd, &mut placement) != 0
                    && (placement.showCmd == SW_SHOWMAXIMIZED as u32
                        || (placement.flags & WPF_RESTORETOMAXIMIZED) != 0));
            if restore_max {
                let _ = ShowWindow(hwnd, SW_SHOWMAXIMIZED);
            } else {
                ensure_window_on_screen(hwnd);
                let _ = ShowWindow(hwnd, SW_SHOW);
            }
        }
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Toggles the window from live OS state:
/// - Visible, not minimized, and currently focused -> hide to system tray.
/// - Otherwise (hidden in tray, minimized, or unfocused behind another window) -> bring to front.
#[cfg(target_os = "windows")]
pub fn toggle_window(hwnd_raw: isize) -> WindowToggleResult {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GA_ROOT, GetAncestor, GetForegroundWindow, IsIconic, IsWindowVisible, SW_HIDE, ShowWindow,
    };

    let hwnd = hwnd_raw as *mut core::ffi::c_void;
    unsafe {
        let visible = IsWindowVisible(hwnd) != 0;
        let iconic = IsIconic(hwnd) != 0;
        let fg = GetForegroundWindow();
        let focused =
            visible && !iconic && (fg == hwnd || (!fg.is_null() && GetAncestor(fg, GA_ROOT) == hwnd));
        if focused {
            let _ = ShowWindow(hwnd, SW_HIDE);
            WindowToggleResult::Hidden
        } else {
            bring_to_front(hwnd_raw);
            WindowToggleResult::Shown
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn toggle_window(_hwnd_raw: isize) -> WindowToggleResult {
    WindowToggleResult::Shown
}

/// Hides the window to the system tray.
#[cfg(target_os = "windows")]
pub fn hide_window(hwnd_raw: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindow};

    let hwnd = hwnd_raw as *mut core::ffi::c_void;
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

#[cfg(not(target_os = "windows"))]
pub fn hide_window(_hwnd_raw: isize) {}

/// Restores a maximized window and centers it at the given logical size on its current monitor.
#[cfg(target_os = "windows")]
pub fn reset_window_rect(hwnd_raw: isize, logical_w: f32, logical_h: f32, scale_factor: f32) {
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsZoomed, SW_RESTORE, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, ShowWindow,
    };

    let hwnd = hwnd_raw as *mut core::ffi::c_void;
    let sf = scale_factor.max(0.5);
    unsafe {
        if IsZoomed(hwnd) != 0 {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !hmon.is_null() && GetMonitorInfoW(hmon, &mut info) != 0 {
            let work = info.rcWork;
            let work_w = (work.right - work.left).max(320);
            let work_h = (work.bottom - work.top).max(240);
            let phys_w = (logical_w * sf).round().clamp(320.0, work_w as f32) as i32;
            let phys_h = (logical_h * sf).round().clamp(240.0, work_h as f32) as i32;
            let x = work.left + (work_w - phys_w) / 2;
            let y = work.top + (work_h - phys_h) / 2;
            let _ = SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                x,
                y,
                phys_w,
                phys_h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn reset_window_rect(_hwnd_raw: isize, _logical_w: f32, _logical_h: f32, _scale_factor: f32) {}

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
