use gpui_kit::{
    AppContext as _, ClipboardItem, Context, Entity, FocusHandle, PathPromptOptions, ScrollHandle,
    Subscription, Window,
    component::{
        Theme,
        input::{EditorState, InputEvent, InputState, TabSize},
    },
    px,
};
use std::path::{Path, PathBuf};
use zpad_core::{
    BinEntry, FileEncoding, FileEol, Freshness, LanguageId, Settings, Tab, TabId, TabMeta,
    TabsIndex, ViewMode, fuzzy_match,
};
use zpad_storage::{
    AppStore, LoadedTabsIndex, SettingsStore, file_mtime_ms, now_ms, read_file_encoded,
    write_file_encoded,
};

pub fn compact_display_path(path: &std::path::Path) -> String {
    let comps: Vec<String> = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    if comps.len() <= 3 {
        return comps.join("/");
    }
    let tail = &comps[comps.len() - 3..];
    tail.join("/")
}

pub fn compact_parent_dir(path: &std::path::Path) -> String {
    let Some(parent) = path.parent() else {
        return String::new();
    };
    compact_display_path(parent)
}

fn strip_windows_verbatim_prefix(path: PathBuf) -> PathBuf {
    #[cfg(target_os = "windows")]
    if let Some(s) = path.to_str()
        && let Some(rest) = s.strip_prefix(r"\\?\")
        && !rest.starts_with(r"UNC\")
    {
        return PathBuf::from(rest);
    }
    path
}

fn normalize_file_path(path: PathBuf) -> PathBuf {
    if let Ok(canon) = std::fs::canonicalize(&path) {
        strip_windows_verbatim_prefix(canon)
    } else {
        strip_windows_verbatim_prefix(path)
    }
}

fn paths_match(a: &Path, b: &Path) -> bool {
    let na = normalize_file_path(a.to_path_buf());
    let nb = normalize_file_path(b.to_path_buf());
    #[cfg(target_os = "windows")]
    {
        na.to_string_lossy()
            .replace('/', "\\")
            .eq_ignore_ascii_case(&nb.to_string_lossy().replace('/', "\\"))
    }
    #[cfg(not(target_os = "windows"))]
    {
        na == nb
    }
}

fn sanitize_suggested_filename(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '-',
            c if c.is_control() => '-',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim_matches(|c: char| c == ' ' || c == '.');
    if trimmed.is_empty() {
        "note.md".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn language_to_kit_name(lang: LanguageId) -> &'static str {
    match lang {
        LanguageId::PlainText => "plaintext",
        LanguageId::Markdown => "markdown",
        LanguageId::Json => "json",
        LanguageId::Toml => "toml",
        LanguageId::Yaml => "yaml",
        LanguageId::JavaScript => "javascript",
        LanguageId::TypeScript => "typescript",
        LanguageId::Html => "html",
        LanguageId::Css => "css",
        LanguageId::Rust => "rust",
        LanguageId::Python => "python",
        LanguageId::Shell => "bash",
        LanguageId::PowerShell => "powershell",
        LanguageId::Sql => "sql",
        LanguageId::Diff => "diff",
    }
}

pub struct OpenTab {
    pub meta: TabMeta,
    pub editor: Entity<EditorState>,
    pub pristine_content: Option<String>,
    pub saved_encoding: Option<FileEncoding>,
    pub saved_eol: Option<FileEol>,
    pub conflict: bool,
    pub stale: bool,
    pub content_dirty_disk: bool,
    _sub: Subscription,
}

impl OpenTab {
    pub fn display_title(&self, cx: &gpui_kit::App) -> String {
        if let Some(title) = self.meta.title.as_deref().map(str::trim)
            && !title.is_empty()
        {
            return title.to_string();
        }
        if let Some(path) = &self.meta.file_path
            && let Some(name) = path.file_name().and_then(|n| n.to_str())
        {
            return name.to_string();
        }
        let text = self.editor.read(cx).value();
        zpad_core::tab::derive_title_from_content(&text).unwrap_or_else(|| "Untitled".to_string())
    }

    pub fn recompute_dirty(&mut self, cx: &gpui_kit::App) -> bool {
        if self.meta.is_file_backed() {
            let text_changed = self
                .pristine_content
                .as_deref()
                .is_some_and(|p| self.editor.read(cx).value().as_ref() != p);
            let enc_changed = self.meta.file_encoding != self.saved_encoding;
            let eol_changed = self.meta.file_eol != self.saved_eol;
            self.meta.is_dirty = text_changed || enc_changed || eol_changed;
        } else {
            self.meta.is_dirty = false;
        }
        self.meta.is_dirty
    }

    pub fn to_tab_record(&self, cx: &gpui_kit::App) -> Tab {
        Tab {
            meta: self.meta.clone(),
            content: self.editor.read(cx).value().to_string(),
            pristine_content: self.pristine_content.clone(),
            conflict: self.conflict,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteKind {
    Notes,
    Commands,
    Recent,
    Bin,
    Languages,
    Encodings,
    Eols,
    Themes,
    RenameMeta,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteIcon {
    Note,
    File,
    Plus,
    FolderOpen,
    Save,
    SaveAs,
    Preview,
    Search,
    Pin,
    Rename,
    Close,
    Trash,
    Theme,
    Wrap,
    Lines,
    Whitespace,
    Language,
    Encoding,
    Eol,
    Recent,
    Reload,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Quit,
    Check,
}

#[derive(Clone)]
pub struct PaletteItem {
    pub id: String,
    pub label: String,
    pub subtitle: String,
    pub icon: PaletteIcon,
    pub language: Option<LanguageId>,
    pub shortcut: Option<&'static str>,
    pub badge: Option<String>,
    pub active: bool,
    pub score: i32,
}

const WELCOME_NOTE: &str = r#"# Z Pad

A fast, local-first Markdown note-taker and single-file editor built with Rust and GPUI.

## Keyboard Shortcuts

| Action | Shortcut |
| :--- | :--- |
| New note | `Ctrl+N` |
| Open file | `Ctrl+O` |
| Save / Save As | `Ctrl+S` / `F12` |
| Toggle preview | `Ctrl+M` |
| Command palette | `Ctrl+K` |
| Notes browser | `Ctrl+P` |
| Recent files | `Ctrl+R` |
| Find / Replace | `Ctrl+F` / `Ctrl+H` |
| Rename and tags | `F2` |
| Trash bin | `Ctrl+Shift+D` |
| Multi-cursor next | `Ctrl+D` |
| Close tab | `Ctrl+W` |

## Quick Checks

- [x] Atomic disk writes with mtime conflict detection
- [x] Encoding and line-ending preservation across saves
- [ ] Press `Ctrl+M` to inspect the rendered preview
- [ ] Press `Ctrl+K` to open the command palette

```rust
fn main() {
    println!("Z Pad 0.2");
}
```
"#;

pub struct Workspace {
    pub store: AppStore,
    pub settings_store: SettingsStore,
    pub settings: Settings,
    pub hwnd: Option<isize>,

    pub tabs: Vec<OpenTab>,
    pub active_tab_id: Option<TabId>,
    pub bin_entries: Vec<BinEntry>,

    pub palette: Option<PaletteKind>,
    pub palette_input: Entity<InputState>,
    pub palette_selected: usize,
    pub palette_scroll: ScrollHandle,
    pub rename_title_input: Entity<InputState>,
    pub rename_tags_input: Entity<InputState>,
    pub rename_focus_tags: bool,
    pub find_open: bool,
    pub find_replace_open: bool,
    pub find_case_sensitive: bool,
    pub find_whole_word: bool,
    pub find_regex: bool,
    pub find_focus_replace: bool,
    pub find_input: Entity<InputState>,
    pub replace_input: Entity<InputState>,
    _input_subs: Vec<Subscription>,

    pub focus_handle: FocusHandle,
    pub status_flash: Option<String>,
    pub status_flash_until_ms: Option<u64>,
    pub pending_persist_at_ms: Option<u64>,
}

fn create_editor_state(
    content: &str,
    lang: LanguageId,
    readonly: bool,
    settings: &Settings,
    tab_id: TabId,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> (Entity<EditorState>, Subscription) {
    let lang_name = language_to_kit_name(lang);
    let content_owned = content.to_string();
    let line_number = settings.line_numbers;
    let soft_wrap = settings.soft_wrap;
    let show_ws = settings.show_whitespace;

    let editor = cx.new(|cx| {
        EditorState::new(window, cx)
            .language(lang_name)
            .searchable(false)
            .line_number(line_number)
            .soft_wrap(soft_wrap)
            .show_whitespaces(show_ws)
            .tab_size(TabSize {
                tab_size: settings.tab_size,
                hard_tabs: false,
            })
            .default_value(content_owned)
    });

    if readonly {
        editor.update(cx, |s, cx| s.set_readonly(true, cx));
    }

    let sub = cx.subscribe(&editor, move |this, _, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            this.on_editor_changed(tab_id, cx);
        }
    });

    (editor, sub)
}

impl Workspace {
    pub fn new(
        startup_file: Option<PathBuf>,
        hwnd: Option<isize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let store = AppStore::default_location().unwrap_or_else(|_| {
            AppStore::at(std::env::temp_dir().join("z-pad-gpui-fallback"))
                .expect("fallback store failed")
        });
        let settings_store = SettingsStore::load(store.clone());
        let mut settings = settings_store.get();
        settings.ui_font_family = crate::normalize_ui_font(&settings.ui_font_family);

        let _ = store.clean_expired_bin(now_ms());
        let bin_entries = store.load_bin_entries();

        let palette_input = cx.new(|cx| InputState::new(window, cx).placeholder("Search…"));
        let rename_title_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Auto title from first line"));
        let rename_tags_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("work, todo"));
        let find_input = cx.new(|cx| InputState::new(window, cx).placeholder("Search..."));
        let replace_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Replace with..."));

        let pal_sub = cx.subscribe_in(
            &palette_input,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.palette_selected = 0;
                    this.palette_scroll.scroll_to_item(0);
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    this.confirm_palette_selection(window, cx);
                }
                _ => {}
            },
        );
        let rt_sub = cx.subscribe_in(
            &rename_title_input,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.apply_rename_meta(window, cx);
                }
            },
        );
        let rtag_sub = cx.subscribe_in(
            &rename_tags_input,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.apply_rename_meta(window, cx);
                }
            },
        );
        let find_sub = cx.subscribe_in(
            &find_input,
            window,
            |this, _, event: &InputEvent, _window, cx| match event {
                InputEvent::Change => {
                    this.sync_active_find_query(cx);
                    cx.notify();
                }
                InputEvent::PressEnter { shift, .. } => {
                    if *shift {
                        this.find_prev(cx);
                    } else {
                        this.find_next(cx);
                    }
                }
                _ => {}
            },
        );
        let replace_sub = cx.subscribe_in(
            &replace_input,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.replace_current_match(window, cx);
                }
            },
        );

        let mut status_flash = None;
        let loaded_index = match store.load_tabs_index() {
            LoadedTabsIndex::Clean(idx) => idx,
            LoadedTabsIndex::Corrupt { index, backup_path } => {
                status_flash = Some(format!(
                    "Recovered corrupt tabs.json → {}",
                    backup_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("backup")
                ));
                index
            }
        };

        let mut ws = Self {
            store,
            settings_store,
            settings,
            hwnd,
            tabs: Vec::new(),
            active_tab_id: None,
            bin_entries,
            palette: None,
            palette_input,
            palette_selected: 0,
            palette_scroll: ScrollHandle::new(),
            rename_title_input,
            rename_tags_input,
            rename_focus_tags: false,
            find_open: false,
            find_replace_open: false,
            find_case_sensitive: false,
            find_whole_word: false,
            find_regex: false,
            find_focus_replace: false,
            find_input,
            replace_input,
            _input_subs: vec![pal_sub, rt_sub, rtag_sub, find_sub, replace_sub],
            focus_handle: cx.focus_handle(),
            status_flash,
            status_flash_until_ms: None,
            pending_persist_at_ms: None,
        };

        for meta in loaded_index.tabs {
            if let Some(path) = &meta.file_path {
                match read_file_encoded(path) {
                    Ok(opened) => {
                        let lang = meta
                            .language
                            .unwrap_or_else(|| LanguageId::from_path(path));
                        let mut m = meta;
                        m.file_encoding = Some(opened.encoding);
                        m.file_eol = Some(opened.eol);
                        m.decoded_lossy = opened.lossy;
                        let stale = m.synced_mtime.is_some() && opened.mtime != m.synced_mtime;
                        let conflict = stale && m.is_dirty;
                        if !conflict {
                            m.synced_mtime = opened.mtime;
                            m.is_dirty = false;
                        }
                        let (editor, sub) = create_editor_state(
                            &opened.text,
                            lang,
                            opened.lossy,
                            &ws.settings,
                            m.id,
                            window,
                            cx,
                        );
                        ws.tabs.push(OpenTab {
                            meta: m,
                            editor,
                            pristine_content: Some(opened.text),
                            saved_encoding: Some(opened.encoding),
                            saved_eol: Some(opened.eol),
                            conflict,
                            stale,
                            content_dirty_disk: false,
                            _sub: sub,
                        });
                    }
                    Err(_) => {
                        let cached = ws.store.load_tab_content(meta.id);
                        let lang = meta.effective_language();
                        let (editor, sub) = create_editor_state(
                            &cached,
                            lang,
                            meta.decoded_lossy,
                            &ws.settings,
                            meta.id,
                            window,
                            cx,
                        );
                        ws.tabs.push(OpenTab {
                            meta,
                            editor,
                            pristine_content: None,
                            saved_encoding: None,
                            saved_eol: None,
                            conflict: false,
                            stale: true,
                            content_dirty_disk: false,
                            _sub: sub,
                        });
                    }
                }
            } else {
                let content = ws.store.load_tab_content(meta.id);
                let lang = meta.effective_language();
                let (editor, sub) = create_editor_state(
                    &content,
                    lang,
                    false,
                    &ws.settings,
                    meta.id,
                    window,
                    cx,
                );
                ws.tabs.push(OpenTab {
                    meta,
                    editor,
                    pristine_content: None,
                    saved_encoding: None,
                    saved_eol: None,
                    conflict: false,
                    stale: false,
                    content_dirty_disk: false,
                    _sub: sub,
                });
            }
        }

        ws.active_tab_id = loaded_index
            .active_tab_id
            .filter(|id| ws.tabs.iter().any(|t| t.meta.id == *id && t.meta.open))
            .or_else(|| ws.tabs.iter().find(|t| t.meta.open).map(|t| t.meta.id));

        if ws.tabs.is_empty() {
            let mut meta = TabMeta::new_internal(now_ms());
            meta.title = Some("Welcome".to_string());
            let id = meta.id;
            let (editor, sub) = create_editor_state(
                WELCOME_NOTE,
                LanguageId::Markdown,
                false,
                &ws.settings,
                id,
                window,
                cx,
            );
            ws.tabs.push(OpenTab {
                meta,
                editor,
                pristine_content: None,
                saved_encoding: None,
                saved_eol: None,
                conflict: false,
                stale: false,
                content_dirty_disk: true,
                _sub: sub,
            });
            ws.active_tab_id = Some(id);
            ws.flush_debounced_now(cx);
        }

        if let Some(path) = startup_file {
            ws.open_file_path(path, window, cx);
        } else {
            ws.focus_active_editor(window, cx);
        }

        ws
    }

    pub fn active_tab(&self) -> Option<&OpenTab> {
        let id = self.active_tab_id?;
        self.tabs.iter().find(|t| t.meta.id == id)
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut OpenTab> {
        let id = self.active_tab_id?;
        self.tabs.iter_mut().find(|t| t.meta.id == id)
    }

    pub fn open_tabs(&self) -> Vec<&OpenTab> {
        let mut pinned = Vec::new();
        let mut regular = Vec::new();
        for t in &self.tabs {
            if !t.meta.open {
                continue;
            }
            if t.meta.pinned {
                pinned.push(t);
            } else {
                regular.push(t);
            }
        }
        pinned.extend(regular);
        pinned
    }

    pub fn focus_active_editor(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.active_tab()
            && tab.meta.view_mode == ViewMode::Raw
        {
            tab.editor.update(cx, |s, cx| s.focus(window, cx));
        } else {
            window.focus(&self.focus_handle, cx);
        }
    }

    pub fn flash(&mut self, msg: impl Into<String>) {
        self.status_flash = Some(msg.into());
        self.status_flash_until_ms = Some(now_ms() + 3200);
    }

    pub fn expire_flash(&mut self) -> bool {
        if let Some(until) = self.status_flash_until_ms
            && now_ms() >= until
        {
            self.status_flash = None;
            self.status_flash_until_ms = None;
            return true;
        }
        false
    }

    fn on_editor_changed(&mut self, tab_id: TabId, cx: &mut Context<Self>) {
        let now = now_ms();
        let dirty_changed = if let Some(pos) = self.tabs.iter().position(|t| t.meta.id == tab_id) {
            let was_dirty = self.tabs[pos].meta.is_dirty;
            self.tabs[pos].meta.updated_at = now;
            self.tabs[pos].content_dirty_disk = true;
            let val = self.tabs[pos].editor.read(cx).value().to_string();
            let is_dirty = if self.tabs[pos].meta.is_file_backed() {
                let text_changed = self.tabs[pos]
                    .pristine_content
                    .as_deref()
                    .is_some_and(|p| val != p);
                let enc_changed =
                    self.tabs[pos].meta.file_encoding != self.tabs[pos].saved_encoding;
                let eol_changed = self.tabs[pos].meta.file_eol != self.tabs[pos].saved_eol;
                text_changed || enc_changed || eol_changed
            } else {
                false
            };
            self.tabs[pos].meta.is_dirty = is_dirty;
            was_dirty != is_dirty
        } else {
            false
        };
        // Debounce disk writes to 350ms (zero synchronous fsync on every keystroke!)
        self.pending_persist_at_ms = Some(now + 350);
        if dirty_changed {
            cx.notify();
        }
    }

    pub fn maybe_flush_debounced(&mut self, cx: &gpui_kit::App) -> bool {
        if let Some(at) = self.pending_persist_at_ms
            && now_ms() >= at
        {
            self.flush_debounced_now(cx);
            return true;
        }
        false
    }

    pub fn flush_debounced_now(&mut self, cx: &gpui_kit::App) {
        self.pending_persist_at_ms = None;
        for tab in &mut self.tabs {
            if tab.content_dirty_disk {
                let text = tab.editor.read(cx).value();
                let _ = self.store.save_tab_content(tab.meta.id, text.as_ref());
                tab.content_dirty_disk = false;
            }
        }
        self.persist_index();
    }

    pub fn persist_index(&self) {
        let index = TabsIndex {
            tabs: self.tabs.iter().map(|t| t.meta.clone()).collect(),
            active_tab_id: self.active_tab_id,
        };
        let _ = self.store.save_tabs_index(&index);
    }

    pub fn save_window_bounds(&mut self, window: &Window) {
        // Never persist minimized or maximized window bounds (fixes (-32000, -32000) bug!)
        if window.is_maximized() {
            return;
        }
        let b = window.bounds();
        let x = f32::from(b.origin.x);
        let y = f32::from(b.origin.y);
        let w = f32::from(b.size.width);
        let h = f32::from(b.size.height);
        if !zpad_platform::windows_shell::is_rect_on_screen(x, y, w, h) {
            return;
        }
        let wb = zpad_core::WindowBounds { x, y, w, h };
        let _ = self.settings_store.update(|s| s.window_bounds = Some(wb));
        self.settings = self.settings_store.get();
    }

    pub fn new_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let meta = TabMeta::new_internal(now_ms());
        let id = meta.id;
        let (editor, sub) =
            create_editor_state("", LanguageId::Markdown, false, &self.settings, id, window, cx);
        self.tabs.push(OpenTab {
            meta,
            editor,
            pristine_content: None,
            saved_encoding: None,
            saved_eol: None,
            conflict: false,
            stale: false,
            content_dirty_disk: true,
            _sub: sub,
        });
        self.active_tab_id = Some(id);
        self.palette = None;
        self.flush_debounced_now(cx);
        self.focus_active_editor(window, cx);
        cx.notify();
    }

    pub fn open_file_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette = None;
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = receiver.await;
            let _ = this.update_in(cx, |ws, window, cx| match result {
                Ok(Ok(Some(paths))) => {
                    for path in paths {
                        ws.open_file_path(path, window, cx);
                    }
                }
                Ok(Ok(None)) => {}
                Ok(Err(e)) => {
                    ws.flash(format!("Open failed: {e}"));
                    cx.notify();
                }
                Err(_) => {}
            });
        })
        .detach();
    }

    pub fn open_file_path(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let path = normalize_file_path(path);
        if !path.is_file() {
            self.flash(format!(
                "Open failed: not a file ({})",
                compact_display_path(&path)
            ));
            cx.notify();
            return;
        }
        if let Some(idx) = self.tabs.iter().position(|t| {
            t.meta
                .file_path
                .as_deref()
                .is_some_and(|existing| paths_match(existing, &path))
        }) {
            self.tabs[idx].meta.open = true;
            self.tabs[idx].meta.closed_at = None;
            let id = self.tabs[idx].meta.id;
            self.active_tab_id = Some(id);
            self.palette = None;
            self.reconcile_active_tab(window, cx);
            self.persist_index();
            self.focus_active_editor(window, cx);
            cx.notify();
            return;
        }

        match read_file_encoded(&path) {
            Ok(opened) => {
                let mut meta = TabMeta::new_file_backed(
                    opened.path.clone(),
                    opened.encoding,
                    opened.eol,
                    opened.lossy,
                    opened.mtime,
                    now_ms(),
                );
                let lang = meta.effective_language();
                meta.language = Some(lang);
                let id = meta.id;
                let lossy = opened.lossy;
                let (editor, sub) = create_editor_state(
                    &opened.text,
                    lang,
                    lossy,
                    &self.settings,
                    id,
                    window,
                    cx,
                );
                self.tabs.push(OpenTab {
                    meta,
                    editor,
                    pristine_content: Some(opened.text),
                    saved_encoding: Some(opened.encoding),
                    saved_eol: Some(opened.eol),
                    conflict: false,
                    stale: false,
                    content_dirty_disk: true,
                    _sub: sub,
                });
                self.active_tab_id = Some(id);
                self.palette = None;
                let _ = self.settings_store.update(|s| s.push_recent_file(path));
                self.settings = self.settings_store.get();
                if lossy {
                    self.flash("Opened read-only (lossy decode) — use Save As (F12) to re-encode");
                }
                self.flush_debounced_now(cx);
                self.focus_active_editor(window, cx);
            }
            Err(e) => self.flash(format!("Open failed: {e}")),
        }
        cx.notify();
    }

    pub fn save_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else { return };
        if !tab.meta.is_file_backed() {
            self.save_active_as(window, cx);
            return;
        }
        if !tab.meta.can_save_in_place() {
            self.flash("Read-only / lossy file — use Save As (F12)");
            cx.notify();
            return;
        }
        let (Some(path), Some(encoding), Some(eol)) = (
            tab.meta.file_path.clone(),
            tab.meta.file_encoding,
            tab.meta.file_eol,
        ) else {
            self.flash("Save failed: incomplete file metadata — use Save As (F12)");
            cx.notify();
            return;
        };
        let text = tab.editor.read(cx).value().to_string();

        match write_file_encoded(&path, &text, encoding, eol) {
            Ok(res) => {
                if let Some(t) = self.active_tab_mut() {
                    t.meta.synced_mtime = res.mtime;
                    t.meta.is_dirty = false;
                    t.saved_encoding = Some(encoding);
                    t.saved_eol = Some(eol);
                    t.conflict = false;
                    t.stale = false;
                    t.pristine_content = Some(text);
                }
                self.persist_index();
                if res.lossy {
                    self.flash("Saved with lossy character substitution (Windows-1252)");
                } else {
                    self.flash(format!(
                        "Saved {}",
                        path.file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("file")
                    ));
                }
            }
            Err(e) => self.flash(format!("Save failed: {e}")),
        }
        cx.notify();
    }

    pub fn save_active_as(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let tab_id = tab.meta.id;
        let initial_dir = tab
            .meta
            .file_path
            .as_deref()
            .and_then(|p| p.parent())
            .filter(|p| p.is_dir())
            .map(PathBuf::from)
            .unwrap_or_default();
        let suggested_name = if tab.meta.is_file_backed() {
            tab.meta
                .file_path
                .as_deref()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .map(sanitize_suggested_filename)
                .unwrap_or_else(|| "note.md".to_string())
        } else {
            let raw = sanitize_suggested_filename(&tab.display_title(cx));
            if Path::new(&raw).extension().is_some() {
                raw
            } else {
                format!("{raw}.md")
            }
        };

        self.palette = None;
        let receiver = cx.prompt_for_new_path(&initial_dir, Some(&suggested_name));
        cx.spawn_in(window, async move |this, cx| {
            let result = receiver.await;
            let _ = this.update_in(cx, |ws, window, cx| match result {
                Ok(Ok(Some(path))) => ws.save_tab_as_path(tab_id, path, window, cx),
                Ok(Ok(None)) => {}
                Ok(Err(e)) => {
                    ws.flash(format!("Save As failed: {e}"));
                    cx.notify();
                }
                Err(_) => {}
            });
        })
        .detach();
    }

    fn save_tab_as_path(
        &mut self,
        tab_id: TabId,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = normalize_file_path(path);
        let Some(pos) = self.tabs.iter().position(|t| t.meta.id == tab_id) else {
            self.flash("Save As cancelled: tab was closed");
            cx.notify();
            return;
        };
        let encoding = self.tabs[pos].meta.file_encoding.unwrap_or(FileEncoding::Utf8);
        let eol = self.tabs[pos].meta.file_eol.unwrap_or(FileEol::Lf);
        let text = self.tabs[pos].editor.read(cx).value().to_string();
        match write_file_encoded(&path, &text, encoding, eol) {
            Ok(res) => {
                let lang = LanguageId::from_path(&path);
                let lang_name = language_to_kit_name(lang);
                let t = &mut self.tabs[pos];
                t.meta.file_path = Some(path.clone());
                t.meta.file_encoding = Some(encoding);
                t.meta.file_eol = Some(eol);
                t.saved_encoding = Some(encoding);
                t.saved_eol = Some(eol);
                t.meta.language = Some(lang);
                t.meta.decoded_lossy = false;
                t.meta.synced_mtime = res.mtime;
                t.meta.is_dirty = false;
                t.conflict = false;
                t.stale = false;
                t.pristine_content = Some(text);
                t.editor.update(cx, |s, cx| {
                    s.set_readonly(false, cx);
                    s.set_highlighter(lang_name, cx);
                });
                let _ = self.settings_store.update(|s| s.push_recent_file(path.clone()));
                self.settings = self.settings_store.get();
                self.persist_index();
                if res.lossy {
                    self.flash("Saved with lossy character substitution");
                } else {
                    self.flash(format!(
                        "Saved as {}",
                        path.file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("file")
                    ));
                }
                if self.active_tab_id == Some(tab_id) {
                    self.focus_active_editor(window, cx);
                }
            }
            Err(e) => self.flash(format!("Save As failed: {e}")),
        }
        cx.notify();
    }

    pub fn reconcile_active_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else { return };
        let Some(path) = tab.meta.file_path.clone() else {
            return;
        };
        let observed = file_mtime_ms(&path);
        let freshness =
            zpad_core::compute_freshness(tab.meta.is_dirty, tab.meta.synced_mtime, observed);
        match freshness {
            Freshness::InSync | Freshness::LocalOnly => {
                if let Some(t) = self.active_tab_mut() {
                    t.stale = false;
                    t.conflict = false;
                }
            }
            Freshness::Conflict => {
                if let Some(t) = self.active_tab_mut() {
                    t.stale = true;
                    t.conflict = true;
                }
                self.flash("File changed on disk — resolve conflict above");
            }
            Freshness::Stale => {
                // Reload silently only when clean
                if let Ok(opened) = read_file_encoded(&path) {
                    if let Some(t) = self.active_tab_mut() {
                        let text_for_ed = opened.text.clone();
                        t.meta.file_encoding = Some(opened.encoding);
                        t.meta.file_eol = Some(opened.eol);
                        t.saved_encoding = Some(opened.encoding);
                        t.saved_eol = Some(opened.eol);
                        t.meta.decoded_lossy = opened.lossy;
                        t.meta.synced_mtime = opened.mtime;
                        t.meta.is_dirty = false;
                        t.pristine_content = Some(opened.text);
                        t.stale = false;
                        t.conflict = false;
                        t.editor.update(cx, |s, cx| {
                            s.set_readonly(opened.lossy, cx);
                            s.set_value(text_for_ed, window, cx);
                        });
                    }
                    self.persist_index();
                }
            }
            Freshness::Unknown => {}
        }
    }

    pub fn reload_active_from_disk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.active_tab().and_then(|t| t.meta.file_path.clone()) else {
            return;
        };
        match read_file_encoded(&path) {
            Ok(opened) => {
                if let Some(t) = self.active_tab_mut() {
                    let text_for_ed = opened.text.clone();
                    t.meta.file_encoding = Some(opened.encoding);
                    t.meta.file_eol = Some(opened.eol);
                    t.saved_encoding = Some(opened.encoding);
                    t.saved_eol = Some(opened.eol);
                    t.meta.decoded_lossy = opened.lossy;
                    t.meta.synced_mtime = opened.mtime;
                    t.meta.is_dirty = false;
                    t.pristine_content = Some(opened.text);
                    t.stale = false;
                    t.conflict = false;
                    t.editor.update(cx, |s, cx| {
                        s.set_readonly(opened.lossy, cx);
                        s.set_value(text_for_ed, window, cx);
                    });
                }
                self.persist_index();
                self.flash("Reloaded from disk");
            }
            Err(e) => self.flash(format!("Reload failed: {e}")),
        }
        cx.notify();
    }

    /// ADR-0005: Flush dirty file-backed tabs, skipping conflicted tabs safely.
    pub fn flush_all_before_quit(&mut self, cx: &gpui_kit::App) {
        self.flush_debounced_now(cx);
        let mut failed: Vec<String> = Vec::new();
        for tab in &mut self.tabs {
            if !tab.meta.is_file_backed() || !tab.meta.is_dirty || !tab.meta.can_save_in_place() {
                continue;
            }
            let (Some(path), Some(enc), Some(eol)) = (
                tab.meta.file_path.clone(),
                tab.meta.file_encoding,
                tab.meta.file_eol,
            ) else {
                failed.push(tab.display_title(cx));
                continue;
            };
            let observed = file_mtime_ms(&path);
            if zpad_core::compute_freshness(tab.meta.is_dirty, tab.meta.synced_mtime, observed)
                == Freshness::Conflict
            {
                tab.conflict = true;
                tab.stale = true;
                continue;
            }
            let text = tab.editor.read(cx).value().to_string();
            match write_file_encoded(&path, &text, enc, eol) {
                Ok(res) => {
                    tab.meta.synced_mtime = res.mtime;
                    tab.meta.is_dirty = false;
                    tab.saved_encoding = Some(enc);
                    tab.saved_eol = Some(eol);
                    tab.pristine_content = Some(text);
                    tab.stale = false;
                    tab.conflict = false;
                }
                Err(_) => failed.push(tab.display_title(cx)),
            }
        }
        self.persist_index();
        if !failed.is_empty() {
            self.flash(format!("Flush failed: {}", failed.join(", ")));
        }
    }

    pub fn select_tab(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(t) = self.tabs.iter_mut().find(|t| t.meta.id == id) {
            t.meta.open = true;
            t.meta.closed_at = None;
            self.active_tab_id = Some(id);
            self.palette = None;
            self.reconcile_active_tab(window, cx);
            if self.find_open {
                self.sync_active_find_query(cx);
            }
            self.persist_index();
            self.focus_active_editor(window, cx);
            cx.notify();
        }
    }

    /// Safely closes a tab: refuses to silently drop a conflicted or failed-flush file-backed tab!
    pub fn close_tab(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pos) = self.tabs.iter().position(|t| t.meta.id == id) else {
            return;
        };
        if self.tabs[pos].meta.is_file_backed() {
            if self.tabs[pos].conflict {
                self.active_tab_id = Some(id);
                self.flash("Resolve conflict before closing (Keep mine / Reload / Save As)");
                cx.notify();
                return;
            }
            if self.tabs[pos].meta.is_dirty && self.tabs[pos].meta.can_save_in_place() {
                let (Some(path), Some(enc), Some(eol)) = (
                    self.tabs[pos].meta.file_path.clone(),
                    self.tabs[pos].meta.file_encoding,
                    self.tabs[pos].meta.file_eol,
                ) else {
                    self.active_tab_id = Some(id);
                    self.flash("Save failed — incomplete file metadata, tab kept open");
                    cx.notify();
                    return;
                };
                let observed = file_mtime_ms(&path);
                if zpad_core::compute_freshness(
                    self.tabs[pos].meta.is_dirty,
                    self.tabs[pos].meta.synced_mtime,
                    observed,
                ) == Freshness::Conflict
                {
                    self.tabs[pos].conflict = true;
                    self.tabs[pos].stale = true;
                    self.active_tab_id = Some(id);
                    self.flash("File changed on disk — resolve conflict before closing");
                    cx.notify();
                    return;
                }
                let text = self.tabs[pos].editor.read(cx).value().to_string();
                if let Err(e) = write_file_encoded(&path, &text, enc, eol) {
                    self.active_tab_id = Some(id);
                    self.flash(format!("Save failed — tab kept open: {e}"));
                    cx.notify();
                    return;
                }
            }
            let _ = self.store.delete_tab_content(id);
            self.tabs.remove(pos);
        } else {
            self.flush_debounced_now(cx);
            self.tabs[pos].meta.open = false;
            self.tabs[pos].meta.closed_at = Some(now_ms());
        }

        if self.active_tab_id == Some(id) {
            self.active_tab_id = self.open_tabs().first().map(|t| t.meta.id);
        }
        if self.open_tabs().is_empty() {
            self.new_note(window, cx);
        } else {
            self.persist_index();
            self.focus_active_editor(window, cx);
            cx.notify();
        }
    }

    pub fn close_other_tabs_except(
        &mut self,
        keep_id: TabId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ids: Vec<TabId> = self
            .open_tabs()
            .into_iter()
            .map(|t| t.meta.id)
            .filter(|id| *id != keep_id)
            .collect();
        for id in ids {
            self.close_tab(id, window, cx);
        }
    }

    pub fn close_right_tabs(
        &mut self,
        anchor_id: TabId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let open: Vec<TabId> = self.open_tabs().into_iter().map(|t| t.meta.id).collect();
        let Some(idx) = open.iter().position(|id| *id == anchor_id) else {
            return;
        };
        for id in open.into_iter().skip(idx + 1) {
            self.close_tab(id, window, cx);
        }
    }

    pub fn reorder_open_tab(&mut self, from_open_idx: usize, to_open_idx: usize) {
        let open_ids: Vec<TabId> = self.open_tabs().into_iter().map(|t| t.meta.id).collect();
        let (Some(&drag_id), Some(&target_id)) =
            (open_ids.get(from_open_idx), open_ids.get(to_open_idx))
        else {
            return;
        };
        if drag_id == target_id {
            return;
        }
        let Some(from) = self.tabs.iter().position(|t| t.meta.id == drag_id) else {
            return;
        };
        let Some(to) = self.tabs.iter().position(|t| t.meta.id == target_id) else {
            return;
        };
        // Keep pinned and unpinned groups separated
        if self.tabs[from].meta.pinned != self.tabs[to].meta.pinned {
            return;
        }
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        self.persist_index();
    }

    pub fn toggle_pin(&mut self, id: TabId) {
        if let Some(t) = self.tabs.iter_mut().find(|t| t.meta.id == id) {
            t.meta.pinned = !t.meta.pinned;
            let pinned = t.meta.pinned;
            self.flash(if pinned { "Pinned tab" } else { "Unpinned tab" });
        }
        self.persist_index();
    }

    pub fn reveal_tab_in_explorer(&mut self, id: TabId) {
        let Some(path) = self
            .tabs
            .iter()
            .find(|t| t.meta.id == id)
            .and_then(|t| t.meta.file_path.clone())
        else {
            self.flash("Internal note has no file on disk");
            return;
        };
        #[cfg(target_os = "windows")]
        {
            let _ = std::process::Command::new("explorer")
                .arg(format!("/select,{}", path.display()))
                .spawn();
        }
    }

    pub fn copy_tab_path(&mut self, id: TabId, cx: &mut Context<Self>) {
        if let Some(path) = self
            .tabs
            .iter()
            .find(|t| t.meta.id == id)
            .and_then(|t| t.meta.file_path.as_ref())
        {
            cx.write_to_clipboard(ClipboardItem::new_string(path.display().to_string()));
            self.flash("Copied file path");
        }
    }

    pub fn delete_to_bin(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pos) = self.tabs.iter().position(|t| t.meta.id == id) else {
            return;
        };
        if self.tabs[pos].meta.is_file_backed() {
            self.close_tab(id, window, cx);
            return;
        }
        let rec = self.tabs[pos].to_tab_record(cx);
        let _ = self.store.save_to_bin(&rec);
        let _ = self.store.delete_tab_content(id);
        self.tabs.remove(pos);
        self.bin_entries = self.store.load_bin_entries();
        if self.active_tab_id == Some(id) {
            self.active_tab_id = self.open_tabs().first().map(|t| t.meta.id);
        }
        if self.open_tabs().is_empty() {
            self.new_note(window, cx);
        } else {
            self.persist_index();
            self.focus_active_editor(window, cx);
        }
        self.flash("Moved note to Trash Bin (3-day recovery)");
        cx.notify();
    }

    pub fn restore_from_bin(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(idx) = self.bin_entries.iter().position(|e| e.id == id) else {
            return;
        };
        let entry = self.bin_entries.remove(idx);
        let _ = self.store.delete_bin_entry(id);
        let mut meta = TabMeta::new_internal(entry.original_created_at);
        meta.id = entry.id;
        meta.title = entry.title;
        meta.tags = entry.tags;
        meta.view_mode = entry.view_mode;
        let (editor, sub) = create_editor_state(
            &entry.content,
            LanguageId::Markdown,
            false,
            &self.settings,
            meta.id,
            window,
            cx,
        );
        self.tabs.push(OpenTab {
            meta,
            editor,
            pristine_content: None,
            saved_encoding: None,
            saved_eol: None,
            conflict: false,
            stale: false,
            content_dirty_disk: true,
            _sub: sub,
        });
        self.active_tab_id = Some(id);
        self.palette = None;
        self.flush_debounced_now(cx);
        self.focus_active_editor(window, cx);
        self.flash("Restored note from Trash Bin");
        cx.notify();
    }

    pub fn cycle_tab(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let open: Vec<TabId> = self.open_tabs().into_iter().map(|t| t.meta.id).collect();
        if open.len() <= 1 {
            return;
        }
        let cur = self
            .active_tab_id
            .and_then(|id| open.iter().position(|x| *x == id))
            .unwrap_or(0);
        let next = (cur as isize + delta).rem_euclid(open.len() as isize) as usize;
        self.select_tab(open[next], window, cx);
    }

    pub fn toggle_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.active_tab_mut() {
            if !tab.meta.can_preview() {
                self.flash("Preview is available for Markdown notes/files only");
                cx.notify();
                return;
            }
            tab.meta.view_mode = tab.meta.view_mode.toggle();
        }
        self.persist_index();
        self.focus_active_editor(window, cx);
        cx.notify();
    }

    pub fn cycle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = self.settings.theme.next();
        self.set_theme_mode(next, window, cx);
    }

    pub fn set_theme_mode(
        &mut self,
        mode: zpad_core::ThemeMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let _ = self.settings_store.update(|s| s.theme = mode);
        self.settings = self.settings_store.get();
        crate::apply_kit_theme(&self.settings, Some(window), cx);
        #[cfg(target_os = "windows")]
        if let Some(hwnd) = self.hwnd {
            zpad_platform::windows_shell::apply_window_theme(hwnd, Theme::global(cx).is_dark());
        }
        self.flash(format!(
            "Theme: {} ({})",
            self.settings.theme_preset.display_label(),
            mode.display_label()
        ));
        cx.notify();
    }

    pub fn set_theme_preset_and_mode(
        &mut self,
        preset: zpad_core::ThemePreset,
        mode: zpad_core::ThemeMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let _ = self.settings_store.update(|s| {
            s.theme_preset = preset;
            s.theme = mode;
        });
        self.settings = self.settings_store.get();
        crate::apply_kit_theme(&self.settings, Some(window), cx);
        #[cfg(target_os = "windows")]
        if let Some(hwnd) = self.hwnd {
            zpad_platform::windows_shell::apply_window_theme(hwnd, Theme::global(cx).is_dark());
        }
        self.flash(format!(
            "Theme: {} {}",
            preset.display_label(),
            mode.display_label()
        ));
        cx.notify();
    }

    pub fn open_find_bar(
        &mut self,
        with_replace: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut selected = String::new();
        if let Some(tab) = self.active_tab_mut() {
            tab.meta.view_mode = ViewMode::Raw;
            let s = tab.editor.read(cx).selected_text().to_string();
            if !s.is_empty() && !s.contains('\n') {
                selected = s;
            }
        }
        self.find_open = true;
        if with_replace {
            self.find_replace_open = true;
        }
        self.find_focus_replace = false;
        if !selected.is_empty() {
            self.find_input
                .update(cx, |inp, cx| inp.set_value(selected, window, cx));
        }
        self.find_input.update(cx, |inp, cx| inp.focus(window, cx));
        self.sync_active_find_query(cx);
        cx.notify();
    }

    pub fn close_find_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find_open = false;
        self.find_focus_replace = false;
        for tab in &self.tabs {
            tab.editor.update(cx, |s, cx| s.close_search(cx));
        }
        self.focus_active_editor(window, cx);
        cx.notify();
    }

    pub fn toggle_find_replace_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find_replace_open = !self.find_replace_open;
        if self.find_replace_open {
            self.find_focus_replace = true;
            self.replace_input
                .update(cx, |inp, cx| inp.focus(window, cx));
        } else {
            self.find_focus_replace = false;
            self.find_input.update(cx, |inp, cx| inp.focus(window, cx));
        }
        cx.notify();
    }

    pub fn toggle_find_field_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.find_replace_open {
            return;
        }
        self.find_focus_replace = !self.find_focus_replace;
        if self.find_focus_replace {
            self.replace_input
                .update(cx, |inp, cx| inp.focus(window, cx));
        } else {
            self.find_input.update(cx, |inp, cx| inp.focus(window, cx));
        }
    }

    pub fn sync_active_find_query(&mut self, cx: &mut Context<Self>) {
        let query = self.find_input.read(cx).value().to_string();
        let case_insensitive = !self.find_case_sensitive;
        let whole_word = self.find_whole_word;
        let regex = self.find_regex;
        if let Some(tab) = self.active_tab() {
            tab.editor.update(cx, |s, cx| {
                s.set_search_whole_word(whole_word, cx);
                s.set_search_regex(regex, cx);
                s.set_search_query(query, case_insensitive, cx);
            });
        }
    }

    pub fn find_next(&mut self, cx: &mut Context<Self>) {
        if let Some(tab) = self.active_tab() {
            tab.editor.update(cx, |s, cx| {
                let _ = s.next_search_match(cx);
            });
        }
        cx.notify();
    }

    pub fn find_prev(&mut self, cx: &mut Context<Self>) {
        if let Some(tab) = self.active_tab() {
            tab.editor.update(cx, |s, cx| {
                let _ = s.previous_search_match(cx);
            });
        }
        cx.notify();
    }

    pub fn replace_current_match(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let repl = self.replace_input.read(cx).value().to_string();
        if let Some(tab) = self.active_tab() {
            if tab.meta.decoded_lossy {
                self.flash("Read-only file — replace blocked");
                cx.notify();
                return;
            }
            tab.editor.update(cx, |s, cx| {
                let _ = s.replace_current_search_match(&repl, window, cx);
            });
        }
        cx.notify();
    }

    pub fn replace_all_matches(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let repl = self.replace_input.read(cx).value().to_string();
        if let Some(tab) = self.active_tab() {
            if tab.meta.decoded_lossy {
                self.flash("Read-only file — replace blocked");
                cx.notify();
                return;
            }
            let count = tab.editor.update(cx, |s, cx| {
                s.replace_all_search_matches(&repl, window, cx)
            });
            if count > 0 {
                self.flash(format!("Replaced {count} match{}", if count == 1 { "" } else { "es" }));
            }
        }
        cx.notify();
    }

    pub fn find_stats(&self, cx: &gpui_kit::App) -> (usize, usize, bool) {
        let Some(tab) = self.active_tab() else {
            return (0, 0, false);
        };
        let session = tab.editor.read(cx).search_session();
        let total = session.matcher.len();
        let invalid = session.matcher.is_invalid();
        let current = if total == 0 {
            0
        } else {
            session.matcher.current_match_index() + 1
        };
        (current, total, invalid)
    }

    pub fn apply_editor_setting(&mut self, which: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let _ = self.settings_store.update(|s| match which {
            "wrap" => s.soft_wrap = !s.soft_wrap,
            "numbers" => s.line_numbers = !s.line_numbers,
            "whitespace" => s.show_whitespace = !s.show_whitespace,
            "title_bar" => s.show_title_bar = !s.show_title_bar,
            _ => {}
        });
        self.settings = self.settings_store.get();
        if which != "title_bar" {
            let wrap = self.settings.soft_wrap;
            let nums = self.settings.line_numbers;
            let ws = self.settings.show_whitespace;
            for tab in &self.tabs {
                tab.editor.update(cx, |s, cx| match which {
                    "wrap" => s.set_soft_wrap(wrap, window, cx),
                    "numbers" => s.set_line_number(nums, window, cx),
                    "whitespace" => s.set_show_whitespaces(ws, window, cx),
                    _ => {}
                });
            }
        }
        cx.notify();
    }

    pub fn ui_scale(&self) -> f32 {
        // 19.0 is the internal layout unit behind render.rs chrome metrics; keeping it
        // preserves the exact 22px UI visual proportions as the new default baseline.
        (self.settings.ui_font_size / 19.0).clamp(0.5, 1.5)
    }

    pub fn adjust_ui_zoom(&mut self, delta: f32, reset: bool, cx: &mut Context<Self>) {
        let _ = self.settings_store.update(|s| {
            if reset {
                s.ui_font_size = Settings::default().ui_font_size;
            } else {
                s.ui_font_size += delta;
            }
            s.clamp_font_size();
        });
        self.settings = self.settings_store.get();
        Theme::global_mut(cx).font_size = px(self.settings.ui_font_size);
        self.flash(format!("UI size: {:.0}px", self.settings.ui_font_size));
        cx.notify();
    }

    pub fn adjust_zoom(&mut self, delta: f32, reset: bool, cx: &mut Context<Self>) {
        let _ = self.settings_store.update(|s| {
            if reset {
                s.font_size = Settings::default().font_size;
            } else {
                s.font_size += delta;
            }
            s.clamp_font_size();
        });
        self.settings = self.settings_store.get();
        Theme::global_mut(cx).mono_font_size = px(self.settings.font_size);
        self.flash(format!("Font size: {:.1}px", self.settings.font_size));
        cx.notify();
    }

    pub fn open_palette(&mut self, kind: PaletteKind, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette == Some(kind) {
            self.palette = None;
            self.focus_active_editor(window, cx);
            cx.notify();
            return;
        }
        if kind == PaletteKind::Bin {
            self.bin_entries = self.store.load_bin_entries();
        }
        if kind == PaletteKind::RenameMeta {
            let (title, tags) = self
                .active_tab()
                .map(|t| (t.meta.title.clone().unwrap_or_default(), t.meta.tags.join(", ")))
                .unwrap_or_default();
            self.rename_title_input
                .update(cx, |s, cx| s.set_value(title, window, cx));
            self.rename_tags_input
                .update(cx, |s, cx| s.set_value(tags, window, cx));
            self.palette = Some(kind);
            self.rename_focus_tags = false;
            self.rename_title_input
                .update(cx, |s, cx| s.focus(window, cx));
            cx.notify();
            return;
        }
        let placeholder = match kind {
            PaletteKind::Notes => "Search notes and open files…",
            PaletteKind::Commands => "Type a command or search…",
            PaletteKind::Recent => "Search recent files…",
            PaletteKind::Bin => "Search deleted notes…",
            PaletteKind::Languages => "Filter syntax languages…",
            PaletteKind::Encodings => "Filter file encodings…",
            PaletteKind::Eols => "Filter line endings…",
            PaletteKind::Themes => "Select color theme…",
            PaletteKind::RenameMeta => "Search…",
        };
        self.palette = Some(kind);
        self.palette_selected = 0;
        self.palette_scroll.scroll_to_item(0);
        self.palette_input
            .update(cx, |s, cx| {
                s.set_placeholder(placeholder, window, cx);
                s.set_value("", window, cx);
                s.focus(window, cx);
            });
        cx.notify();
    }

    pub fn toggle_rename_field_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.rename_focus_tags = !self.rename_focus_tags;
        if self.rename_focus_tags {
            self.rename_tags_input
                .update(cx, |s, cx| s.focus(window, cx));
        } else {
            self.rename_title_input
                .update(cx, |s, cx| s.focus(window, cx));
        }
    }

    pub fn toggle_preview_task(
        &mut self,
        tab_id: TabId,
        marker_range: std::ops::Range<usize>,
        checked: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.iter().find(|t| t.meta.id == tab_id) else {
            return;
        };
        if tab.meta.decoded_lossy {
            self.flash("Read-only file — checkbox change blocked");
            cx.notify();
            return;
        }
        let current = tab.editor.read(cx).value().to_string();
        if marker_range.start <= marker_range.end
            && marker_range.end <= current.len()
            && current.is_char_boundary(marker_range.start)
            && current.is_char_boundary(marker_range.end)
        {
            let replacement = if checked { "[x]" } else { "[ ]" };
            let mut next = String::with_capacity(current.len());
            next.push_str(&current[..marker_range.start]);
            next.push_str(replacement);
            next.push_str(&current[marker_range.end..]);
            tab.editor.update(cx, |s, cx| {
                s.set_value(next, window, cx);
            });
            self.on_editor_changed(tab_id, cx);
            cx.notify();
        }
    }

    pub fn apply_rename_meta(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = self.rename_title_input.read(cx).value().trim().to_string();
        let tags: Vec<String> = self
            .rename_tags_input
            .read(cx)
            .value()
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        if let Some(tab) = self.active_tab_mut() {
            tab.meta.title = (!title.is_empty()).then_some(title);
            tab.meta.tags = tags;
            tab.meta.updated_at = now_ms();
        }
        self.palette = None;
        self.persist_index();
        self.focus_active_editor(window, cx);
        cx.notify();
    }

    pub fn filtered_palette_items(&self, cx: &gpui_kit::App) -> Vec<PaletteItem> {
        let Some(kind) = self.palette else {
            return Vec::new();
        };
        let active_id = self.active_tab_id;
        let active_lang = self.active_tab().map(|t| t.meta.effective_language());
        let active_enc = self.active_tab().and_then(|t| t.meta.file_encoding);
        let active_eol = self.active_tab().and_then(|t| t.meta.file_eol);
        let q = self.palette_input.read(cx).value();
        let q = q.as_ref();
        let mut items: Vec<PaletteItem> = match kind {
            PaletteKind::Notes => self
                .tabs
                .iter()
                .filter_map(|t| {
                    let title = t.display_title(cx);
                    let is_file = t.meta.is_file_backed();
                    let lang = t.meta.effective_language();
                    let sub = t
                        .meta
                        .file_path
                        .as_ref()
                        .map(|p| compact_parent_dir(p))
                        .unwrap_or_else(|| {
                            if t.meta.tags.is_empty() {
                                String::new()
                            } else {
                                t.meta
                                    .tags
                                    .iter()
                                    .map(|g| format!("#{g}"))
                                    .collect::<Vec<_>>()
                                    .join(" ")
                            }
                        });
                    let m = fuzzy_match(q, &format!("{title} {sub}"))?;
                    let is_cur = Some(t.meta.id) == active_id;
                    Some(PaletteItem {
                        id: t.meta.id.to_string(),
                        label: title,
                        subtitle: sub,
                        icon: if is_file {
                            PaletteIcon::File
                        } else {
                            PaletteIcon::Note
                        },
                        language: Some(lang),
                        shortcut: None,
                        badge: t
                            .meta
                            .pinned
                            .then(|| "pinned".into())
                            .or_else(|| (!t.meta.open).then(|| "draft".into()))
                            .or_else(|| is_cur.then(|| "open".into())),
                        active: is_cur,
                        score: m.score + if t.meta.pinned { 5 } else { 0 },
                    })
                })
                .collect(),
            PaletteKind::Commands => {
                let cmds: &[(&str, &str, &str, PaletteIcon, Option<&'static str>)] = &[
                    ("new", "workspace: new note", "create internal markdown note", PaletteIcon::Plus, Some("ctrl-n")),
                    ("open", "workspace: open file", "open file from disk", PaletteIcon::FolderOpen, Some("ctrl-o")),
                    ("save", "editor: save", "write current file to disk", PaletteIcon::Save, Some("ctrl-s")),
                    ("save_as", "editor: save as", "save to a new path", PaletteIcon::SaveAs, Some("f12")),
                    ("preview", "markdown: toggle preview", "switch between raw and preview", PaletteIcon::Preview, Some("ctrl-m")),
                    ("find", "editor: find", "search in current file", PaletteIcon::Search, Some("ctrl-f")),
                    ("replace", "editor: replace", "find and replace in current file", PaletteIcon::Search, Some("ctrl-h")),
                    ("pin", "pane: toggle pin tab", "pin or unpin active tab", PaletteIcon::Pin, None),
                    ("rename", "note: rename and tags", "edit note title and tags", PaletteIcon::Rename, Some("f2")),
                    ("close", "pane: close active item", "close the active tab", PaletteIcon::Close, Some("ctrl-w")),
                    ("close_others", "pane: close other items", "keep only active tab open", PaletteIcon::Close, None),
                    ("delete", "note: move to trash bin", "3-day recoverable bin", PaletteIcon::Trash, Some("ctrl-shift-backspace")),
                    ("themes", "theme selector: toggle", "vercel dark vercel light one dark one light", PaletteIcon::Theme, None),
                    ("theme", "theme: cycle mode", "system dark light", PaletteIcon::Theme, None),
                    ("wrap", "editor: toggle soft wrap", "wrap long lines inside viewport", PaletteIcon::Wrap, None),
                    ("numbers", "editor: toggle line numbers", "show or hide gutter", PaletteIcon::Lines, None),
                    ("whitespace", "editor: toggle invisibles", "show spaces and tab markers", PaletteIcon::Whitespace, None),
                    ("title_bar", "view: toggle title bar", "show or hide top title bar", PaletteIcon::Lines, None),
                    ("lang", "language selector: toggle", "set syntax highlighting grammar", PaletteIcon::Language, None),
                    ("enc", "file: select encoding", "select file save encoding", PaletteIcon::Encoding, None),
                    ("eol", "file: select line ending", "lf crlf cr", PaletteIcon::Eol, None),
                    ("bin", "trash bin: open", "restore deleted notes", PaletteIcon::Trash, Some("ctrl-shift-d")),
                    ("recent", "recent files: open", "jump to a recently opened file", PaletteIcon::Recent, Some("ctrl-r")),
                    ("reload", "file: reload from disk", "discard local edits and re-read", PaletteIcon::Reload, None),
                    ("zoom_in", "editor: increase font size", "zoom in editor", PaletteIcon::ZoomIn, Some("ctrl-=")),
                    ("zoom_out", "editor: decrease font size", "zoom out editor", PaletteIcon::ZoomOut, Some("ctrl--")),
                    ("zoom_reset", "editor: reset font size", "restore default font size", PaletteIcon::ZoomReset, Some("ctrl-0")),
                    ("ui_zoom_in", "view: increase ui size", "zoom in title bar tab bar status bar chrome", PaletteIcon::ZoomIn, Some("ctrl-shift-=")),
                    ("ui_zoom_out", "view: decrease ui size", "zoom out title bar tab bar status bar chrome", PaletteIcon::ZoomOut, Some("ctrl-shift--")),
                    ("ui_zoom_reset", "view: reset ui size", "restore default ui chrome size", PaletteIcon::ZoomReset, Some("ctrl-shift-0")),
                    ("quit", "app: quit", "flush dirty files and exit", PaletteIcon::Quit, Some("ctrl-q")),
                ];
                cmds.iter()
                    .filter_map(|(id, label, sub, icon, sc)| {
                        let m = fuzzy_match(q, &format!("{label} {sub}"))?;
                        Some(PaletteItem {
                            id: (*id).to_string(),
                            label: (*label).to_string(),
                            subtitle: String::new(),
                            icon: *icon,
                            language: None,
                            shortcut: *sc,
                            badge: None,
                            active: false,
                            score: m.score,
                        })
                    })
                    .collect()
            }
            PaletteKind::Recent => self
                .settings
                .recent_files
                .iter()
                .filter_map(|p| {
                    let label = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("file")
                        .to_string();
                    let full = p.display().to_string();
                    let sub = compact_parent_dir(p);
                    let m = fuzzy_match(q, &full)?;
                    Some(PaletteItem {
                        id: full,
                        label,
                        subtitle: sub,
                        icon: PaletteIcon::File,
                        language: Some(LanguageId::from_path(p)),
                        shortcut: None,
                        badge: None,
                        active: false,
                        score: m.score,
                    })
                })
                .collect(),
            PaletteKind::Bin => self
                .bin_entries
                .iter()
                .filter_map(|e| {
                    let title = e.display_title();
                    let m = fuzzy_match(q, &title)?;
                    Some(PaletteItem {
                        id: e.id.to_string(),
                        label: title,
                        subtitle: "enter to restore".to_string(),
                        icon: PaletteIcon::Trash,
                        language: None,
                        shortcut: None,
                        badge: Some("trash".into()),
                        active: false,
                        score: m.score,
                    })
                })
                .collect(),
            PaletteKind::Languages => LanguageId::ALL
                .iter()
                .filter_map(|lang| {
                    let label = lang.display_name().to_string();
                    let m = fuzzy_match(q, &label)?;
                    let is_cur = active_lang == Some(*lang);
                    Some(PaletteItem {
                        id: format!("{lang:?}"),
                        label,
                        subtitle: String::new(),
                        icon: if is_cur {
                            PaletteIcon::Check
                        } else {
                            PaletteIcon::Language
                        },
                        language: Some(*lang),
                        shortcut: None,
                        badge: None,
                        active: is_cur,
                        score: m.score + if is_cur { 2 } else { 0 },
                    })
                })
                .collect(),
            PaletteKind::Encodings => FileEncoding::ALL
                .iter()
                .filter_map(|enc| {
                    let label = enc.display_label().to_string();
                    let m = fuzzy_match(q, &label)?;
                    let is_cur = active_enc == Some(*enc);
                    Some(PaletteItem {
                        id: enc.as_str().to_string(),
                        label,
                        subtitle: String::new(),
                        icon: if is_cur {
                            PaletteIcon::Check
                        } else {
                            PaletteIcon::Encoding
                        },
                        language: None,
                        shortcut: None,
                        badge: None,
                        active: is_cur,
                        score: m.score + if is_cur { 2 } else { 0 },
                    })
                })
                .collect(),
            PaletteKind::Eols => FileEol::ALL
                .iter()
                .filter_map(|eol| {
                    let label = eol.display_label().to_string();
                    let m = fuzzy_match(q, &label)?;
                    let is_cur = active_eol == Some(*eol);
                    Some(PaletteItem {
                        id: eol.as_str().to_string(),
                        label,
                        subtitle: String::new(),
                        icon: if is_cur {
                            PaletteIcon::Check
                        } else {
                            PaletteIcon::Eol
                        },
                        language: None,
                        shortcut: None,
                        badge: None,
                        active: is_cur,
                        score: m.score + if is_cur { 2 } else { 0 },
                    })
                })
                .collect(),
            PaletteKind::Themes => {
                let cur_preset = self.settings.theme_preset;
                let cur_mode = self.settings.theme;
                let choices = [
                    ("vercel:dark", "Vercel Dark", "vercel dark black", zpad_core::ThemePreset::Vercel, zpad_core::ThemeMode::Dark),
                    ("vercel:light", "Vercel Light", "vercel light white", zpad_core::ThemePreset::Vercel, zpad_core::ThemeMode::Light),
                    ("vercel:system", "Vercel (System)", "vercel auto system", zpad_core::ThemePreset::Vercel, zpad_core::ThemeMode::System),
                    ("zed_one:dark", "One Dark", "zed one dark slate", zpad_core::ThemePreset::ZedOne, zpad_core::ThemeMode::Dark),
                    ("zed_one:light", "One Light", "zed one light", zpad_core::ThemePreset::ZedOne, zpad_core::ThemeMode::Light),
                    ("zed_one:system", "One (System)", "zed one auto system", zpad_core::ThemePreset::ZedOne, zpad_core::ThemeMode::System),
                ];
                choices
                    .iter()
                    .filter_map(|(id, label, kw, preset, mode)| {
                        let m = fuzzy_match(q, &format!("{label} {kw}"))?;
                        let is_cur = cur_preset == *preset && cur_mode == *mode;
                        Some(PaletteItem {
                            id: (*id).to_string(),
                            label: (*label).to_string(),
                            subtitle: String::new(),
                            icon: if is_cur {
                                PaletteIcon::Check
                            } else {
                                PaletteIcon::Theme
                            },
                            language: None,
                            shortcut: None,
                            badge: is_cur.then(|| "active".into()),
                            active: is_cur,
                            score: m.score + if is_cur { 10 } else { 0 },
                        })
                    })
                    .collect()
            }
            PaletteKind::RenameMeta => Vec::new(),
        };
        items.sort_by_key(|a| std::cmp::Reverse(a.score));
        items
    }

    fn confirm_palette_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let items = self.filtered_palette_items(cx);
        if let Some(item) = items.get(self.palette_selected) {
            let id = item.id.clone();
            self.execute_palette_item(&id, window, cx);
        }
    }

    pub fn execute_palette_item(
        &mut self,
        item_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(kind) = self.palette else { return };
        match kind {
            PaletteKind::Notes => {
                if let Ok(uuid) = uuid::Uuid::parse_str(item_id) {
                    self.select_tab(TabId(uuid), window, cx);
                }
            }
            PaletteKind::Recent => self.open_file_path(PathBuf::from(item_id), window, cx),
            PaletteKind::Bin => {
                if let Ok(uuid) = uuid::Uuid::parse_str(item_id) {
                    self.restore_from_bin(TabId(uuid), window, cx);
                }
            }
            PaletteKind::Languages => {
                if let Some(lang) = LanguageId::ALL
                    .iter()
                    .copied()
                    .find(|l| format!("{l:?}") == item_id)
                {
                    let kit_name = language_to_kit_name(lang);
                    if let Some(tab) = self.active_tab_mut() {
                        tab.meta.language = Some(lang);
                        tab.editor.update(cx, |s, cx| s.set_highlighter(kit_name, cx));
                        if !lang.supports_preview() {
                            tab.meta.view_mode = ViewMode::Raw;
                        }
                    }
                    self.palette = None;
                    self.persist_index();
                    self.focus_active_editor(window, cx);
                    cx.notify();
                }
            }
            PaletteKind::Encodings => {
                if let Some(enc) = FileEncoding::parse_strict(item_id) {
                    if let Some(tab) = self.active_tab_mut() {
                        if tab.meta.decoded_lossy {
                            self.flash("Lossy file is read-only — use Save As (F12)");
                        } else {
                            tab.meta.file_encoding = Some(enc);
                            tab.recompute_dirty(cx);
                            self.flash(format!("Encoding set to {}", enc.display_label()));
                        }
                    }
                    self.palette = None;
                    self.persist_index();
                    self.focus_active_editor(window, cx);
                    cx.notify();
                }
            }
            PaletteKind::Eols => {
                if let Some(eol) = FileEol::parse_strict(item_id) {
                    if let Some(tab) = self.active_tab_mut() {
                        if tab.meta.decoded_lossy {
                            self.flash("Lossy file is read-only — use Save As (F12)");
                        } else {
                            tab.meta.file_eol = Some(eol);
                            tab.recompute_dirty(cx);
                            self.flash(format!("Line ending set to {}", eol.display_label()));
                        }
                    }
                    self.palette = None;
                    self.persist_index();
                    self.focus_active_editor(window, cx);
                    cx.notify();
                }
            }
            PaletteKind::Commands => {
                self.palette = None;
                match item_id {
                    "new" => self.new_note(window, cx),
                    "open" => self.open_file_dialog(window, cx),
                    "save" => self.save_active(window, cx),
                    "save_as" => self.save_active_as(window, cx),
                    "preview" => self.toggle_preview(window, cx),
                    "find" => self.open_find_bar(false, window, cx),
                    "replace" => self.open_find_bar(true, window, cx),
                    "themes" => self.open_palette(PaletteKind::Themes, window, cx),
                    "pin" => {
                        if let Some(id) = self.active_tab_id {
                            self.toggle_pin(id);
                        }
                        self.focus_active_editor(window, cx);
                    }
                    "rename" => self.open_palette(PaletteKind::RenameMeta, window, cx),
                    "close" => {
                        if let Some(id) = self.active_tab_id {
                            self.close_tab(id, window, cx);
                        }
                    }
                    "close_others" => {
                        if let Some(id) = self.active_tab_id {
                            self.close_other_tabs_except(id, window, cx);
                        }
                    }
                    "delete" => {
                        if let Some(id) = self.active_tab_id {
                            self.delete_to_bin(id, window, cx);
                        }
                    }
                    "theme" => self.cycle_theme(window, cx),
                    "wrap" => self.apply_editor_setting("wrap", window, cx),
                    "numbers" => self.apply_editor_setting("numbers", window, cx),
                    "whitespace" => self.apply_editor_setting("whitespace", window, cx),
                    "title_bar" => self.apply_editor_setting("title_bar", window, cx),
                    "lang" => self.open_palette(PaletteKind::Languages, window, cx),
                    "enc" => self.open_palette(PaletteKind::Encodings, window, cx),
                    "eol" => self.open_palette(PaletteKind::Eols, window, cx),
                    "bin" => self.open_palette(PaletteKind::Bin, window, cx),
                    "recent" => self.open_palette(PaletteKind::Recent, window, cx),
                    "reload" => self.reload_active_from_disk(window, cx),
                    "zoom_in" => self.adjust_zoom(1.0, false, cx),
                    "zoom_out" => self.adjust_zoom(-1.0, false, cx),
                    "zoom_reset" => self.adjust_zoom(0.0, true, cx),
                    "ui_zoom_in" => self.adjust_ui_zoom(1.0, false, cx),
                    "ui_zoom_out" => self.adjust_ui_zoom(-1.0, false, cx),
                    "ui_zoom_reset" => self.adjust_ui_zoom(0.0, true, cx),
                    "quit" => {
                        self.save_window_bounds(window);
                        self.flush_all_before_quit(cx);
                        cx.quit();
                    }
                    _ => {}
                }
                cx.notify();
            }
            PaletteKind::Themes => {
                let target = match item_id {
                    "vercel:dark" => Some((zpad_core::ThemePreset::Vercel, zpad_core::ThemeMode::Dark)),
                    "vercel:light" => Some((zpad_core::ThemePreset::Vercel, zpad_core::ThemeMode::Light)),
                    "vercel:system" => Some((zpad_core::ThemePreset::Vercel, zpad_core::ThemeMode::System)),
                    "zed_one:dark" => Some((zpad_core::ThemePreset::ZedOne, zpad_core::ThemeMode::Dark)),
                    "zed_one:light" => Some((zpad_core::ThemePreset::ZedOne, zpad_core::ThemeMode::Light)),
                    "zed_one:system" => Some((zpad_core::ThemePreset::ZedOne, zpad_core::ThemeMode::System)),
                    _ => None,
                };
                if let Some((preset, mode)) = target {
                    self.palette = None;
                    self.set_theme_preset_and_mode(preset, mode, window, cx);
                    self.focus_active_editor(window, cx);
                }
            }
            PaletteKind::RenameMeta => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_suggested_filename_strips_invalid_chars() {
        assert_eq!(sanitize_suggested_filename("foo:bar/baz?*"), "foo-bar-baz--");
        assert_eq!(sanitize_suggested_filename("   ...  "), "note.md");
        assert_eq!(sanitize_suggested_filename("draft.txt"), "draft.txt");
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn strip_verbatim_and_match_paths_on_windows() {
        assert_eq!(
            strip_windows_verbatim_prefix(PathBuf::from(r"\\?\C:\Temp\note.md")),
            PathBuf::from(r"C:\Temp\note.md")
        );
        assert_eq!(
            strip_windows_verbatim_prefix(PathBuf::from(r"\\?\UNC\server\share\note.md")),
            PathBuf::from(r"\\?\UNC\server\share\note.md")
        );
        assert!(paths_match(
            Path::new(r"C:\Temp\Note.md"),
            Path::new(r"c:/temp/note.md")
        ));
    }
}
