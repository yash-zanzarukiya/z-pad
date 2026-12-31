# Global Hotkey System Research for Z Pad (Rust + GPUI 0.3, Windows-First)

> **Date:** 2026-12-31  
> **Target stack:** `gpui-kit 1.2.0` (`gpui = "=0.3.0"`), `windows-sys 0.61.2`, `windows 0.61`, `tray-icon 0.29.0` (`muda 0.22.3`), `raw-window-handle 0.6`, Rust edition `2024`.  
> **Scope:** Primary-source audit of Windows global hotkey architectures, `tauri-apps/global-hotkey`, production desktop apps, Rust crates, Win32 API edge cases, GPUI 0.3.0 integration, cross-platform extensibility (macOS/Linux), and a deep-module design for `z-pad`.

---

## 1. Executive Recommendation

**Use direct Win32 `RegisterHotKey` / `UnregisterHotKey` via the already-present `windows-sys 0.61` dependency, hosted on a dedicated OS thread with its own `GetMessageW` loop and `hWnd = NULL`, paired with `async-channel` for ~0 ms wakeup into GPUI's foreground executor.**

Do **not** re-add `tauri-apps/global-hotkey` and do **not** use a low-level keyboard hook (`WH_KEYBOARD_LL`) by default.

### Rationale

1. **Zero new runtime crates for Windows:** `z-pad` already pins `windows-sys 0.61` in `Cargo.toml`. Adding a single feature flag (`Win32_UI_Input_KeyboardAndMouse`) exposes `RegisterHotKey`, `UnregisterHotKey`, and `MOD_NOREPEAT` with zero extra transitive dependencies, zero `keyboard-types` mapping mismatch, and full control over error codes (`ERROR_HOTKEY_ALREADY_REGISTERED = 1409`), shutdown, and re-registration.
2. **Thread isolation avoids GPUI event-loop coupling:** `RegisterHotKey` has strict thread affinity — `WM_HOTKEY` is delivered only to the thread that registered it (or the thread owning `hWnd`). GPUI 0.3.0 owns the main thread's `GetMessageW` loop in `gpui_platform_windows` and does not expose a hook to intercept arbitrary `WM_HOTKEY` messages in `WndProc`. A dedicated lightweight thread blocked in `GetMessageW` (0% CPU when idle) handles registration, unregistration, `WM_HOTKEY` receipt, and clean shutdown via `PostThreadMessageW(tid, WM_QUIT, 0, 0)`.
3. **Eliminates the 120 ms polling lag:** Today `crates/zpad-app/src/main.rs` polls `shell_rx` every 120 ms via `cx.background_executor().timer(Duration::from_millis(120))`. Both `gpui 0.3.0` (`async-channel = "2.5"`) and `gpui_platform_windows` (`WindowsDispatcher::dispatch_on_main_thread` calling `PostMessageW(..., WM_GPUI_TASK_DISPATCHED_ON_MAIN_THREAD, ...)`) support true event-driven wakeup. Replacing the timer poll for hotkey/shell events with `async_channel::Receiver::recv().await` drops hotkey latency from 0–120 ms down to sub-millisecond.
4. **`RegisterHotKey` beats `WH_KEYBOARD_LL` for toggle/summon hotkeys:** For a standard chord (e.g., `Ctrl+Alt+N`, `Ctrl+Shift+Space`), `RegisterHotKey` is kernel-dispatched, grants foreground-lock permission for `SetForegroundWindow`, incurs zero per-keystroke latency across the OS, never trips `LowLevelHooksTimeout` silent unhooking, exposes clean conflict errors (`1409`), and does not trigger Windows Defender / AV keylogger heuristics. Reserve `WH_KEYBOARD_LL` only if Z Pad later explicitly ships modifier-only chords (e.g., double-tap `Ctrl` or push-to-talk), ideally as an opt-in backend behind the same platform trait.
5. **Reuses GPUI 0.3.0 lifecycle hooks for free:** `gpui_platform_windows` already runs a hidden top-level `WS_EX_TOOLWINDOW` (explicitly chosen over `HWND_MESSAGE` so it receives system broadcasts) and exposes `cx.on_system_wake(...)` (`PBT_APMRESUMEAUTOMATIC`) and `cx.on_keyboard_layout_change(...)` (`WM_INPUTLANGCHANGE`). Z Pad can send a `ReRegister` command to the hotkey thread on wake/layout change without maintaining a second broadcast-receiving window.

---

## 2. Production Desktop Projects Comparison

| Project | Language / Stack | Windows Mechanism | Why / Key Trade-offs | Source |
| :--- | :--- | :--- | :--- | :--- |
| **Microsoft PowerToys** (`Runner`, `FancyZones`, `PowerToys Run`, `Command Palette`, `Shortcut Guide`, `Keyboard Manager`) | C++ / C# | Centralized **`WH_KEYBOARD_LL`** hook (`src/runner/centralized_kb_hook.cpp`) + selective `RegisterHotKey` fallback depending on module | Needs key remapping, modifier-only triggers, `Win+*` interception (e.g., `Win+Space`, `Win+Alt+Space`, `Alt+Space`), and suppression before OS shell sees keys. Explicitly faces hook-stall / latching risk; repo architecture focuses on decoupling module `on_hotkey()` execution from the hook thread to avoid `LowLevelHooksTimeout`. | [PowerToys repo](https://github.com/microsoft/PowerToys) (`src/runner/centralized_kb_hook.cpp`) |
| **Flow Launcher** | C# / WPF | **`RegisterHotKey`** via `NHotkey.Wpf` (`HotKeyMapper.cs`, `HwndSource.PublicHooksFilterMessage`) | Clean OS conflict detection ("Hotkey Unavailable" on conflict with PowerToys/GlazeWM/`Win+Space`). Pitfall: issues #4845 and #4861 show UI-thread/display-change exceptions inside `OnToggleHotkey` leaving background process alive with window unable to open. | [Flow Launcher repo](https://github.com/Flow-Launcher/Flow.Launcher), [Flow Launcher docs](https://www.flowlauncher.com/) |
| **Keypirinha** | C++ / Python | Native Win32 **`RegisterHotKey`** (`[app] hotkey_run`) | Lightweight, zero typing overhead. Fails gracefully with log error when another utility already holds the chord. | [Keypirinha repo](https://github.com/Keypirinha/Keypirinha), [Keypirinha docs](https://keypirinha.com/) |
| **Ditto** | C++ / MFC | Native Win32 **`RegisterHotKey`** (`HotKeys.cpp`) | Simple, reliable for clipboard toggle (`Ctrl+\``) and quick-paste slots; logs `"Error Registering DittoHotKey"` when Windows 11 (`Win+V`) or another app already owns the chord. | [Ditto repo](https://github.com/sabrogden/Ditto) |
| **CopyQ** | C++ / Qt | Qt global shortcut abstraction over Win32 **`RegisterHotKey`** | Clean conflict behavior (`Win+V` requires disabling OS clipboard history or remapping). Issue #3540 highlights focus-stealing edge cases (`Qt::WA_ShowWithoutActivating` vs needing immediate focus for navigation). | [CopyQ repo](https://github.com/hluk/CopyQ), [CopyQ #3540](https://github.com/hluk/CopyQ/issues/3540) |
| **Espanso** | Rust | `espanso-detect/src/win32/` low-level interception (**`WH_KEYBOARD_LL`** / Raw Input style) | Required because a text expander must observe *every* typed character stream to match triggers like `:date`. Needs explicit filtering of injected/orphan software events (`win32_exclude_orphan_events`) to avoid feedback loops. | [Espanso repo](https://github.com/espanso/espanso), [Espanso docs](https://espanso.org/) |
| **Handy** (`handy-keys`) | Rust / Tauri | Custom **`handy-keys`** crate using **`WH_KEYBOARD_LL`** on Windows | Built because standard `RegisterHotKey` cannot track modifier-only chords, fine-grained key-down/key-up hold states (push-to-talk), or swallow events cleanly. Trade-off: UIPI blocks elevated apps unless Handy runs as Admin, and synthetic/Bluetooth media keys (`LLKHF_INJECTED`) can miss key-up events. | [cjpais/Handy](https://github.com/cjpais/Handy), [handy-computer/handy-keys](https://github.com/handy-computer/handy-keys) |
| **Tauri (`tauri-plugin-global-shortcut`)** | Rust | Wraps **`tauri-apps/global-hotkey`** (`RegisterHotKey` on Windows) | De facto shortcut plugin for Tauri v2 apps. Inherits all `global-hotkey` strengths and limitations; v0.7.x updates addressed panics when registering already-locked chords. | [Tauri Global Shortcut docs](https://v2.tauri.app/plugin/global-shortcut/), [crates.io: tauri-plugin-global-shortcut](https://crates.io/crates/tauri-plugin-global-shortcut) |
| **Raycast for Windows** (design pattern) | Native | **`RegisterHotKey`** (standard launcher pattern) | Launcher summon chords (`Alt+Space` / custom) rely on OS-level `RegisterHotKey` for clean conflict reporting, low overhead, and avoiding AV flags. | [Microsoft Learn: RegisterHotKey](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerhotkey) |

### GPUI-Specific Ecosystem Note

GPUI itself handles only **local** in-window keybindings (`KeyBinding::new`, `actions!`, `cx.bind_keys`) and ships **no** built-in global hotkey manager. In `gpui_platform_windows 0.3.0`, Zed's Windows platform layer does implement several primitives Z Pad can leverage directly:
- Hidden top-level platform window (`WS_EX_TOOLWINDOW`, `hwndParent = None`) receiving `WM_DISPLAYCHANGE`, `WM_ENDSESSION`, `WM_POWERBROADCAST`, and `WM_INPUTLANGCHANGE`.
- `ShowWindowAsync(hwnd, SW_HIDE)` on close and `is_window_presentable(hwnd)` gating inside `VSyncProvider`.
- `Window::activate()` — which **unconditionally synthesizes `VK_MENU` keydown/keyup via `SendInput`** (see [Section 5.2](#52-setforegroundwindow-and-foreground-lock-rules) for why Z Pad must be careful here).

---

## 3. Rust Crates Comparison

| Crate | Latest Version | Maintenance | Windows Backend | Rust / Weight Notes | Verdict for Z Pad |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Direct `windows-sys`** (in-house module) | `0.61.2` (already in `Cargo.toml`) | First-party Microsoft, active | `RegisterHotKey` / `UnregisterHotKey` + dedicated `GetMessageW` thread | **Zero new crates.** Just add `Win32_UI_Input_KeyboardAndMouse` feature to `windows-sys`. Edition `2024` clean. | **Recommended (P0).** Small (~250 LOC), auditable, zero dep bloat, full control. |
| **`global-hotkey`** (`tauri-apps`) | `0.11.0` | Active (Tauri org, 10M+ downloads) | `RegisterHotKey` / `UnregisterHotKey` + `HWND_MESSAGE` window (PR #173) | MSRV `1.77.0`. Pulls `keyboard-types`, `crossbeam-channel`, `windows-sys` (PR #489 bumped to `0.61`). Cross-platform (Win/macOS/X11). | Viable if adding macOS+X11 immediately without writing Carbon/X11 code; unnecessary indirection for Windows-first. |
| **`livesplit-hotkey`** | `0.8.1` | Active (`livesplit-core` ecosystem) | Win32 global hotkey / hook | Cross-platform (Win/macOS/Linux/Wasm). Designed for speedrunning split triggers. | Niche API tailored to LiveSplit; less direct control over Win32 error codes & lifecycle. |
| **`windows-hotkeys`** (`dnlmlr`) | `0.2.1` | Lightly maintained / stable | Win32 wrapper with thread-safe callbacks | Lightweight Windows-only wrapper historically built on `winapi`. | Unnecessary dep when `windows-sys 0.61` is already present. |
| **`handy-keys`** (`handy-computer`) | Active | Active (powers Handy) | `WH_KEYBOARD_LL` (push-to-talk, modifier-only, recorder) | Built specifically for voice-dictation push-to-talk and chord recording. | Only relevant if Z Pad adds modifier-only / hold-to-talk chords. |
| **`hotkey-rs`** | `0.1.2` | Dormant (since late 2022) | Win32 | Inactive. | **Avoid.** |
| **`rdev`** (`Narsil`) | `0.5.3` | Low maintenance (PR backlog) | `WH_KEYBOARD_LL` (`SetWindowsHookEx`) | Monitors/grabs all global keyboard & mouse events. Overkill + AV/latency risks. | **Avoid.** |
| **`inputbot`** | `0.6.0` | Inactive / stagnant (3+ yrs) | Low-level hook / polling | Active work stalled on `develop` branch. | **Avoid.** |

Sources: [crates.io: global-hotkey](https://crates.io/crates/global-hotkey), [crates.io: livesplit-hotkey](https://crates.io/crates/livesplit-hotkey), [crates.io: windows-hotkeys](https://crates.io/crates/windows-hotkeys), [github.com/dnlmlr/windows-hotkeys](https://github.com/dnlmlr/windows-hotkeys), [crates.io: hotkey-rs](https://crates.io/crates/hotkey-rs), [crates.io: rdev](https://crates.io/crates/rdev), [crates.io: inputbot](https://crates.io/crates/inputbot), [github.com/handy-computer/handy-keys](https://github.com/handy-computer/handy-keys).

---

## 4. `tauri-apps/global-hotkey` Deep Audit

### Version, Architecture & Dependencies

- **Latest version:** `0.11.0` ([crates.io](https://crates.io/crates/global-hotkey), [GitHub releases](https://github.com/tauri-apps/global-hotkey/releases)).
- **MSRV:** `1.77.0`.
- **Windows backend** (`src/platform_impl/windows/mod.rs`):
  - Uses `RegisterHotKey` and `UnregisterHotKey`.
  - Creates a **message-only window (`HWND_MESSAGE`)** (changed in [PR #173](https://github.com/tauri-apps/global-hotkey/pull/173), *"Use HWND_MESSAGE as parent on Windows"*) so it has no taskbar button, no z-order, and minimizes interference with fullscreen games / anti-cheat tools.
  - Maps cross-platform `Modifiers` and `Code` (from `keyboard-types`) to Win32 `MOD_*` flags and `VK_*` codes via `key_to_vk`.
  - Intercepts `WM_HOTKEY` (`0x0312`) in its message loop / `WndProc` and emits events onto a `crossbeam-channel` receiver (`GlobalHotKeyEvent::receiver()`).
  - Bumped `windows-sys` dependency to `0.61` in PR #489, matching Z Pad's `windows-sys 0.61.2`.
- **Error surface:** Exposes typed registration errors including `AlreadyRegistered(HotKey)` and `FailedToRegister`.
- **Event model:** Uses `crossbeam-channel` — identical pattern to `tray-icon` and `muda`, which is pull-based (`try_recv()` / blocking `recv()`), **not** an async channel integrated with GPUI's waker.

### Relationship to `tray-icon 0.29.0` & `muda 0.22.3`

Inspected directly in the local Cargo cache (`tray-icon-0.29.0/Cargo.toml` and `tray-icon-0.29.0/src/platform_impl/windows/mod.rs`):

- `tray-icon 0.29.0` (`rust-version = "1.92"`) depends on `muda = "0.22"`, `crossbeam-channel = "0.5"`, and `windows-sys = ">=0.60, <=0.61"`.
- Same `tauri-apps` org, compatible `windows-sys 0.61` version range, and same `crossbeam-channel 0.5` event-receiver convention.
- **No shared Win32 window or message-loop primitive:** `tray-icon 0.29.0` creates its *own* hidden window with `WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOOLWINDOW` (and `hwndParent = NULL`, **not** `HWND_MESSAGE`) specifically so it receives `RegisterWindowMessageA("TaskbarCreated")` broadcasts when `explorer.exe` restarts. `global-hotkey` creates a separate `HWND_MESSAGE` window and does not share the tray HWND.

### Pitfalls & Why Z Pad Dropped It (and Should Keep It Dropped for Windows-First)

1. **Message-loop / thread-affinity trap:** On Windows, `GlobalHotKeyManager` must be created and kept on a thread running an active Win32 message loop (`GetMessageW` / `DispatchMessageW`). In GPUI, calling it from a `background_executor()` worker fails silently; creating it on the main thread couples it to GPUI's internal loop (which `zpad-platform` cannot cleanly own or shut down separately).
2. **Polling impedance mismatch:** `GlobalHotKeyEvent::receiver()` is a `crossbeam-channel` receiver. Bridging it into GPUI still requires either a polling loop (what `zpad-platform/src/windows_shell.rs` currently does at 100 ms for `tray-icon`) or a dedicated forwarder thread converting it to `async-channel`.
3. **`HWND_MESSAGE` misses broadcasts:** Message-only windows do **not** receive broadcast messages like `WM_POWERBROADCAST` or `TaskbarCreated`, so sleep/resume handling must be wired externally regardless.
4. **Release/state & conflict edge cases:** Historical issues (e.g., Linux/X11 key release order in issue #39; already-registered chord handling in v0.7.x) and coarse abstraction hide Win32-specific details such as raw `GetLastError()` codes (`1409` vs `87` invalid parameter), `MOD_NOREPEAT` policy control, and re-registration after sleep/layout switch.
5. **Unnecessary dep weight for Windows-only:** Adding `global-hotkey` pulls `keyboard-types` and `global-hotkey` abstraction layers only to wrap ~100 lines of `RegisterHotKey` + `GetMessageW` calls that `z-pad` already has `windows-sys` bindings for.

*(If Z Pad later targets macOS + Linux X11 simultaneously and does not want to maintain ~150 lines of Carbon/X11 FFI in `zpad-platform`, `global-hotkey 0.11+` can be reconsidered strictly as the `#[cfg(not(target_os = "windows"))]` backend behind Z Pad's own trait.)*

---

## 5. Win32 Primary-Source Deep Dive & Reliability Checklist

All constants verified directly in `windows-sys 0.61.2` (`Win32_UI_Input_KeyboardAndMouse` and `Win32_UI_WindowsAndMessaging`) and Microsoft Learn documentation.

### 5.1 `RegisterHotKey`, `UnregisterHotKey`, Thread Affinity & Shutdown

- **Signatures:** `RegisterHotKey(hWnd, id, fsModifiers, vk)` and `UnregisterHotKey(hWnd, id)` live in `user32.dll` (`windows-sys` feature: `Win32_UI_Input_KeyboardAndMouse`).
- **Thread affinity (strict):**
  - If `hWnd` is non-NULL, it **must** have been created by the calling thread, or `RegisterHotKey` fails.
  - If `hWnd = NULL`, `WM_HOTKEY` (`0x0312`) messages are posted directly to the **calling thread's message queue** (`msg.hwnd == NULL`).
  - **Critical loop detail:** When `hWnd = NULL`, `DispatchMessageW(&msg)` does **not** route `WM_HOTKEY` to any `WndProc` because there is no `HWND`. You must inspect `msg.message == WM_HOTKEY` directly inside the `while GetMessageW(&mut msg, null_mut(), 0, 0) > 0` loop.
- **`hWnd = NULL` vs `HWND_MESSAGE` vs hidden top-level `WS_EX_TOOLWINDOW`:**
  - **`hWnd = NULL` (recommended for Z Pad's hotkey thread):** Zero window class registration, zero `WndProc` unsafe pointer plumbing, zero taskbar/alt-tab/anti-cheat footprint, clean handling directly in `GetMessageW` loop. Broadcast messages (`WM_POWERBROADCAST`, `WM_INPUTLANGCHANGE`) are already handled by GPUI's platform window (`cx.on_system_wake`, `cx.on_keyboard_layout_change`).
  - **`HWND_MESSAGE` (`-3isize as HWND`):** Useful only if you want `WndProc` dispatch without receiving broadcasts. Explicitly **does not** receive `WM_POWERBROADCAST` or `TaskbarCreated`.
  - **Hidden top-level `WS_EX_TOOLWINDOW`:** Required only if a thread must receive broadcast messages itself (as `tray-icon 0.29.0` and `gpui_platform_windows 0.3.0` both do).
- **`MOD_NOREPEAT` (`0x4000` / `16384u32`):** Always OR `MOD_NOREPEAT` into `fsModifiers` (supported Windows 7+). Prevents holding a toggle chord from firing a storm of `WM_HOTKEY` messages that rapidly hide/show-flicker the window.
- **Error codes:** Check `GetLastError()` immediately on `0` return:
  - `1409` (`0x581`, `ERROR_HOTKEY_ALREADY_REGISTERED`): Chord is already claimed by another app, Windows OS shell, or another registration in this process. Surface this explicitly to the user.
  - Other errors (e.g., `87` `ERROR_INVALID_PARAMETER`, `1400` `ERROR_INVALID_WINDOW_HANDLE`): Log and surface as registration failure.
- **`WM_HOTKEY` (`0x0312` / `786u32`) payload:**
  - `wParam`: hotkey `id` (use `0x0000..=0xBFFF` per Win32 contract).
  - `lParam`: low word = modifiers (`fsModifiers`), high word = virtual-key code (`vk`).
- **Clean shutdown via `PostThreadMessageW(tid, WM_QUIT, 0, 0)`:**
  - `WM_QUIT` (`0x0012`) is never sent to a `WndProc`; `GetMessageW` returns `0` immediately.
  - **Startup race guard:** A thread does not have a Win32 message queue until it makes its first User/GDI call (e.g., `PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE)`). Force queue creation **before** signaling `ready` via a oneshot/channel back to the caller, so `PostThreadMessageW` with custom `WM_APP + N` commands or `WM_QUIT` never fails with `ERROR_INVALID_THREAD_ID`.
  - **Cleanup:** Before returning from the hotkey thread, call `UnregisterHotKey(null_mut(), id)` for every registered ID (and call `UnregisterHotKey` before re-registering when changing chords).

### 5.2 `SetForegroundWindow` and Foreground-Lock Rules

Microsoft Learn documents that `SetForegroundWindow` succeeds only if **all** mandatory rules hold (desktop app, foreground process has not called `LockSetForegroundWindow`, no active menu) **and** at least one trigger condition holds:
- Calling process is already the foreground process, OR
- Foreground lock timeout expired (`SPI_GETFOREGROUNDLOCKTIMEOUT`), OR
- Calling process was started by the foreground process, OR
- No foreground window exists, OR
- **Calling process received the last input event** (which includes **`WM_HOTKEY` from `RegisterHotKey`**), OR
- Foreground or calling process is being debugged.

**Pitfalls to avoid:**
1. **Do NOT use `AttachThreadInput` as primary mechanism:** Attaching input queues across processes can deadlock your UI thread if the foreground app is hung, and is unnecessary when waking from `WM_HOTKEY`.
2. **Do NOT use `keybd_event(VK_MENU, ...)` in your own hotkey path:** Simulating Alt presses can activate the target app's or Z Pad's menu bar, confuse IMEs, or collide with an `Alt+*` hotkey the user is still holding.
3. **Important GPUI 0.3.0 discovery (`gpui_platform_windows-0.3.0/src/window.rs:835-886`):** `Window::activate()` in GPUI 0.3.0 **unconditionally synthesizes `VK_MENU` keydown/keyup via `SendInput`** before calling `SetForegroundWindow`.
   - When bringing Z Pad to front from `WM_HOTKEY`, call Win32 `ShowWindow` + `SetForegroundWindow(hwnd)` directly from `zpad-platform` (while the process holds the `WM_HOTKEY` foreground-lock grant) — **do not** blindly call `window.activate_window()` on top of it during a hotkey toggle, or you risk spurious `Alt` taps. Focus the active editor entity via GPUI's `ws.focus_active_editor(window, cx)` instead.
   - If you ever trigger focus from a *different* process (like single-instance named pipe forwarding), the sending process holds the foreground grant and can call `AllowSetForegroundWindow(target_pid)` before closing the pipe.

### 5.3 `ShowWindow(SW_HIDE)` vs `SW_MINIMIZE` vs `SW_RESTORE` vs `SW_SHOW`

`ShowWindow(hwnd, SW_RESTORE)` **un-maximizes** a maximized window. That is a classic Windows bug when toggling apps with a global hotkey.

Exact state transition table for Z Pad's `toggle_window(hwnd)` helper:

| Current Window State | Check | Action | Resulting State |
| :--- | :--- | :--- | :--- |
| Visible & foreground (focused) | `IsWindowVisible != 0 && IsIconic == 0 && GetForegroundWindow() == hwnd` | `ShowWindow(hwnd, SW_HIDE)` (optional user setting: hide to tray vs minimize) | Hidden to tray; OS activates previous app; `WINDOWPLACEMENT` (including `SW_SHOWMAXIMIZED`) is preserved |
| Visible, **not** foreground (covered/unfocused) | `IsWindowVisible != 0 && IsIconic == 0 && GetForegroundWindow() != hwnd` | `SetForegroundWindow(hwnd)` (do **not** call `SW_RESTORE`!) | Brought to front; maximized state preserved |
| Minimized (`IsIconic != 0`) | `IsIconic(hwnd) != 0` | `ShowWindow(hwnd, SW_RESTORE)` | Restored to prior normal OR maximized state (Windows honors `WPF_RESTORETOMAXIMIZED` inside `WINDOWPLACEMENT`) |
| Hidden (`IsWindowVisible == 0`) | `IsWindowVisible(hwnd) == 0` | Check `WINDOWPLACEMENT` (`length = size_of::<WINDOWPLACEMENT>()`); if `showCmd == SW_SHOWMAXIMIZED` or `flags & WPF_RESTORETOMAXIMIZED != 0` use `SW_SHOWMAXIMIZED`, else `SW_SHOW`, then `SetForegroundWindow(hwnd)` | Shown in exact previous normal/maximized state & focused |

**Extra note:** Z Pad's current `bring_to_front` in `crates/zpad-platform/src/windows_shell.rs:195-209` already guards `IsIconic` -> `SW_RESTORE`, else `SW_SHOW` + `SetForegroundWindow`. Extending it with `GetWindowPlacement` / `IsZoomed` safety handles the `SW_HIDE` -> `SW_SHOW` maximized round-trip reliably (and note `IsZoomed(hwnd)` returns `TRUE` if maximized).

### 5.4 Low-Level Keyboard Hook (`WH_KEYBOARD_LL`) Risks

Why Z Pad should avoid `WH_KEYBOARD_LL` for its default global hotkey:

| Risk | Details |
| :--- | :--- |
| **`LowLevelHooksTimeout` silent unhook** | Windows enforces `HKCU\Control Panel\Desktop\LowLevelHooksTimeout` (capped at **1000 ms** on Windows 10 1709+ even if set higher). If the hook callback blocks (e.g., GC pause, debugger breakpoint, slow UI thread), Windows **silently removes the hook** with no notification. |
| **AV / Windows Defender false positives** | `SetWindowsHookExW(WH_KEYBOARD_LL, ...)` is the exact API used by keyloggers. Unsigned, freshly compiled, or Rust-packed binaries frequently trigger heuristic detections (requiring submission to [Microsoft Security Intelligence](https://www.microsoft.com/en-us/wdsi/filesubmission)). |
| **UIPI & elevated windows** | Under User Interface Privilege Isolation, a medium-integrity app's `WH_KEYBOARD_LL` hook cannot intercept input targeted at elevated (Admin) windows without code-signing + `UIAccess=true` in `Program Files`. (`RegisterHotKey` still works reliably across desktop focus transitions except when an elevated window actively grabs/blocks.) |
| **Global typing latency** | Every key-down/key-up across the entire OS context-switches back to the hook thread before reaching the active app. |
| **When it *is* needed** | Modifier-only chords (double-tap `Ctrl`), hold/push-to-talk key-up tracking, or overriding `Alt+Tab` / `Win+*` shell shortcuts — none of which Z Pad needs for a note-taker toggle. |

### 5.5 Reserved Shortcuts & Keyboard Layout (`VK_*` vs Scan Code)

- **Hard-reserved / unregistrable:**
  - `Ctrl+Alt+Del` (Secure Attention Sequence, kernel/Winlogon protected — neither `RegisterHotKey` nor `WH_KEYBOARD_LL` can intercept it).
  - `Win+L` (Lock workstation — hardcoded into Winlogon).
- **`MOD_WIN` reserved policy:** Microsoft Learn states shortcuts involving the Windows key (`MOD_WIN`) are reserved for the OS (e.g., `Win+Space` input-language switch, `Win+D` desktop, `Win+V` clipboard history, `Win+Tab`). Avoid defaulting to `Win+*`.
- **`PrintScreen` exception:** Windows 11 binds `PrintScreen` to Snipping Tool, but Microsoft Learn explicitly documents that `RegisterHotKey` *can* override OS default `PrintScreen`.
- **Recommended safe defaults for Z Pad:** `Ctrl+Alt+Space` or `Ctrl+Shift+Space` or `Ctrl+Alt+Z` — wait, verify against PowerToys (`Alt+Space`), Flow Launcher (`Alt+Space`), Ditto (`Ctrl+\``), and OS (`Win+Space`). Avoid `Ctrl+Alt+<letter>` conflicts with **AltGr** on European/international keyboard layouts (Windows maps AltGr to `Ctrl+Alt`!). **`Ctrl+Shift+Space`** or **`Ctrl+Alt+Shift+<key>`** is much safer internationally than `Ctrl+Alt+<letter>`.
- **Virtual-key (`VK_*`) vs scan code:** `RegisterHotKey` strictly accepts a logical **`VK_*` virtual-key code**, **not** a hardware scan code. If you record or store a physical scan code, convert it using `MapVirtualKeyExW(scan_code, MAPVK_VSC_TO_VK, hkl)` under the active layout. Store both human-readable chord string and normalized logical key name in `settings.json`, and re-register when `WM_INPUTLANGCHANGE` fires if layout-dependent punctuation keys are used.

### 5.6 Multi-Display, DPI, Sleep/Resume, Lock Screen, RDP & Session Edge Cases

| Event / Message | Win32 Constant | Impact & Required Action |
| :--- | :--- | :--- |
| Sleep / Modern Standby / Hibernate resume | `WM_POWERBROADCAST` (`0x0218`) / `PBT_APMRESUMEAUTOMATIC` (`0x0012`) | GPUI 0.3.0 already hooks this and fires `cx.on_system_wake(...)`. Send a `ReRegister` command to the hotkey thread (idempotent unregister + register) to guard against stale registrations after wake. |
| Keyboard layout switch | `WM_INPUTLANGCHANGE` (`0x0051`) | GPUI 0.3.0 already hooks this and fires `cx.on_keyboard_layout_change(...)`. Re-resolve and re-register layout-sensitive keys (or warn if a key no longer maps cleanly). |
| Lock / Unlock / RDP switch | `WM_WTSSESSION_CHANGE` (`0x02B1`) (`WTS_SESSION_LOCK` / `WTS_SESSION_UNLOCK`) | GPUI 0.3.0 does **not** currently register `WTSRegisterSessionNotification`. Usually `RegisterHotKey` survives lock/unlock, so `on_system_wake` covers most cases; if RDP reconnects cause lost hotkeys in testing, add `WTSRegisterSessionNotification` on a hidden top-level `WS_EX_TOOLWINDOW`. |
| Monitor disconnect / DPI change | `WM_DISPLAYCHANGE` | Before calling `SW_SHOW` on toggle, validate saved/current window rect via existing `zpad_platform::windows_shell::is_rect_on_screen(...)` so Z Pad never unhides off-screen after undocking. |
| `explorer.exe` restart | `RegisterWindowMessageA("TaskbarCreated")` | `tray-icon 0.29.0` handles this internally for the tray icon; `RegisterHotKey` owned by a dedicated thread survives `explorer.exe` restarts (only re-assert if testing reveals OS shell resets). |

---

## 6. GPUI 0.3.0 Integration Details (Verified from Source)

Inspected directly in Cargo cache (`gpui-0.3.0`, `gpui_platform_windows-0.3.0`):

1. **Zero-polling event wakeup (~0 ms latency):**
   - `gpui 0.3.0` already depends on `async-channel = "2.5"` (`features = ["std"]`).
   - `ForegroundExecutor` (`gpui-0.3.0/src/executor.rs:318`) provides `cx.foreground_executor().to_send() -> SendForegroundExecutor` for submitting `Send` futures from any OS thread.
   - Underneath, `WindowsDispatcher::dispatch_on_main_thread` (`gpui_platform_windows-0.3.0/src/dispatcher.rs:117`) calls `PostMessageW(platform_window_handle, WM_GPUI_TASK_DISPATCHED_ON_MAIN_THREAD, ...)`, waking GPUI's `GetMessageW` loop immediately without a timer.
   - **Recommended pattern:** Add `async-channel = "2.5"` to `zpad-app/Cargo.toml` (already compiled in `Cargo.lock`!). Spawn a dedicated `cx.spawn(async move |cx| { while let Ok(ev) = hotkey_rx.recv().await { ... } }).detach();` task. The hotkey thread calls `hotkey_tx.send_blocking(event)` (or `try_send` for bounded channel), waking the UI task immediately while the unrelated 120 ms flash/debounce maintenance timer can stay separate (or even become event-scheduled later).
2. **Hidden window (`SW_HIDE`) & `QuitMode::Explicit`:**
   - Z Pad already sets `.with_quit_mode(QuitMode::Explicit)` in `crates/zpad-app/src/main.rs:193`.
   - `VSyncProvider` in `gpui_platform_windows-0.3.0/src/platform.rs:501-505` checks `is_window_presentable(hwnd)` and skips latching frame signals when a window is hidden, minimized, or cloaked — keeping hidden idle overhead low.
   - **Close vs Quit UX:** With `SW_HIDE` global-hotkey toggling, decide explicitly whether clicking the window `X` hides to tray (with `Ctrl+Q` / tray `Quit` exiting) or quits normally. Do not silently lose dirty/conflicted tabs either way; `request_quit` still guards exit.
3. **Built-in OS lifecycle observers:**
   - `cx.on_system_wake(...)` (`gpui-0.3.0/src/app.rs:2021`) — wired to `PBT_APMRESUMEAUTOMATIC`.
   - `cx.on_keyboard_layout_change(...)` (`gpui-0.3.0/src/app.rs:1434`) — wired to `WM_INPUTLANGCHANGE`.
4. **Bypassing GPUI's `VK_MENU` injection on hotkey summon:**
   - Call `zpad_platform::windows_shell::toggle_window(hwnd)` outside `view.update(...)` (matching the existing re-entrancy comment in `crates/zpad-app/src/main.rs:312-315`) and focus the editor with `ws.focus_active_editor(window, cx)`. Skip `window.activate_window()` on the hotkey path to avoid `gpui_platform_windows`'s synthetic `VK_MENU` `SendInput`.

---

## 7. Cross-Platform Trait Boundary (macOS & Linux Readiness)

Keep `zpad-core` and `zpad-app` completely OS-agnostic so Windows ships first and macOS/Linux drop in cleanly later:

| Platform | Primary API | Permissions / Constraints | Pitfalls |
| :--- | :--- | :--- | :--- |
| **Windows (P0)** | `RegisterHotKey` / `UnregisterHotKey` (`windows-sys 0.61`) | None | Thread affinity (`GetMessageW` thread), `MOD_NOREPEAT`, `ERROR_HOTKEY_ALREADY_REGISTERED` (`1409`), `AltGr` (`Ctrl+Alt`), `Win+*` reserved |
| **macOS (future)** | Carbon **`RegisterEventHotKey`** | **No** Accessibility or Input Monitoring TCC permission required (unlike `CGEventTap` or `NSEvent.addGlobalMonitorForEvents`, which both trigger TCC prompts!) | Legacy Carbon API, though stable and used by Electron/VS Code/Slack for global shortcuts. Cannot swallow arbitrary non-shortcut keys. |
| **Linux — X11 (future)** | **`XGrabKey`** | None | Must register all 4 permutations of `LockMask` (CapsLock) and `Mod2Mask` (NumLock) — or grab `AnyModifier` and filter manually — otherwise NumLock/CapsLock silently breaks hotkeys. Handle `BadAccess` error for conflicts. |
| **Linux — Wayland (future)** | **`org.freedesktop.portal.GlobalShortcuts`** (XDG Desktop Portal over D-Bus) | User-approved via system portal dialog (`CreateSession` → `BindShortcuts` → `ListShortcuts` → `Activated`/`Deactivated` signals) | Apps cannot silently bind arbitrary chords; desktop compositor owns binding UI and persistence. Supported by KDE Plasma / GNOME / newer wlroots portals. |

Spec reference: [XDG Desktop Portal — GlobalShortcuts](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.GlobalShortcuts.html).

---

## 8. Proposed Deep Module Architecture for `z-pad`

Follows the workspace's 4-crate layering (`zpad-core` → `zpad-storage` → `zpad-platform` → `zpad-app`):

### 8.1 `zpad-core` (pure domain types, zero OS deps)

Add `crates/zpad-core/src/hotkey.rs` and extend `Settings` in `crates/zpad-core/src/settings.rs`:

```rust
// In zpad-core/src/hotkey.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GlobalHotkeyAction {
    ToggleWindow,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GlobalHotkeyChord {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub meta: bool, // Win on Windows, Cmd on macOS, Super on Linux
    pub key: String, // Normalized canonical key token: "Space", "A".."Z", "0".."9", "F1".."F12", etc.
}

impl GlobalHotkeyChord {
    pub fn has_modifier(&self) -> bool {
        self.ctrl || self.alt || self.shift || self.meta
    }
    pub fn is_altgr_risk(&self) -> bool {
        self.ctrl && self.alt && !self.shift && self.key.len() == 1
    }
    pub fn format_display(&self) -> String { /* e.g. "Ctrl+Shift+Space" */ }
    pub fn parse(s: &str) -> Result<Self, HotkeyParseError> { /* ... */ }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyError {
    AlreadyRegistered(GlobalHotkeyChord), // Win32 error 1409
    InvalidChord(String),
    PlatformUnsupported,
    OsError { code: u32, message: String },
}
```

In `Settings` (`#[serde(default)]` preserves backward compatibility with existing `settings.json`):
```rust
pub global_hotkey_enabled: bool,          // default: false (opt-in until user enables, or true with safe default)
pub global_hotkey: Option<GlobalHotkeyChord>, // default: Some(Ctrl+Shift+Space)
```

### 8.2 `zpad-platform` (deep OS module)

Add `crates/zpad-platform/src/global_hotkey.rs` (+ add `Win32_UI_Input_KeyboardAndMouse` to `windows-sys` features in root `Cargo.toml`):

```rust
pub struct GlobalHotkeyEvent {
    pub action: GlobalHotkeyAction,
}

/// Deep handle managing the dedicated OS hotkey thread / session.
/// Dropping cleanly unregisters all hotkeys and stops the thread (PostThreadMessageW(WM_QUIT)).
pub struct GlobalHotkeyManager {
    #[cfg(target_os = "windows")]
    inner: windows_impl::WindowsHotkeyThread,
    // macOS/Linux backends plug in behind #[cfg(...)] with zero caller changes
}

impl GlobalHotkeyManager {
    /// Spawns the backend thread, waits until its Win32 message queue exists,
    /// and forwards triggered events to `on_trigger` (which sends onto async_channel).
    pub fn start(on_trigger: impl Fn(GlobalHotkeyEvent) + Send + 'static) -> anyhow::Result<Self>;

    /// Atomically replaces the binding for `action`: unregisters old chord on the worker thread,
    /// registers new chord with MOD_NOREPEAT, and returns structured HotkeyError on conflict (1409).
    /// If registering the new chord fails, rolls back or reports Unregistered clearly.
    pub fn set_binding(
        &self,
        action: GlobalHotkeyAction,
        chord: Option<GlobalHotkeyChord>,
    ) -> Result<(), HotkeyError>;

    /// Re-registers all active bindings (called on cx.on_system_wake / cx.on_keyboard_layout_change).
    pub fn reregister_all(&self) -> Vec<(GlobalHotkeyAction, HotkeyError)>;
}
```

Internal Windows thread protocol:
- Worker thread calls `PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE)` immediately to force message-queue creation, then sends its `thread_id: u32` back over a startup channel.
- Main thread posts commands via a `Mutex<VecDeque<Command>>` + `PostThreadMessageW(tid, WM_APP_CMD, 0, 0)` (each command carries a `sync_channel` reply handle so `set_binding` returns exact Win32 `Result<(), HotkeyError>` synchronously without busy-waiting).
- Worker loop:
  ```text
  while GetMessageW(&mut msg, null_mut(), 0, 0) > 0:
      if msg.message == WM_HOTKEY  => map id (msg.wParam) -> on_trigger(GlobalHotkeyEvent { action })
      if msg.message == WM_APP_CMD => drain command queue (SetBinding / ReRegisterAll)
  unregister all active hotkey IDs before thread exits
  ```
- `Drop` posts `PostThreadMessageW(tid, WM_QUIT, 0, 0)` and joins the thread (with clean error handling if thread already exited).

Also add `toggle_window(hwnd: isize)` in `crates/zpad-platform/src/windows_shell.rs`:
- Uses `IsWindowVisible`, `IsIconic`, `GetForegroundWindow`, `GetWindowPlacement` (`WPF_RESTORETOMAXIMIZED` / `SW_SHOWMAXIMIZED`), `ShowWindow`, `SetForegroundWindow`.
- Never calls `SW_RESTORE` on a maximized non-minimized window.
- Never synthesizes `VK_MENU`.

### 8.3 `zpad-app` (thin wiring, zero-polling wakeup, UX)

1. Add `async-channel = "2.5"` to `crates/zpad-app/Cargo.toml` (already in `Cargo.lock` via `gpui 0.3.0`).
2. At startup:
   - Create `let (hotkey_tx, hotkey_rx) = async_channel::bounded::<GlobalHotkeyEvent>(16);`.
   - Start `GlobalHotkeyManager::start(move |ev| { let _ = hotkey_tx.try_send(ev); })`.
   - Spawn a zero-polling foreground task:
     ```rust
     cx.spawn(async move |cx| {
         while let Ok(ev) = hotkey_rx.recv().await {
             // Toggle outside view.update to avoid Win32 re-entrancy into RefCell/Entity borrows.
             // Check is_rect_on_screen before showing.
             // Focus active editor inside win_handle.update without calling window.activate_window().
         }
     }).detach();
     ```
   - Wire `cx.on_system_wake(...)` and `cx.on_keyboard_layout_change(...)` to call `hotkey_manager.reregister_all()`.
   - Keep `GlobalHotkeyManager` alive for the app lifetime alongside `tray_guard`, dropping cleanly on quit.
3. **Recorder & Conflict UX (settings modal / command palette):**
   - **Temporary pause while recording:** When the user opens the chord recorder input, call `set_binding(ToggleWindow, None)` so pressing the existing hotkey doesn't hide Z Pad mid-record. Restore on `Escape`/cancel.
   - **Require at least one modifier** (except optional `F1`–`F12` if allowed), reject `Ctrl+Alt+Del` / `Win+L`, warn on `Win+*` or `AltGr` risk (`Ctrl+Alt+<single char>`).
   - **Actionable conflict feedback:** On `HotkeyError::AlreadyRegistered`, persist nothing (or mark active status as conflicted in UI), show exact message (e.g., `"Ctrl+Shift+Space is already in use by another app or Windows."`), and keep the previous working binding active.
   - **Atomic persistence:** Save through `SettingsStore` only after validation (serialized `read -> modify -> atomic write`, preserving Z Pad invariant #6).

---

## 9. Verification & Primary Sources

### Local Workspace & Cargo Cache Primary Sources
- `D:\yashpz\GPUI\z-pad\Cargo.toml` (`windows-sys 0.61`, `tray-icon 0.29`, `gpui-kit = "=1.2.0"`, edition `2024`)
- `D:\yashpz\GPUI\z-pad\ARCHITECTURE.md` (previous removal of `global-hotkey`, invariant #6 `SettingsStore`)
- `D:\yashpz\GPUI\z-pad\crates\zpad-app\src\main.rs` (120 ms timer loop, `QuitMode::Explicit`, `bring_to_front` re-entrancy guard)
- `D:\yashpz\GPUI\z-pad\crates\zpad-platform\src\windows_shell.rs` (`bring_to_front`, `is_rect_on_screen`, `start_system_tray`)
- `tray-icon-0.29.0/Cargo.toml` and `tray-icon-0.29.0/src/platform_impl/windows/mod.rs` (`rust-version = "1.92"`, `muda = "0.22"`, `windows-sys = ">=0.60, <=0.61"`, `WS_EX_TOOLWINDOW` for `TaskbarCreated`)
- `gpui-0.3.0/Cargo.toml` (`async-channel = "2.5"`), `gpui-0.3.0/src/executor.rs` (`SendForegroundExecutor`, `ForegroundExecutor::to_send()`), `gpui-0.3.0/src/app.rs` (`on_system_wake`, `on_keyboard_layout_change`)
- `gpui_platform_windows-0.3.0/src/dispatcher.rs` (`PostMessageW` `WM_GPUI_TASK_DISPATCHED_ON_MAIN_THREAD`)
- `gpui_platform_windows-0.3.0/src/platform.rs` (lines 224-239 hidden `WS_EX_TOOLWINDOW`, lines 501-505 `is_window_presentable`, lines 1249 & 1415-1432 `WM_POWERBROADCAST`/`PBT_APMRESUMEAUTOMATIC`/`handle_keyboard_layout_change`)
- `gpui_platform_windows-0.3.0/src/window.rs` (lines 206-248 `IsZoomed`/`GetWindowPlacement`, line 634 `SW_HIDE`, lines 835-886 `activate()` synthesizing `VK_MENU` via `SendInput`)
- `windows-sys-0.61.2` (`Win32_UI_Input_KeyboardAndMouse`: `RegisterHotKey`, `UnregisterHotKey`, `MOD_NOREPEAT = 16384u32`; `Win32_UI_WindowsAndMessaging`: `WM_HOTKEY = 786u32`, `HWND_MESSAGE = -3i32 as _`, `WM_QUIT = 18u32`, `WM_POWERBROADCAST = 536u32`, `WM_WTSSESSION_CHANGE = 689u32`)

### Official Documentation, Repositories & Specs
- Microsoft Learn — `RegisterHotKey`, `UnregisterHotKey`, `WM_HOTKEY`: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerhotkey , https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-unregisterhotkey
- Microsoft Learn — `SetForegroundWindow`, `AllowSetForegroundWindow`: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setforegroundwindow , https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-allowsetforegroundwindow
- Microsoft Learn — `ShowWindow`, `GetWindowPlacement`, `WINDOWPLACEMENT` (`WPF_RESTORETOMAXIMIZED`), `IsZoomed`: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-showwindow , https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getwindowplacement , https://learn.microsoft.com/en-us/windows/win32/api/winuser/ns-winuser-windowplacement , https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-iszoomed
- Microsoft Learn — `SetWindowsHookExW` / `WH_KEYBOARD_LL` / `LowLevelHooksTimeout`: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowshookexw
- Microsoft Security Intelligence False Positive Submission Portal: https://www.microsoft.com/en-us/wdsi/filesubmission
- `tauri-apps/global-hotkey`: https://github.com/tauri-apps/global-hotkey , https://github.com/tauri-apps/global-hotkey/blob/dev/src/platform_impl/windows/mod.rs , https://github.com/tauri-apps/global-hotkey/pull/173 , https://github.com/tauri-apps/global-hotkey/releases , https://crates.io/crates/global-hotkey
- Production projects: https://github.com/microsoft/PowerToys , https://github.com/Flow-Launcher/Flow.Launcher , https://github.com/Keypirinha/Keypirinha , https://github.com/sabrogden/Ditto , https://github.com/hluk/CopyQ/issues/3540 , https://github.com/espanso/espanso , https://github.com/cjpais/Handy , https://github.com/handy-computer/handy-keys
- Rust crates: https://crates.io/crates/livesplit-hotkey , https://github.com/dnlmlr/windows-hotkeys , https://crates.io/crates/hotkey-rs , https://crates.io/crates/rdev , https://crates.io/crates/inputbot
- XDG Desktop Portal GlobalShortcuts specification: https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.GlobalShortcuts.html
