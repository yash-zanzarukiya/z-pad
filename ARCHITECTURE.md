# Z Pad (GPUI) — Architecture

Native Rust desktop note-taker and single-file editor built on **GPUI 0.3** via **`gpui-kit = "=1.2.0"`** (`gpui-base` + `gpui-component` + `gpui-kit-assets`), using `mimalloc` as the global allocator and targeting Zed-class editing, scrolling, IME, window chrome, and strict data safety.

---

## 1. Product Scope

- **Internal notes:** Owned by Z Pad (`tabs/*.md`), never stale, background drafts supported, taggable, recoverable via 3-day trash bin.
- **Single-file editor:** Full encoding/EOL fidelity, external-change detection, conflict safety, and crash-safe atomic writes.
- **Single-instance CLI forwarding:** Launching `zp [file...]` (via `crates/zp-cli` -> `z-pad.exe`) focuses the running window and opens existing or new non-existent file paths via Win32 named pipe (`CreateNamedPipeW`).
- **System tray & global hotkey:** Tray icon (`Open Z Pad` / `Quit` + left-click), close-to-tray (window close button, `Alt+F4`, and `Escape` when no overlay or find bar is open), and native Win32 `RegisterHotKey` toggle (`Alt+L` default via `settings.json`, dedicated `GetMessageW` thread + `async-channel` wakeup).
- **Native spell check & Markdown preview:** OS `ISpellChecker` wavy underline decorations in the editor and selectable, scrollable `TextView::markdown` preview with interactive task-list checkboxes.
- **Distribution & updates:** Per-user Inno Setup 6 Windows installer (file associations, Explorer context menu, optional autostart) and SHA-256-verified GitHub Releases auto-updater.
- **Dropped:** Text injection / snippet workflow, `tauri-apps/global-hotkey`, in-app autostart management (moved to installer), and v0.1 hand-rolled editor/buffer/theme crates.

---

## 2. Non-Negotiable Data & Safety Invariants

1. **Closed encoding enum (`FileEncoding`):** `Utf8`, `Utf8Bom`, `Utf16Le`, `Utf16Be`, `Windows1252`. Unknown encodings are refused on write.
   - Lossy decode flags the tab read-only until Save As (`F12`).
   - Lossy encode (Windows-1252) surfaces a warning flash; UTF-16 encoding handles surrogate pairs directly.
2. **Closed line-ending enum (`FileEol`):** `Lf`, `Crlf`, `Cr`. Internal buffer normalized to `\n`; original EOL restored on write.
3. **Crash-safe atomic writes:** Unique sibling temp file -> `sync_all()` -> atomic rename.
4. **mtime-anchored sync stamp:** `mtime` sampled before read and after write; exact Unix-ms equality.
5. **Derived dirtiness, conflict safety & open guards:**
   - Dirty derived from `pristine_content`, `saved_encoding`, and `saved_eol`.
   - `conflict = dirty && stale`. Neither side is silently discarded.
   - `save_active` probes `mtime` before writing (including when a never-saved CLI path was created externally on disk) and blocks overwrite on conflict.
   - Closing tabs, quitting, or installing an update prompts **Save / Don't Save / Cancel** for dirty or conflicted file-backed tabs instead of overwriting external files silently.
   - `read_file_encoded` enforces a 20 MB hard cap (`MAX_OPEN_FILE_BYTES`) and rejects binary files containing NUL bytes within the leading 8 KB sniff window (excluding UTF-16 BOM files).
6. **Undo-safe programmatic clear:** `clear_active_content` (`Ctrl+Q`) calls `EditorState::replace_all("")` instead of `set_value("")` so clearing a note records an atomic undo step and preserves prior undo history.
7. **Serialized settings (`SettingsStore`):** All `settings.json` writes go through a single serialized `read -> modify -> atomic write` path.
8. **Corrupt `tabs.json` recovery:** Moved aside to `tabs.json.corrupt-<timestamp>` with a status flash; `tabs/*.md` remain untouched.
9. **Verified updates:** `download_and_verify_installer` requires HTTPS URLs and checks the installer SHA-256 against `SHA256SUMS.txt` (max 200 MB); missing checksums are refused.
10. **Separate dev/prod storage:** Debug uses `z-pad-gpui-dev`; release uses `z-pad-gpui`.

---

## 3. Workspace Layout

5-crate Rust workspace (`edition = "2024"`, `resolver = "2"`, current version `0.2.1`):

```text
z-pad/
├── Cargo.toml                     # Workspace root (gpui-kit = "=1.2.0", tree-sitter grammars, release LTO)
├── ARCHITECTURE.md
├── .github/workflows/release.yml  # Tag-driven Windows installer & GitHub Release workflow
├── scripts/release.ps1            # Version bump, tag, and push helper
├── installer/
│   ├── z-pad.iss                  # Inno Setup 6 per-user installer script
│   └── build-installer.ps1        # Compiles release binary (optional -SkipBuild) & installer, prints SHA256
├── assets/
│   ├── fonts/                     # Geist Sans & Geist Mono (embedded via rust-embed)
│   ├── icons/zed/                 # Official Zed SVG icons
│   └── app-icon.{ico,png}         # Embedded window/tray/PE icon
└── crates/
    ├── zpad-core/                 # Pure domain logic (zero GPUI/OS deps)
    │   └── src/
    │       ├── encoding.rs        # FileEncoding & FileEol enums
    │       ├── error.rs           # FileIoError & StorageError
    │       ├── fuzzy.rs           # Subsequence fuzzy matcher
    │       ├── hotkey.rs          # GlobalHotkeyAction & GlobalHotkeyChord parser/validator
    │       ├── language.rs        # LanguageId detection & metadata
    │       ├── outline.rs         # Single-file symbol/heading outline extractor
    │       ├── settings.rs        # Settings, ThemeMode, ThemePreset, WindowBounds, KeymapConfig
    │       ├── tab.rs             # TabId, TabMeta, Tab, TabsIndex, BinEntry, Freshness, ViewMode
    │       ├── text_util.rs       # Line/col parsing, filename sanitization, Windows verbatim path helpers
    │       └── updater.rs         # Semver parsing, GitHub Release JSON & SHA256SUMS parsing
    ├── zpad-storage/              # Persistence & file I/O
    │   └── src/
    │       ├── atomic.rs          # Sibling temp + sync_all + atomic rename
    │       ├── file_ops.rs        # Encoded read/write, EOL detection/normalization, mtime sampling
    │       └── app_store.rs       # AppStore, 3-day bin expiry, corrupt index backup, serialized SettingsStore
    ├── zpad-platform/             # OS & network integration
    │   └── src/
    │       ├── lib.rs             # CLI file arg resolution, OS dark-mode probe (CREATE_NO_WINDOW), open_external
    │       ├── file_watcher.rs    # Non-recursive parent-dir notify watcher for live reload & conflict detection
    │       ├── global_hotkey.rs   # Dedicated RegisterHotKey/GetMessageW thread (Win32)
    │       ├── spell_check.rs     # Native Windows ISpellChecker wrapper + UTF-16->UTF-8 range conversion
    │       ├── updater.rs         # Blocking reqwest (rustls) GitHub Releases check, SHA-256 downloader, silent launch
    │       └── windows_shell.rs   # Named-pipe IPC, system tray, DWM theme sync, toggle/hide/reset/bounds checks
    ├── zp-cli/                    # Zero-dependency CLI launcher (`zp.exe`) forwarding resolved paths to sibling `z-pad.exe`
    └── zpad-app/                  # GPUI Kit desktop binary (`z-pad`, optional `driver` feature)
        ├── build.rs               # Embeds Windows PE icon & VERSIONINFO via embed-resource
        └── src/
            ├── actions.rs         # gpui_kit::actions!(zpad, [...]) definitions
            ├── icons.rs           # Embedded Zed SVGs + minimal custom marks (ZPAD_MARK, spell check, etc.)
            ├── main.rs            # MiMalloc, font loading, keybindings, tray/hotkey/IPC/updater loop
            ├── spell_check.rs     # ZpadSpellChecker adapter & EditorState wavy-underline decoration builder
            ├── zed_theme.rs       # 1:1 Vercel & One (Dark/Light) ThemeConfig JSON + ZedTokens palette
            ├── workspace.rs       # Per-tab Entity<EditorState>, modals, 350ms debounced save, closed-tab stack, updater state
            └── render.rs          # TitleBar/merged TabBar, toolbar, find bar, banners, Editor, TextView::markdown, status bar, overlays
```

---

## 4. UI & Editor Engine (`gpui-kit 1.2.0`)

- **Editor (`Editor` / `EditorState`):** Rope-backed engine with display/wrap/fold maps, `EntityInputHandler` IME, coalesced undo/redo, multi-cursor (`Ctrl+D`, `Ctrl+Shift+L`, `Ctrl+Alt+Up`/`Down`, `Alt+Up`/`Down`, `Shift+Alt+Up`/`Down`, `Ctrl+Shift+K`, `Ctrl+/`), native `Scrollbar`, built-in `Ctrl+F`/`Ctrl+H` find/replace, auto-close pairs, bracket matching, indent guides, gutter folding (plus palette commands for fold all / unfold all / level 1–2), per-tab auto-detected indentation and undoable tab/space conversion, and Tree-sitter highlighting (`astro`, `bash`, `c`, `cmake`, `cpp`, `csharp`, `css`, `diff`, `go`, `graphql`, `html`, `java`, `javascript`, `json`, `kotlin`, `lua`, `make`, `markdown`, `markdown-inline`, `php`, `proto`, `python`, `ruby`, `rust`, `sql`, `svelte`, `swift`, `toml`, `tsx`, `typescript`, `yaml`, `zig`). `gpui-kit 1.2.0` has no `tree-sitter-powershell` grammar and disables `syntect` while `tree-sitter` is enabled.
- **Spell Check (`ZpadSpellChecker`):** Off by default. Bridges `zpad_platform::spell_check::NativeSpellChecker` to GPUI Kit's `SpellChecker` trait. Because `gpui-base 1.2.0` does not auto-render misspellings in `Editor` mode, `build_spell_decorations` attaches wavy `TextDecoration` underlines (debounced 250 ms on edit when enabled) while skipping the word currently touching the caret.
- **Markdown Preview (`TextView::markdown`):** Selectable, scrollable preview toggled via `Ctrl+M` with interactive task-list checkboxes (`on_task_toggle`) writing back to the underlying `EditorState`.
- **Window Chrome & Layout:** Optional `TitleBar` (`show_title_bar`). When hidden, the Z Pad logo menu merges into the left side of the tab bar (`as_title_bar`). Built on `TitleBar::window_options()` for native drag, double-click maximize, Aero Snap, DPI resize borders, and min size `520x360`.
- **Tabs & History:** Pinned/unpinned underline tabs with overflow menu, drag-reorder (pinned boundary guarded), middle-click close, per-tab close button, dirty/lossy/conflict dots, right-click context menu, and a recently-closed stack (`MAX_CLOSED_TABS = 20`, `Ctrl+Shift+T`).
- **Palettes & Overlays (`PaletteKind`):** `Notes` (`Ctrl+P`), `Commands` (`Ctrl+K`), `Recent` (`Ctrl+R`), `Bin` (`Ctrl+Shift+D`, `Delete` key support), `Outline` (`Ctrl+Shift+O`), `RenameMeta` (`F2`), `GoToLine` (`Ctrl+G`), `Languages`, `Encodings`, `Eols`, and `Themes`, plus the close/quit-confirmation overlay and update banner.
- **JSON helpers:** Pure `serde_json` pretty-print, minify, and debounced inline syntax-error diagnostics via `EditorState::diagnostics_mut()` (zero LSP).
- **Themes & Fonts:** Two upstream theme presets — **Vercel** (default) and **One** — each with Dark and Light variants (`ThemeMode`: `System`, `Dark`, `Light`). Live OS appearance observer updates `System` mode and syncs Windows DWM chrome. Embedded `Geist` (`Regular`/`Medium`/`SemiBold`/`Bold`/`Italic`/`BoldItalic`) and `Geist Mono` variable fonts with clamped independent editor and UI zoom.
- **Live Verification Driver:** Optional `driver` Cargo feature (`gpui-kit/driver`) enables in-process D3D11 screenshot and input automation in debug builds; omitted from release builds.

---

## 5. Windows Integration, Packaging & Release

- **Single-instance IPC:** Mutex `Local\ZPadGPUI_SingleInstance_v2` and overlapped inbound pipe `\\.\pipe\zpad-gpui-single-instance-v2` supporting `SHOW` and `OPEN:<path>`.
- **Tray & Window Lifecycle:** `tray-icon` runs with `Open Z Pad` / `Quit` and left-click restore. Closing the window saves bounds and hides to tray; explicit `Quit` runs conflict-safe flushing. `bring_to_front` and `hide_window` execute outside `view.update` so synchronous Win32 activation messages cannot re-enter GPUI borrows.
- **Global Hotkey:** `GlobalHotkeyManager` registers `MOD_NOREPEAT` chords on a dedicated Win32 message thread, toggles hide/restore via `toggle_window`, and re-registers all bindings on `cx.on_system_wake` and `cx.on_keyboard_layout_change`.
- **Auto-Updater:** Release builds perform one silent check 4 seconds after launch (`zpad_platform::updater::check_for_update`), plus manual check from the command palette/menu. Downloads save to `%TEMP%\z-pad-updates\`, verify SHA-256 against `SHA256SUMS.txt`, and launch the Inno Setup installer silently.
- **Installer & CI:** `installer/z-pad.iss` installs per-user (`PrivilegesRequired=lowest`, zero UAC) to `%LOCALAPPDATA%\Programs\Z Pad`, bundles `z-pad.exe` and `zp.exe`, registers `App Paths\zp.exe` (and optional user `PATH` entry), plus optional `.md`/`.markdown`/`.txt` associations, Explorer right-click menu, autostart, and desktop icon. `.github/workflows/release.yml` runs on `v*` tags, verifies the tag matches `Cargo.toml`, tests `zpad-core`/`zpad-storage`/`zpad-platform`/`zp-cli` (skipping `zpad-app` so CI does not compile `gpui-kit` twice), builds the release binaries, generates `ZPad-Setup-{version}.exe` + `SHA256SUMS.txt`, and publishes the GitHub Release. `scripts/release.ps1` automates bumping, tagging, and pushing.

---

## 6. Configuration & Shortcuts

Stored under `%APPDATA%\z-pad-gpui\` (release) or `%APPDATA%\z-pad-gpui-dev\` (debug):

- `tabs.json`, `tabs/*.md`, and 3-day trash bin data managed by `AppStore`.
- `settings.json`:
  - `theme` (`system`), `theme_preset` (`vercel`), `ui_font_family` (`"Geist"`), `mono_font_family` (`"Geist Mono"`)
  - `font_size` (`18.5`, clamped `9.0..=32.0`), `ui_font_size` (`22.0`, clamped `10.0..=28.0`), `tab_size` (`4`)
  - `soft_wrap` (`true`), `show_whitespace` (`false`), `line_numbers` (`true`), `spell_check` (`false`), `show_title_bar` (`true`)
  - `global_hotkey_enabled` (`true`), `global_hotkey` (`"Alt+L"`)
  - `window_bounds` (validated on-screen via `MonitorFromRect`), `recent_files` (max `30`)
- `keymap.json`: optional `bindings` map (`action_name -> key_chord`) covering all actions in `crates/zpad-app/src/actions.rs`.

### Default Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl+N` / `Ctrl+T` | New note |
| `Ctrl+O` | Open file |
| `Ctrl+S` / `F12` | Save / Save As |
| `Ctrl+W` / `Ctrl+Shift+W` | Close tab / Close all tabs |
| `Ctrl+Shift+T` | Reopen closed tab |
| `Ctrl+1..9` | Select tab by index |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / Previous tab |
| `Ctrl+.` | Toggle pin tab |
| `Ctrl+Shift+C` | Copy tab path |
| `Ctrl+Q` | Clear active tab content (undoable via `Ctrl+Z`) |
| `Ctrl+Shift+Backspace` | Move note to trash bin |
| `Ctrl+M` | Toggle Markdown preview |
| `Alt+Z` | Toggle soft wrap |
| `Ctrl+F` / `Ctrl+H` | Find / Replace |
| `Ctrl+G` / `Ctrl+Shift+O` | Go to line / Go to symbol (outline) |
| `Ctrl+P` / `Ctrl+K` / `Ctrl+R` / `Ctrl+Shift+D` | Notes / Commands / Recent / Trash Bin palette |
| `F2` | Rename note & edit tags |
| `Ctrl+=` (`+`) / `Ctrl+-` / `Ctrl+0` | Editor zoom in / out / reset zoom & window bounds |
| `Ctrl+Shift+=` (`+`) / `Ctrl+Shift+-` (`_`) / `Ctrl+Shift+0` | UI zoom in / out / reset |
| `Escape` | Dismiss overlay/find bar, or hide window to tray |
| `Alt+L` (global) | Toggle window visibility |

Editor-scoped built-ins (`Input && mode == editor`): `Ctrl+D` next occurrence, `Ctrl+Shift+L` all occurrences, `Ctrl+/` toggle comments, `Alt+Up`/`Down` move line, `Shift+Alt+Up`/`Down` copy line, `Ctrl+Shift+K` delete line.
