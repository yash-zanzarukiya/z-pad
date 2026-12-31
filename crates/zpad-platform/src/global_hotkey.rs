//! Global OS hotkey manager.
//!
//! Windows backend uses `RegisterHotKey` / `UnregisterHotKey` on a dedicated
//! OS thread with `hWnd = NULL`, `MOD_NOREPEAT`, and a `GetMessageW` loop.
//! Clean shutdown posts `WM_QUIT` via `PostThreadMessageW` after ensuring the
//! worker thread's message queue exists.

use zpad_core::{GlobalHotkeyAction, GlobalHotkeyChord, HotkeyError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlobalHotkeyEvent {
    pub action: GlobalHotkeyAction,
}

/// Deep handle owning the background global hotkey registration thread/session.
/// Dropping cleanly unregisters every active hotkey and joins the worker thread.
pub struct GlobalHotkeyManager {
    #[cfg(target_os = "windows")]
    inner: windows_impl::WindowsHotkeyThread,
}

impl GlobalHotkeyManager {
    pub fn start(on_trigger: impl Fn(GlobalHotkeyEvent) + Send + 'static) -> anyhow::Result<Self> {
        #[cfg(target_os = "windows")]
        {
            Ok(Self {
                inner: windows_impl::WindowsHotkeyThread::start(on_trigger)?,
            })
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = on_trigger;
            Ok(Self {})
        }
    }

    pub fn set_binding(
        &self,
        action: GlobalHotkeyAction,
        chord: Option<GlobalHotkeyChord>,
    ) -> Result<(), HotkeyError> {
        #[cfg(target_os = "windows")]
        {
            self.inner.set_binding(action, chord)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (action, chord);
            Err(HotkeyError::PlatformUnsupported)
        }
    }

    pub fn reregister_all(&self) -> Vec<(GlobalHotkeyAction, HotkeyError)> {
        #[cfg(target_os = "windows")]
        {
            self.inner.reregister_all()
        }
        #[cfg(not(target_os = "windows"))]
        {
            Vec::new()
        }
    }
}

#[cfg(target_os = "windows")]
mod windows_impl {
    use super::*;
    use std::collections::{HashMap, VecDeque};
    use std::ptr;
    use std::sync::{Arc, Mutex, mpsc};
    use std::thread::JoinHandle;
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey, UnregisterHotKey,
        VK_BACK, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_HOME, VK_INSERT, VK_LEFT,
        VK_NEXT, VK_OEM_1, VK_OEM_2, VK_OEM_3, VK_OEM_4, VK_OEM_5, VK_OEM_6, VK_OEM_7,
        VK_OEM_COMMA, VK_OEM_MINUS, VK_OEM_PERIOD, VK_OEM_PLUS, VK_PRIOR, VK_RETURN, VK_RIGHT,
        VK_SPACE, VK_TAB, VK_UP,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, WM_APP, WM_HOTKEY,
        WM_QUIT,
    };

    const WM_APP_CMD: u32 = WM_APP + 1;
    const ERROR_HOTKEY_ALREADY_REGISTERED: u32 = 1409;

    const fn action_to_id(action: GlobalHotkeyAction) -> i32 {
        match action {
            GlobalHotkeyAction::ToggleWindow => 1,
        }
    }

    const fn id_to_action(id: usize) -> Option<GlobalHotkeyAction> {
        match id {
            1 => Some(GlobalHotkeyAction::ToggleWindow),
            _ => None,
        }
    }

    pub(crate) fn chord_to_win32(chord: &GlobalHotkeyChord) -> Result<(u32, u32), HotkeyError> {
        let mut mods = MOD_NOREPEAT;
        if chord.ctrl {
            mods |= MOD_CONTROL;
        }
        if chord.alt {
            mods |= MOD_ALT;
        }
        if chord.shift {
            mods |= MOD_SHIFT;
        }
        if chord.meta {
            mods |= MOD_WIN;
        }
        let vk = vk_for_key(&chord.key)
            .ok_or_else(|| HotkeyError::InvalidChord(format!("unsupported key '{}'", chord.key)))?;
        Ok((mods, vk))
    }

    pub(crate) fn vk_for_key(key: &str) -> Option<u32> {
        if key.len() == 1 {
            let b = key.as_bytes()[0];
            if b.is_ascii_uppercase() || b.is_ascii_digit() {
                return Some(b as u32);
            }
            return None;
        }

        if let Some(num) = key.strip_prefix('F')
            && let Ok(n) = num.parse::<u8>()
            && (1..=24).contains(&n)
        {
            return Some(VK_F1 as u32 + (n as u32 - 1));
        }

        let vk = match key {
            "Space" => VK_SPACE,
            "Enter" => VK_RETURN,
            "Tab" => VK_TAB,
            "Escape" => VK_ESCAPE,
            "Backspace" => VK_BACK,
            "Delete" => VK_DELETE,
            "Insert" => VK_INSERT,
            "Home" => VK_HOME,
            "End" => VK_END,
            "PageUp" => VK_PRIOR,
            "PageDown" => VK_NEXT,
            "Up" => VK_UP,
            "Down" => VK_DOWN,
            "Left" => VK_LEFT,
            "Right" => VK_RIGHT,
            "Backquote" => VK_OEM_3,
            "Minus" => VK_OEM_MINUS,
            "Equal" => VK_OEM_PLUS,
            "BracketLeft" => VK_OEM_4,
            "BracketRight" => VK_OEM_6,
            "Backslash" => VK_OEM_5,
            "Semicolon" => VK_OEM_1,
            "Quote" => VK_OEM_7,
            "Comma" => VK_OEM_COMMA,
            "Period" => VK_OEM_PERIOD,
            "Slash" => VK_OEM_2,
            _ => return None,
        };
        Some(vk as u32)
    }

    enum Command {
        SetBinding {
            action: GlobalHotkeyAction,
            chord: Option<GlobalHotkeyChord>,
            reply: mpsc::SyncSender<Result<(), HotkeyError>>,
        },
        ReregisterAll {
            reply: mpsc::SyncSender<Vec<(GlobalHotkeyAction, HotkeyError)>>,
        },
    }

    fn register_chord(action: GlobalHotkeyAction, chord: &GlobalHotkeyChord) -> Result<(), HotkeyError> {
        let (mods, vk) = chord_to_win32(chord)?;
        let id = action_to_id(action);
        let ok = unsafe { RegisterHotKey(ptr::null_mut(), id, mods, vk) };
        if ok != 0 {
            return Ok(());
        }
        let code = unsafe { GetLastError() };
        if code == ERROR_HOTKEY_ALREADY_REGISTERED {
            Err(HotkeyError::AlreadyRegistered(chord.clone()))
        } else {
            Err(HotkeyError::OsError {
                code,
                message: format!("RegisterHotKey failed for '{chord}'"),
            })
        }
    }

    fn unregister_action(action: GlobalHotkeyAction) {
        let id = action_to_id(action);
        unsafe {
            let _ = UnregisterHotKey(ptr::null_mut(), id);
        }
    }

    pub struct WindowsHotkeyThread {
        thread_id: u32,
        commands: Arc<Mutex<VecDeque<Command>>>,
        join: Option<JoinHandle<()>>,
    }

    impl WindowsHotkeyThread {
        pub fn start(
            on_trigger: impl Fn(GlobalHotkeyEvent) + Send + 'static,
        ) -> anyhow::Result<Self> {
            let commands: Arc<Mutex<VecDeque<Command>>> = Arc::new(Mutex::new(VecDeque::new()));
            let worker_cmds = Arc::clone(&commands);
            let (ready_tx, ready_rx) = mpsc::sync_channel::<u32>(1);

            let join = std::thread::Builder::new()
                .name("zpad-global-hotkey".to_string())
                .spawn(move || {
                    let mut msg = unsafe { std::mem::zeroed::<MSG>() };
                    // Force Win32 message queue creation before exposing thread ID to callers.
                    unsafe {
                        let _ = PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_NOREMOVE);
                    }
                    let tid = unsafe { GetCurrentThreadId() };
                    let _ = ready_tx.send(tid);

                    let mut active: HashMap<GlobalHotkeyAction, GlobalHotkeyChord> = HashMap::new();

                    loop {
                        let ret = unsafe { GetMessageW(&mut msg, ptr::null_mut(), 0, 0) };
                        if ret <= 0 {
                            break;
                        }
                        if msg.message == WM_HOTKEY {
                            if let Some(action) = id_to_action(msg.wParam) {
                                on_trigger(GlobalHotkeyEvent { action });
                            }
                        } else if msg.message == WM_APP_CMD {
                            drain_commands(&worker_cmds, &mut active);
                        }
                    }

                    for action in active.keys().copied() {
                        unregister_action(action);
                    }
                })?;

            let thread_id = ready_rx
                .recv()
                .map_err(|e| anyhow::anyhow!("global hotkey thread failed to start: {e}"))?;

            Ok(Self {
                thread_id,
                commands,
                join: Some(join),
            })
        }

        fn send_command(&self, cmd: Command) -> bool {
            let Ok(mut queue) = self.commands.lock() else {
                return false;
            };
            queue.push_back(cmd);
            drop(queue);
            unsafe { PostThreadMessageW(self.thread_id, WM_APP_CMD, 0, 0) != 0 }
        }

        pub fn set_binding(
            &self,
            action: GlobalHotkeyAction,
            chord: Option<GlobalHotkeyChord>,
        ) -> Result<(), HotkeyError> {
            let (reply_tx, reply_rx) = mpsc::sync_channel(1);
            if !self.send_command(Command::SetBinding {
                action,
                chord,
                reply: reply_tx,
            }) {
                return Err(HotkeyError::OsError {
                    code: unsafe { GetLastError() },
                    message: "hotkey worker thread is not running".to_string(),
                });
            }
            reply_rx.recv().map_err(|_| HotkeyError::OsError {
                code: 0,
                message: "hotkey worker thread exited before replying".to_string(),
            })?
        }

        pub fn reregister_all(&self) -> Vec<(GlobalHotkeyAction, HotkeyError)> {
            let (reply_tx, reply_rx) = mpsc::sync_channel(1);
            if !self.send_command(Command::ReregisterAll { reply: reply_tx }) {
                return Vec::new();
            }
            reply_rx.recv().unwrap_or_default()
        }
    }

    fn drain_commands(
        commands: &Mutex<VecDeque<Command>>,
        active: &mut HashMap<GlobalHotkeyAction, GlobalHotkeyChord>,
    ) {
        loop {
            let next = commands.lock().ok().and_then(|mut q| q.pop_front());
            let Some(cmd) = next else {
                break;
            };
            match cmd {
                Command::SetBinding {
                    action,
                    chord,
                    reply,
                } => {
                    let result = match chord {
                        None => {
                            if active.remove(&action).is_some() {
                                unregister_action(action);
                            }
                            Ok(())
                        }
                        Some(new_chord) => {
                            if active.get(&action) == Some(&new_chord) {
                                Ok(())
                            } else {
                                // Validate key mapping before touching the existing registration.
                                if let Err(e) = chord_to_win32(&new_chord) {
                                    Err(e)
                                } else {
                                    let prev = active.remove(&action);
                                    if prev.is_some() {
                                        unregister_action(action);
                                    }
                                    match register_chord(action, &new_chord) {
                                        Ok(()) => {
                                            active.insert(action, new_chord);
                                            Ok(())
                                        }
                                        Err(err) => {
                                            // Restore previous working binding if rollback succeeds.
                                            if let Some(old_chord) = prev
                                                && register_chord(action, &old_chord).is_ok()
                                            {
                                                active.insert(action, old_chord);
                                            }
                                            Err(err)
                                        }
                                    }
                                }
                            }
                        }
                    };
                    let _ = reply.send(result);
                }
                Command::ReregisterAll { reply } => {
                    let mut errors = Vec::new();
                    let snapshot: Vec<(GlobalHotkeyAction, GlobalHotkeyChord)> = active
                        .iter()
                        .map(|(a, c)| (*a, c.clone()))
                        .collect();
                    for (action, chord) in snapshot {
                        unregister_action(action);
                        if let Err(err) = register_chord(action, &chord) {
                            active.remove(&action);
                            errors.push((action, err));
                        }
                    }
                    let _ = reply.send(errors);
                }
            }
        }
    }

    impl Drop for WindowsHotkeyThread {
        fn drop(&mut self) {
            unsafe {
                let _ = PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
            }
            if let Some(join) = self.join.take() {
                let _ = join.join();
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn chord_to_win32_maps_alt_l_with_norepeat() {
            let chord = GlobalHotkeyChord::parse("Alt+L").unwrap();
            let (mods, vk) = chord_to_win32(&chord).unwrap();
            assert_eq!(mods, MOD_ALT | MOD_NOREPEAT);
            assert_eq!(vk, b'L' as u32);
        }

        #[test]
        fn vk_maps_function_and_named_keys() {
            assert_eq!(vk_for_key("F1"), Some(VK_F1 as u32));
            assert_eq!(vk_for_key("F12"), Some(VK_F1 as u32 + 11));
            assert_eq!(vk_for_key("Space"), Some(VK_SPACE as u32));
            assert_eq!(vk_for_key("Backquote"), Some(VK_OEM_3 as u32));
            assert_eq!(vk_for_key("Unknown"), None);
        }
    }
}
