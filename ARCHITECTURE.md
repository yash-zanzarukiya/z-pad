# Z Pad (GPUI) — Architecture

Native Rust desktop note-taker and single-file editor built on **GPUI 0.3** via **`gpui-kit = "=1.2.0"`** (`gpui-base` + `gpui-component` + `gpui-kit-assets`), targeting Zed-class editing, scrolling, IME, window chrome, and strict data safety.

---

## 1. Product Scope

- **Internal notes:** Owned by Z Pad (`tabs/*.md`), never stale, background drafts supported, taggable, recoverable via 3-day trash bin.
- **Single-file editor:** Full encoding/EOL fidelity, external-change detection, conflict safety, and crash-safe atomic writes.
- **Single-instance CLI forwarding:** Launching `z-pad.exe path/to/file` focuses the running window and opens the file via real Win32 named pipe (`CreateNamedPipeW`).
- **System tray, global hotkey & release-only autostart:** Tray icon (`Open Z Pad` / `Quit` + left-click), close-to-tray, native Win32 `RegisterHotKey` toggle (`Alt+L` default via `settings.json`, dedicated `GetMessageW` thread + `async-channel` wakeup), and marker-gated release-only autostart (`CREATE_NO_WINDOW`).
- **Dropped:** Text injection / snippet workflow, `tauri-apps/global-hotkey` crate dependency, and v0.1 hand-rolled editor/buffer/theme crates.

---

## 2. Non-Negotiable Data & Safety Invariants

1. **Closed encoding enum (`FileEncoding`):** `Utf8`, `Utf8Bom`, `Utf16Le`, `Utf16Be`, `Windows1252`. Unknown encodings are refused on write.
   - Lossy decode flags the tab read-only until Save As (`F12`).
   - Lossy encode (Windows-1252) surfaces a warning flash; UTF-16 encoding handles surrogate pairs directly.
2. **Closed line-ending enum (`FileEol`):** `Lf`, `Crlf`, `Cr`. Internal buffer normalized to `\n`; original EOL restored on write.
3. **Crash-safe atomic writes:** Unique sibling temp file -> `sync_all()` -> atomic rename.
4. **mtime-anchored sync stamp:** `mtime` sampled before read and after write; exact Unix-ms equality.
5. **Derived dirtiness & conflict safety:**
   - Dirty derived from `pristine_content`, `saved_encoding`, and `saved_eol`.
   - `conflict = dirty && stale`. Neither side is silently discarded.
   - `flush_all_before_quit` probes `mtime` and skips conflicted tabs.
   - `close_tab` refuses to silently drop conflicted or failed-flush file-backed tabs.
6. **Serialized settings (`SettingsStore`):** All `settings.json` writes go through a single serialized `read -> modify -> atomic write` path.
7. **Corrupt `tabs.json` recovery:** Moved aside to `tabs.json.corrupt-<timestamp>` with a status flash; `tabs/*.md` remain untouched.
8. **Separate dev/prod storage:** Debug uses `z-pad-gpui-dev`; release uses `z-pad-gpui`.

---

## 3. Cargo Workspace Layout

4-crate workspace:

```text
z-pad/
├── Cargo.toml                 # workspace root (gpui-kit = "=1.2.0", tree-sitter grammars)
├── ARCHITECTURE.md
├── assets/
│   ├── fonts/                 # Geist Sans & Geist Mono (embedded via rust-embed)
│   └── app-icon.{ico,png}
└── crates/
    ├── zpad-core/             # Pure domain types: encoding, eol, freshness, language, fuzzy, settings, tab meta
    ├── zpad-storage/          # Atomic FS, file_ops, AppStore, bin expiry, serialized SettingsStore & keymap
    ├── zpad-platform/         # Windows shell: CreateNamedPipeW single-instance IPC, tray icon, DWM dark sync, IsIconic bring_to_front, MonitorFromRect bounds validation, CREATE_NO_WINDOW autostart
    └── zpad-app/              # GPUI Kit desktop binary (z-pad)
        └── src/
            ├── actions.rs     # gpui_kit::actions! definitions
            ├── main.rs        # gpui_kit::application() + init + TitleBar::window_options() + theme/appearance observer + tray/IPC loop
            ├── workspace.rs   # Per-tab Entity<EditorState>, InputState modals, debounced 350ms persistence, conflict/close/bin/settings logic
            └── render.rs      # TitleBar, TabBar (drag-reorder, middle-click close, context menu), banners, Editor, interactive TextView::markdown, status bar, palettes
```

---

## 4. UI & Editor Engine (`gpui-kit 1.2.0`)

- **Editor (`Editor` / `EditorState`):** Delegates editing to `gpui-kit`'s rope-backed engine (`ropey 2.0.0-beta.1`) with display/wrap/fold maps, `EntityInputHandler` IME, coalesced undo/redo, multi-cursor (`Ctrl+D`), native `Scrollbar`, built-in `Ctrl+F`/`Ctrl+H` search/replace (case, whole-word, regex), auto-close pairs, bracket matching, indent guides, gutter, and Tree-sitter highlighting (`bash`, `css`, `diff`, `html`, `javascript`, `markdown`, `markdown-inline`, `python`, `rust`, `sql`, `toml`, `tsx`, `typescript`, `yaml`).
- **Markdown Preview (`TextView::markdown`):** Native selectable, scrollable preview toggled via `Ctrl+M` with interactive task-list checkboxes (`on_task_toggle`) updating the underlying `EditorState`.
- **Window Chrome (`TitleBar`):** Built on `TitleBar::window_options()` for Windows native drag, double-click maximize, Aero Snap, DPI resize borders, and Minimize/Maximize/Close controls.
- **Tabs (`TabBar` + `Tab`):** Underline tabs with overflow menu, drag-reorder (pinned/unpinned boundary guarded), middle-click close, per-tab close button, dirty/lossy/conflict dots, and right-click `TabBar::context_menu`.
- **Palettes & Modals (`Input` / `InputState`):** `Ctrl+P` (Notes), `Ctrl+K` (Commands), `Ctrl+R` (Recent), `Ctrl+Shift+D` (Trash Bin), `F2` (Rename & Tags), language/encoding/EOL pickers, with `capture_key_down` handling `Up`/`Down`/`Escape` (and `Tab` inside Rename modal) before `Input`'s own keybindings.
- **Theme & Fonts:** Embedded `Geist Sans` and `Geist Mono`, live OS appearance observer for `System` mode, DWM dark/light sync, clamped font zoom (`Ctrl+=`/`-`/`0`).

---

## 5. Configuration & Shortcuts

Stored in `z-pad-gpui/` (release) or `z-pad-gpui-dev/` (debug):
- `settings.json`: theme, font families & sizes, tab size, soft wrap, show whitespace, line numbers, global hotkey (`global_hotkey_enabled`, `global_hotkey`), validated window bounds, recent files.
- `keymap.json`: optional user keybinding overrides layered onto defaults.

Default shortcuts: `Ctrl+N` new note, `Ctrl+O` open file, `Ctrl+S` save, `F12` save as, `Ctrl+W` close tab, `Ctrl+Tab`/`Ctrl+Shift+Tab` cycle tabs, `Ctrl+M` toggle preview, `Ctrl+F`/`Ctrl+H` find/replace, `Ctrl+D` next occurrence, `Ctrl+/` toggle comment, `Ctrl+P` notes, `Ctrl+K` commands, `Ctrl+R` recent, `Ctrl+Shift+D` trash bin, `F2` rename & tags, `Ctrl+=`/`-`/`0` zoom, `Ctrl+Shift+Backspace` delete note to bin, `Ctrl+Q` quit.
