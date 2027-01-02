#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod icons;
mod render;
mod spell_check;
mod workspace;
mod zed_theme;

use actions::*;
use gpui_kit::{
    App, AppContext as _, Bounds, KeyBinding, QuitMode, Window, WindowBounds, WindowOptions,
    component::{Theme, TitleBar},
    point, px, size,
};
use mimalloc::MiMalloc;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use rust_embed::RustEmbed;
use std::borrow::Cow;
use std::sync::{Arc, mpsc};
use std::time::Duration;
use workspace::{UpdateEvent, Workspace};
use zpad_core::{GlobalHotkeyAction, GlobalHotkeyChord, KeymapConfig, Settings, ThemeMode};
use zpad_platform::global_hotkey::{GlobalHotkeyEvent, GlobalHotkeyManager};
use zpad_platform::windows_shell::{ShellEvent, WindowToggleResult, ensure_single_instance};

#[global_allocator]
static GLOBAL: MiMalloc = MiMalloc;

#[derive(RustEmbed)]
#[folder = "../../assets"]
struct AppAssets;

fn load_embedded_fonts(cx: &App) {
    let mut fonts: Vec<Cow<'static, [u8]>> = Vec::new();
    for path in [
        "fonts/Geist-Regular.ttf",
        "fonts/Geist-Medium.ttf",
        "fonts/Geist-SemiBold.ttf",
        "fonts/Geist-Bold.ttf",
        "fonts/Geist-Italic.ttf",
        "fonts/Geist-BoldItalic.ttf",
        "fonts/GeistMono-Variable.ttf",
        "fonts/GeistMono-Italic-Variable.ttf",
    ] {
        if let Some(file) = AppAssets::get(path) {
            fonts.push(file.data);
        }
    }
    if !fonts.is_empty()
        && let Err(e) = cx.text_system().add_fonts(fonts)
    {
        eprintln!("z-pad: failed to load embedded fonts: {e}");
    }
}

pub fn normalize_ui_font(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("Geist Sans") {
        "Geist".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn apply_kit_theme(settings: &Settings, window: Option<&mut Window>, cx: &mut App) {
    zed_theme::install_and_apply(settings, window, cx);
}

fn bind_keys_with_overrides(cx: &mut App, overrides: &KeymapConfig) {
    let mut bindings = vec![
        KeyBinding::new("ctrl-n", NewNote, None),
        KeyBinding::new("ctrl-t", NewNote, None),
        KeyBinding::new("ctrl-o", OpenFile, None),
        KeyBinding::new("ctrl-s", SaveFile, None),
        KeyBinding::new("f12", SaveFileAs, None),
        KeyBinding::new("ctrl-w", CloseTab, None),
        KeyBinding::new("ctrl-shift-w", CloseAllTabs, None),
        KeyBinding::new("ctrl-shift-t", ReopenClosedTab, None),
        KeyBinding::new("ctrl-g", GoToLine, None),
        KeyBinding::new("ctrl-.", TogglePinTab, None),
        KeyBinding::new("ctrl-shift-c", CopyTabPath, None),
        KeyBinding::new("ctrl-1", SelectTab1, None),
        KeyBinding::new("ctrl-2", SelectTab2, None),
        KeyBinding::new("ctrl-3", SelectTab3, None),
        KeyBinding::new("ctrl-4", SelectTab4, None),
        KeyBinding::new("ctrl-5", SelectTab5, None),
        KeyBinding::new("ctrl-6", SelectTab6, None),
        KeyBinding::new("ctrl-7", SelectTab7, None),
        KeyBinding::new("ctrl-8", SelectTab8, None),
        KeyBinding::new("ctrl-9", SelectTab9, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-shift-tab", PrevTab, None),
        KeyBinding::new("ctrl-m", TogglePreview, None),
        KeyBinding::new("alt-z", ToggleSoftWrap, None),
        KeyBinding::new("ctrl-f", ToggleFindBar, None),
        KeyBinding::new("ctrl-h", ToggleReplaceBar, None),
        KeyBinding::new("ctrl-p", ToggleNotesPalette, None),
        KeyBinding::new("ctrl-k", ToggleCommandPalette, None),
        KeyBinding::new("ctrl-r", ToggleRecentPalette, None),
        KeyBinding::new("ctrl-shift-d", ToggleBinPalette, None),
        KeyBinding::new("ctrl-shift-o", ToggleOutlinePalette, None),
        KeyBinding::new("f2", ToggleRenameModal, None),
        KeyBinding::new("ctrl-+", ZoomIn, None),
        KeyBinding::new("ctrl-=", ZoomIn, None),
        KeyBinding::new("ctrl--", ZoomOut, None),
        KeyBinding::new("ctrl-0", ZoomReset, None),
        KeyBinding::new("ctrl-shift-=", UiZoomIn, None),
        KeyBinding::new("ctrl-shift-+", UiZoomIn, None),
        KeyBinding::new("ctrl-shift--", UiZoomOut, None),
        KeyBinding::new("ctrl-shift-_", UiZoomOut, None),
        KeyBinding::new("ctrl-shift-0", UiZoomReset, None),
        KeyBinding::new("ctrl-shift-backspace", DeleteNoteToBin, None),
        KeyBinding::new("ctrl-q", ClearActiveContent, None),
        KeyBinding::new("escape", Dismiss, None),
        // Built-in gpui-kit editor actions (scoped to code editor context so
        // ordinary inputs and overlays keep their own navigation/editing keys).
        KeyBinding::new(
            "ctrl-d",
            gpui_kit::component::input::SelectNextOccurrence,
            Some("Input && mode == editor"),
        ),
        KeyBinding::new(
            "ctrl-shift-l",
            gpui_kit::component::input::SelectAllOccurrences,
            Some("Input && mode == editor"),
        ),
        KeyBinding::new(
            "ctrl-/",
            gpui_kit::component::input::ToggleComments,
            Some("Input && mode == editor"),
        ),
        KeyBinding::new(
            "alt-up",
            gpui_kit::component::input::MoveLineUp,
            Some("Input && mode == editor"),
        ),
        KeyBinding::new(
            "alt-down",
            gpui_kit::component::input::MoveLineDown,
            Some("Input && mode == editor"),
        ),
        KeyBinding::new(
            "shift-alt-up",
            gpui_kit::component::input::CopyLineUp,
            Some("Input && mode == editor"),
        ),
        KeyBinding::new(
            "shift-alt-down",
            gpui_kit::component::input::CopyLineDown,
            Some("Input && mode == editor"),
        ),
        KeyBinding::new(
            "ctrl-shift-k",
            gpui_kit::component::input::DeleteLine,
            Some("Input && mode == editor"),
        ),
    ];

    for (action_name, chord) in &overrides.bindings {
        let chord = chord.trim();
        if chord.is_empty() {
            continue;
        }
        let chord: &'static str = Box::leak(chord.to_string().into_boxed_str());
        let b = match action_name.as_str() {
            "new_note" => KeyBinding::new(chord, NewNote, None),
            "open_file" => KeyBinding::new(chord, OpenFile, None),
            "save" => KeyBinding::new(chord, SaveFile, None),
            "save_as" => KeyBinding::new(chord, SaveFileAs, None),
            "close_tab" => KeyBinding::new(chord, CloseTab, None),
            "close_other_tabs" => KeyBinding::new(chord, CloseOtherTabs, None),
            "close_all_tabs" => KeyBinding::new(chord, CloseAllTabs, None),
            "reopen_closed_tab" => KeyBinding::new(chord, ReopenClosedTab, None),
            "go_to_line" => KeyBinding::new(chord, GoToLine, None),
            "toggle_pin" => KeyBinding::new(chord, TogglePinTab, None),
            "copy_tab_path" => KeyBinding::new(chord, CopyTabPath, None),
            "clear_content" => KeyBinding::new(chord, ClearActiveContent, None),
            "select_tab_1" => KeyBinding::new(chord, SelectTab1, None),
            "select_tab_2" => KeyBinding::new(chord, SelectTab2, None),
            "select_tab_3" => KeyBinding::new(chord, SelectTab3, None),
            "select_tab_4" => KeyBinding::new(chord, SelectTab4, None),
            "select_tab_5" => KeyBinding::new(chord, SelectTab5, None),
            "select_tab_6" => KeyBinding::new(chord, SelectTab6, None),
            "select_tab_7" => KeyBinding::new(chord, SelectTab7, None),
            "select_tab_8" => KeyBinding::new(chord, SelectTab8, None),
            "select_tab_9" => KeyBinding::new(chord, SelectTab9, None),
            "next_tab" => KeyBinding::new(chord, NextTab, None),
            "prev_tab" => KeyBinding::new(chord, PrevTab, None),
            "toggle_preview" => KeyBinding::new(chord, TogglePreview, None),
            "find" => KeyBinding::new(chord, ToggleFindBar, None),
            "replace" => KeyBinding::new(chord, ToggleReplaceBar, None),
            "notes_palette" => KeyBinding::new(chord, ToggleNotesPalette, None),
            "command_palette" => KeyBinding::new(chord, ToggleCommandPalette, None),
            "recent_palette" => KeyBinding::new(chord, ToggleRecentPalette, None),
            "bin_palette" => KeyBinding::new(chord, ToggleBinPalette, None),
            "outline_palette" => KeyBinding::new(chord, ToggleOutlinePalette, None),
            "rename_modal" => KeyBinding::new(chord, ToggleRenameModal, None),
            "theme_picker" => KeyBinding::new(chord, ToggleThemePicker, None),
            "toggle_soft_wrap" => KeyBinding::new(chord, ToggleSoftWrap, None),
            "toggle_line_numbers" => KeyBinding::new(chord, ToggleLineNumbers, None),
            "toggle_whitespace" => KeyBinding::new(chord, ToggleWhitespace, None),
            "toggle_spell_check" => KeyBinding::new(chord, ToggleSpellCheck, None),
            "toggle_title_bar" => KeyBinding::new(chord, ToggleTitleBar, None),
            "cycle_theme" => KeyBinding::new(chord, CycleTheme, None),
            "zoom_in" => KeyBinding::new(chord, ZoomIn, None),
            "zoom_out" => KeyBinding::new(chord, ZoomOut, None),
            "zoom_reset" => KeyBinding::new(chord, ZoomReset, None),
            "ui_zoom_in" => KeyBinding::new(chord, UiZoomIn, None),
            "ui_zoom_out" => KeyBinding::new(chord, UiZoomOut, None),
            "ui_zoom_reset" => KeyBinding::new(chord, UiZoomReset, None),
            "fold_all" => KeyBinding::new(chord, FoldAll, None),
            "unfold_all" => KeyBinding::new(chord, UnfoldAll, None),
            "format_json" => KeyBinding::new(chord, FormatJson, None),
            "minify_json" => KeyBinding::new(chord, MinifyJson, None),
            "delete_note_to_bin" => KeyBinding::new(chord, DeleteNoteToBin, None),
            "dismiss" => KeyBinding::new(chord, Dismiss, None),
            "quit" => KeyBinding::new(chord, Quit, None),
            _ => continue,
        };
        bindings.push(b);
    }

    cx.bind_keys(bindings);
}

fn extract_hwnd(window: &Window) -> Option<isize> {
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(w) => Some(w.hwnd.get()),
        _ => None,
    }
}

fn main() {
    let cwd = std::env::current_dir().ok();
    let startup_file = zpad_platform::resolve_cli_file_arg(std::env::args_os(), cwd.as_deref());

    let (shell_tx, shell_rx) = mpsc::channel::<ShellEvent>();
    let (update_tx, update_rx) = mpsc::channel::<UpdateEvent>();
    let (watch_tx, watch_rx) = mpsc::channel::<std::path::PathBuf>();
    if !ensure_single_instance(startup_file.as_ref(), shell_tx.clone()) {
        return;
    }

    let app_store = zpad_storage::AppStore::default_location().ok();
    let initial_settings = app_store
        .as_ref()
        .map(|s| s.load_settings())
        .unwrap_or_default();
    let keymap_overrides = app_store
        .as_ref()
        .map(|s| s.load_keymap())
        .unwrap_or_default();

    let saved_bounds = initial_settings.window_bounds;
    let theme_settings = initial_settings.clone();
    let hotkey_enabled = initial_settings.global_hotkey_enabled;
    let hotkey_raw = initial_settings.global_hotkey.clone();

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx: &mut App| {
            gpui_kit::init(cx);
            load_embedded_fonts(cx);
            apply_kit_theme(&theme_settings, None, cx);
            bind_keys_with_overrides(cx, &keymap_overrides);

            let icon_bytes = AppAssets::get("app-icon.png").map(|f| f.data);
            #[cfg(target_os = "windows")]
            let tray_guard = zpad_platform::windows_shell::start_system_tray(
                shell_tx.clone(),
                icon_bytes.as_deref(),
            )
            .ok();

            let (hotkey_tx, hotkey_rx) = async_channel::bounded::<GlobalHotkeyEvent>(32);
            let mut hotkey_startup_warning: Option<String> = None;
            let hotkey_manager = match GlobalHotkeyManager::start(move |ev| {
                let _ = hotkey_tx.try_send(ev);
            }) {
                Ok(mgr) => {
                    if hotkey_enabled && !hotkey_raw.trim().is_empty() {
                        match GlobalHotkeyChord::parse(&hotkey_raw) {
                            Ok(chord) => {
                                if let Err(err) =
                                    mgr.set_binding(GlobalHotkeyAction::ToggleWindow, Some(chord))
                                {
                                    eprintln!("z-pad: {err}");
                                    hotkey_startup_warning = Some(err.to_string());
                                }
                            }
                            Err(err) => {
                                let msg = format!("invalid global_hotkey '{hotkey_raw}': {err}");
                                eprintln!("z-pad: {msg}");
                                hotkey_startup_warning = Some(msg);
                            }
                        }
                    }
                    Some(Arc::new(mgr))
                }
                Err(err) => {
                    eprintln!("z-pad: failed to start global hotkey thread: {err}");
                    hotkey_startup_warning = Some(format!("global hotkey unavailable: {err}"));
                    None
                }
            };

            if let Some(mgr) = hotkey_manager.clone() {
                let mgr_wake = Arc::clone(&mgr);
                cx.on_system_wake(move |_cx| {
                    for (action, err) in mgr_wake.reregister_all() {
                        eprintln!(
                            "z-pad: failed to re-register global hotkey '{}' after wake: {err}",
                            action.display_label()
                        );
                    }
                })
                .detach();

                cx.on_keyboard_layout_change(move |_cx| {
                    for (action, err) in mgr.reregister_all() {
                        eprintln!(
                            "z-pad: failed to re-register global hotkey '{}' after layout change: {err}",
                            action.display_label()
                        );
                    }
                })
                .detach();
            }

            let bounds = match saved_bounds {
                Some(wb)
                    if zpad_platform::windows_shell::is_rect_on_screen(wb.x, wb.y, wb.w, wb.h) =>
                {
                    Bounds {
                        origin: point(px(wb.x), px(wb.y)),
                        size: size(px(wb.w), px(wb.h)),
                    }
                }
                _ => Bounds::centered(
                    None,
                    size(px(workspace::DEFAULT_WINDOW_W), px(workspace::DEFAULT_WINDOW_H)),
                    cx,
                ),
            };

            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(520.0), px(360.0))),
                ..TitleBar::window_options()
            };

            let startup_file = startup_file.clone();
            let window_theme_settings = theme_settings.clone();
            let ws_update_tx = update_tx.clone();
            let window_task = gpui_kit::open_window(options, cx, move |window, cx| {
                apply_kit_theme(&window_theme_settings, Some(window), cx);
                let hwnd = extract_hwnd(window);
                #[cfg(target_os = "windows")]
                if let Some(h) = hwnd {
                    zpad_platform::windows_shell::apply_window_theme(
                        h,
                        Theme::global(cx).is_dark(),
                    );
                }

                let view = cx.new(|cx| Workspace::new(startup_file, hwnd, ws_update_tx, window, cx));

                // Keep System theme synced when OS switches dark/light mode live
                let weak_for_appearance = view.downgrade();
                window
                    .observe_window_appearance(move |window, cx| {
                        let _ = weak_for_appearance.update(cx, |ws, cx| {
                            if ws.settings.theme == ThemeMode::System {
                                apply_kit_theme(&ws.settings, Some(window), cx);
                                #[cfg(target_os = "windows")]
                                if let Some(h) = ws.hwnd {
                                    zpad_platform::windows_shell::apply_window_theme(
                                        h,
                                        Theme::global(cx).is_dark(),
                                    );
                                }
                                cx.notify();
                            }
                        });
                    })
                    .detach();

                // Close button / Alt+F4 hides to system tray; Quit stays explicit via menu/tray.
                let weak_view = view.downgrade();
                window.on_window_should_close(cx, move |window, cx| {
                    let hwnd = weak_view
                        .update(cx, |ws, _cx| {
                            ws.save_window_bounds(window);
                            ws.hwnd
                        })
                        .ok()
                        .flatten();
                    // Hide outside view.update so synchronous Win32 messages cannot re-enter GPUI.
                    if let Some(hwnd) = hwnd {
                        zpad_platform::windows_shell::hide_window(hwnd);
                    }
                    false
                });

                view
            });

            cx.spawn(async move |cx| {
                #[cfg(target_os = "windows")]
                let _keep_tray = tray_guard;
                let _keep_hotkeys = hotkey_manager;

                let Ok((win_handle, view)) = window_task.await else {
                    return;
                };

                if let Some(warning) = hotkey_startup_warning {
                    cx.update(|cx| {
                        view.update(cx, |ws, cx| {
                            ws.flash(warning);
                            cx.notify();
                        });
                    });
                }

                // Zero-polling global hotkey loop woken immediately by async-channel.
                let hotkey_win = win_handle;
                let hotkey_view = view.clone();
                cx.spawn(async move |cx| {
                    while let Ok(ev) = hotkey_rx.recv().await {
                        match ev.action {
                            GlobalHotkeyAction::ToggleWindow => {
                                let hwnd = cx.update(|cx| hotkey_view.read(cx).hwnd);
                                let Some(hwnd) = hwnd else {
                                    continue;
                                };
                                // Toggle outside view.update so synchronous Win32 messages
                                // cannot re-enter GPUI, and skip window.activate_window() so
                                // GPUI 0.3 does not inject synthetic VK_MENU while Alt+L fires.
                                match zpad_platform::windows_shell::toggle_window(hwnd) {
                                    WindowToggleResult::Shown => {
                                        cx.update(|cx| {
                                            let _ = hotkey_win.update(cx, |_, window, cx| {
                                                hotkey_view.update(cx, |ws, cx| {
                                                    ws.reconcile_active_tab(window, cx);
                                                    ws.focus_active_editor(window, cx);
                                                });
                                            });
                                        });
                                    }
                                    WindowToggleResult::Hidden => {
                                        cx.update(|cx| {
                                            let _ = hotkey_win.update(cx, |_, window, cx| {
                                                hotkey_view.update(cx, |ws, _cx| {
                                                    ws.save_window_bounds(window);
                                                });
                                            });
                                        });
                                    }
                                }
                            }
                        }
                    }
                })
                .detach();

                // One non-blocking silent update check shortly after launch in release builds.
                if !cfg!(debug_assertions) {
                    let startup_update_tx = update_tx.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_secs(4));
                        let result =
                            zpad_platform::updater::check_for_update(env!("CARGO_PKG_VERSION"));
                        let _ = startup_update_tx.send(UpdateEvent::CheckResult {
                            manual: false,
                            result,
                        });
                    });
                }

                let mut file_watcher = zpad_platform::file_watcher::FileWatcher::start(watch_tx).ok();
                let mut last_watched_files: Vec<std::path::PathBuf> = Vec::new();
                let mut was_window_active = false;

                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(120))
                        .await;

                    // Drain background update check / download events
                    while let Ok(ev) = update_rx.try_recv() {
                        cx.update(|cx| {
                            view.update(cx, |ws, cx| ws.on_update_event(ev, cx));
                        });
                    }

                    // Drain IPC / tray events
                    while let Ok(ev) = shell_rx.try_recv() {
                        match ev {
                            ShellEvent::ShowPanel => {
                                // Bring to front outside view.update so synchronous Win32
                                // activation messages cannot re-enter GPUI while borrowed.
                                #[cfg(target_os = "windows")]
                                {
                                    let hwnd = cx.update(|cx| view.read(cx).hwnd);
                                    if let Some(hwnd) = hwnd {
                                        zpad_platform::windows_shell::bring_to_front(hwnd);
                                    }
                                }
                                cx.update(|cx| {
                                    let _ = win_handle.update(cx, |_, window, cx| {
                                        view.update(cx, |ws, cx| {
                                            ws.reconcile_active_tab(window, cx);
                                            ws.focus_active_editor(window, cx);
                                        });
                                        window.activate_window();
                                    });
                                });
                            }
                            ShellEvent::OpenFile(path) => {
                                #[cfg(target_os = "windows")]
                                {
                                    let hwnd = cx.update(|cx| view.read(cx).hwnd);
                                    if let Some(hwnd) = hwnd {
                                        zpad_platform::windows_shell::bring_to_front(hwnd);
                                    }
                                }
                                cx.update(|cx| {
                                    let _ = win_handle.update(cx, |_, window, cx| {
                                        view.update(cx, |ws, cx| {
                                            ws.open_file_path(path, window, cx);
                                        });
                                        window.activate_window();
                                    });
                                });
                            }
                            ShellEvent::QuitRequested => {
                                let allow = cx.update(|cx| {
                                    win_handle
                                        .update(cx, |_, window, cx| {
                                            view.update(cx, |ws, cx| ws.request_quit(window, cx))
                                        })
                                        .unwrap_or(true)
                                });
                                if allow {
                                    cx.update(|cx| cx.quit());
                                    return;
                                }
                                #[cfg(target_os = "windows")]
                                {
                                    let hwnd = cx.update(|cx| view.read(cx).hwnd);
                                    if let Some(hwnd) = hwnd {
                                        zpad_platform::windows_shell::bring_to_front(hwnd);
                                    }
                                }
                                cx.update(|cx| {
                                    let _ = win_handle.update(cx, |_, window, _| {
                                        window.activate_window();
                                    });
                                });
                            }
                        }
                    }

                    // Keep parent-dir watcher synced with open file-backed tabs and drain changes.
                    let mut changed_paths = Vec::new();
                    while let Ok(p) = watch_rx.try_recv() {
                        changed_paths.push(p);
                    }
                    let open_files = cx.update(|cx| view.read(cx).open_file_paths());
                    if open_files != last_watched_files {
                        if let Some(fw) = file_watcher.as_mut() {
                            fw.sync_files(&open_files);
                        }
                        last_watched_files = open_files;
                    }

                    let is_active = cx
                        .update(|cx| {
                            win_handle
                                .update(cx, |_, window, _| window.is_window_active())
                                .unwrap_or(false)
                        });
                    let gained_focus = is_active && !was_window_active;
                    was_window_active = is_active;

                    if gained_focus {
                        cx.update(|cx| {
                            let _ = win_handle.update(cx, |_, window, cx| {
                                view.update(cx, |ws, cx| {
                                    ws.reconcile_all_file_tabs(window, cx);
                                });
                            });
                        });
                    } else if !changed_paths.is_empty() {
                        cx.update(|cx| {
                            let _ = win_handle.update(cx, |_, window, cx| {
                                view.update(cx, |ws, cx| {
                                    ws.reconcile_changed_paths(&changed_paths, window, cx);
                                });
                            });
                        });
                    }

                    // Expire flash messages & flush debounced persistence / spell check
                    cx.update(|cx| {
                        view.update(cx, |ws, cx| {
                            let mut notify = ws.expire_flash();
                            if ws.maybe_flush_debounced(cx) {
                                notify = true;
                            }
                            if notify {
                                cx.notify();
                            }
                        });
                    });
                }
            })
            .detach();
        });
}
