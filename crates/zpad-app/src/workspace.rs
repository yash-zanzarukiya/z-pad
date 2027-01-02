use crate::spell_check::{ZpadSpellChecker, build_spell_decorations};
use crate::zed_theme::ZedTokens;
use gpui_kit::{
    Action, AppContext as _, ClipboardItem, Context, Entity, FocusHandle, PathPromptOptions,
    ScrollHandle, Subscription, Window,
    base::input::{AddCursorAbove, AddCursorBelow, Diagnostic, DiagnosticSeverity},
    component::{
        Theme,
        input::{
            CopyLineDown, CopyLineUp, DeleteLine, EditorState, InputEvent, InputState,
            MoveLineDown, MoveLineUp, Position, SelectAllOccurrences, SelectNextOccurrence,
            SpellChecker, TabSize, TextDecorationCollection, ToggleComments,
        },
    },
    px,
};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use zpad_core::{
    BinEntry, FileEncoding, FileEol, Freshness, LanguageId, Settings, Tab, TabId, TabMeta,
    TabsIndex, UpdateInfo, ViewMode, fuzzy_match,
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

fn normalize_file_path(path: PathBuf) -> PathBuf {
    if let Ok(canon) = std::fs::canonicalize(&path) {
        zpad_core::strip_windows_verbatim_prefix(canon)
    } else {
        zpad_core::strip_windows_verbatim_prefix(path)
    }
}

fn paths_match(a: &Path, b: &Path) -> bool {
    let na = normalize_file_path(a.to_path_buf());
    let nb = normalize_file_path(b.to_path_buf());
    zpad_core::normalized_paths_match(&na, &nb)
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
        LanguageId::Tsx => "tsx",
        LanguageId::Html => "html",
        LanguageId::Css => "css",
        LanguageId::Astro => "astro",
        LanguageId::Svelte => "svelte",
        LanguageId::Rust => "rust",
        LanguageId::Python => "python",
        LanguageId::Go => "go",
        LanguageId::C => "c",
        LanguageId::Cpp => "cpp",
        LanguageId::CSharp => "csharp",
        LanguageId::Java => "java",
        LanguageId::Kotlin => "kotlin",
        LanguageId::Swift => "swift",
        LanguageId::Zig => "zig",
        LanguageId::Lua => "lua",
        LanguageId::Php => "php",
        LanguageId::Ruby => "ruby",
        LanguageId::Shell => "bash",
        LanguageId::PowerShell => "powershell",
        LanguageId::Sql => "sql",
        LanguageId::GraphQL => "graphql",
        LanguageId::Proto => "proto",
        LanguageId::CMake => "cmake",
        LanguageId::Make => "make",
        LanguageId::Diff => "diff",
    }
}

pub struct OpenTab {
    pub meta: TabMeta,
    pub editor: Entity<EditorState>,
    pub spell_decorations: TextDecorationCollection,
    pub pristine_content: Option<String>,
    pub saved_encoding: Option<FileEncoding>,
    pub saved_eol: Option<FileEol>,
    pub conflict: bool,
    pub stale: bool,
    pub content_dirty_disk: bool,
    pub indent: (usize, bool),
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClosedTabRecord {
    File(PathBuf),
    Internal(TabId),
}

const MAX_CLOSED_TABS: usize = 20;
pub const DEFAULT_WINDOW_W: f32 = 1080.0;
pub const DEFAULT_WINDOW_H: f32 = 720.0;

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
    GoToLine,
    Outline,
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
    SpellCheck,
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

#[derive(Clone, Debug)]
pub enum CloseConfirmAction {
    CloseTabs(Vec<TabId>),
    Quit,
    InstallUpdate(PathBuf),
}

#[derive(Clone, Debug)]
pub struct UnsavedTabItem {
    pub tab_id: TabId,
    pub title: String,
    pub reason: String,
    pub can_save: bool,
}

#[derive(Clone, Debug)]
pub struct CloseConfirmState {
    pub action: CloseConfirmAction,
    pub items: Vec<UnsavedTabItem>,
}

#[derive(Debug, Clone)]
pub enum UpdateEvent {
    CheckResult {
        manual: bool,
        result: Result<Option<UpdateInfo>, String>,
    },
    DownloadResult {
        info: UpdateInfo,
        result: Result<PathBuf, String>,
    },
}

#[derive(Debug, Clone)]
pub enum UpdateState {
    Idle,
    Checking,
    Available(UpdateInfo),
    Downloading(UpdateInfo),
    ReadyToInstall { info: UpdateInfo, path: PathBuf },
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
    pub closed_tabs: Vec<ClosedTabRecord>,
    pub bin_entries: Vec<BinEntry>,

    pub palette: Option<PaletteKind>,
    pub close_confirm: Option<CloseConfirmState>,
    pub update_tx: std::sync::mpsc::Sender<UpdateEvent>,
    pub update_state: UpdateState,
    pub update_dismissed: bool,
    pub palette_input: Entity<InputState>,
    pub palette_selected: usize,
    pub palette_scroll: ScrollHandle,
    pub tab_bar_scroll: ScrollHandle,
    pub hovered_tab: Option<TabId>,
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
    pub spell_checker: ZpadSpellChecker,
    pub status_flash: Option<String>,
    pub status_flash_until_ms: Option<u64>,
    pub pending_persist_at_ms: Option<u64>,
    pub pending_spell_check: Option<(TabId, u64)>,
    pub pending_json_validate: Option<(TabId, u64)>,
}

#[allow(clippy::too_many_arguments)]
fn create_editor_state(
    content: &str,
    lang: LanguageId,
    readonly: bool,
    settings: &Settings,
    indent: Option<(usize, bool)>,
    spell_checker: &ZpadSpellChecker,
    tab_id: TabId,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> (Entity<EditorState>, TextDecorationCollection, Subscription) {
    let lang_name = language_to_kit_name(lang);
    let content_owned = content.to_string();
    let line_number = settings.line_numbers;
    let soft_wrap = settings.soft_wrap;
    let show_ws = settings.show_whitespace;
    let spell_on = settings.spell_check;
    let (tab_size, hard_tabs) = indent.unwrap_or((settings.tab_size, false));

    let editor = cx.new(|cx| {
        EditorState::new(window, cx)
            .language(lang_name)
            .searchable(false)
            .line_number(line_number)
            .soft_wrap(soft_wrap)
            .show_whitespaces(show_ws)
            .tab_size(TabSize {
                tab_size,
                hard_tabs,
            })
            .default_value(content_owned)
    });

    if readonly {
        editor.update(cx, |s, cx| s.set_readonly(true, cx));
    }

    let checker_opt: Option<Rc<dyn SpellChecker>> =
        spell_on.then(|| Rc::new(spell_checker.clone()) as Rc<dyn SpellChecker>);
    let initial_decos = if spell_on {
        let tokens = ZedTokens::for_preset(settings.theme_preset, Theme::global(cx).is_dark());
        let ranges = spell_checker.check_ranges(content);
        build_spell_decorations(ranges, 0, true, tokens)
    } else {
        Vec::new()
    };
    let spell_decorations = editor.update(cx, |s, cx| {
        s.set_spell_checker(checker_opt, cx);
        s.create_decorations_collection(initial_decos, cx)
    });

    let sub = cx.subscribe(&editor, move |this, _, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            this.on_editor_changed(tab_id, cx);
        }
    });

    (editor, spell_decorations, sub)
}

impl Workspace {
    pub fn new(
        startup_file: Option<PathBuf>,
        hwnd: Option<isize>,
        update_tx: std::sync::mpsc::Sender<UpdateEvent>,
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

        let mut startup_flash = None;
        let loaded_index = match store.load_tabs_index() {
            LoadedTabsIndex::Clean(idx) => idx,
            LoadedTabsIndex::Corrupt { index, backup_path } => {
                startup_flash = Some(format!(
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
            closed_tabs: Vec::new(),
            bin_entries,
            palette: None,
            close_confirm: None,
            update_tx,
            update_state: UpdateState::Idle,
            update_dismissed: false,
            palette_input,
            palette_selected: 0,
            palette_scroll: ScrollHandle::new(),
            tab_bar_scroll: ScrollHandle::new(),
            hovered_tab: None,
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
            spell_checker: ZpadSpellChecker::new(),
            status_flash: None,
            status_flash_until_ms: None,
            pending_persist_at_ms: None,
            pending_spell_check: None,
            pending_json_validate: None,
        };

        if let Some(msg) = startup_flash {
            ws.flash(msg);
        }

        for meta in loaded_index.tabs {
            if let Some(path) = &meta.file_path {
                match read_file_encoded(path) {
                    Ok(opened) => {
                        let detected = LanguageId::from_path(path);
                        let lang = match meta.language {
                            // Upgrade legacy persisted .tsx/.jsx tabs that were saved as TS/JS.
                            Some(LanguageId::TypeScript | LanguageId::JavaScript)
                                if detected == LanguageId::Tsx =>
                            {
                                LanguageId::Tsx
                            }
                            Some(l) => l,
                            None => detected,
                        };
                        let mut m = meta;
                        m.language = Some(lang);
                        m.file_encoding = Some(opened.encoding);
                        m.file_eol = Some(opened.eol);
                        m.decoded_lossy = opened.lossy;
                        let stale = m.synced_mtime.is_some() && opened.mtime != m.synced_mtime;
                        let conflict = stale && m.is_dirty;
                        if !conflict {
                            m.synced_mtime = opened.mtime;
                            m.is_dirty = false;
                        }
                        let indent = zpad_core::detect_indent(&opened.text, ws.settings.tab_size);
                        let (editor, spell_decorations, sub) = create_editor_state(
                            &opened.text,
                            lang,
                            opened.lossy,
                            &ws.settings,
                            Some(indent),
                            &ws.spell_checker,
                            m.id,
                            window,
                            cx,
                        );
                        ws.tabs.push(OpenTab {
                            meta: m,
                            editor,
                            spell_decorations,
                            pristine_content: Some(opened.text),
                            saved_encoding: Some(opened.encoding),
                            saved_eol: Some(opened.eol),
                            conflict,
                            stale,
                            content_dirty_disk: false,
                            indent,
                            _sub: sub,
                        });
                    }
                    Err(err) => {
                        let cached = ws.store.load_tab_content(meta.id);
                        let lang = meta.effective_language();
                        let never_saved = meta.synced_mtime.is_none() && !path.exists();
                        let (editor, spell_decorations, sub) = create_editor_state(
                            &cached,
                            lang,
                            meta.decoded_lossy,
                            &ws.settings,
                            None,
                            &ws.spell_checker,
                            meta.id,
                            window,
                            cx,
                        );
                        if !never_saved && ws.status_flash.is_none() {
                            ws.flash(format!("Open failed: {err}"));
                        }
                        let (pristine, saved_enc, saved_eol, stale) = if never_saved {
                            (
                                Some(String::new()),
                                meta.file_encoding,
                                meta.file_eol,
                                false,
                            )
                        } else {
                            (None, None, None, true)
                        };
                        ws.tabs.push(OpenTab {
                            meta,
                            editor,
                            spell_decorations,
                            pristine_content: pristine,
                            saved_encoding: saved_enc,
                            saved_eol,
                            conflict: false,
                            stale,
                            content_dirty_disk: false,
                            indent: (ws.settings.tab_size, false),
                            _sub: sub,
                        });
                    }
                }
            } else {
                let content = ws.store.load_tab_content(meta.id);
                let lang = meta.effective_language();
                let (editor, spell_decorations, sub) = create_editor_state(
                    &content,
                    lang,
                    false,
                    &ws.settings,
                    None,
                    &ws.spell_checker,
                    meta.id,
                    window,
                    cx,
                );
                ws.tabs.push(OpenTab {
                    meta,
                    editor,
                    spell_decorations,
                    pristine_content: None,
                    saved_encoding: None,
                    saved_eol: None,
                    conflict: false,
                    stale: false,
                    content_dirty_disk: false,
                    indent: (ws.settings.tab_size, false),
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
            let (editor, spell_decorations, sub) = create_editor_state(
                WELCOME_NOTE,
                LanguageId::Markdown,
                false,
                &ws.settings,
                None,
                &ws.spell_checker,
                id,
                window,
                cx,
            );
            ws.tabs.push(OpenTab {
                meta,
                editor,
                spell_decorations,
                pristine_content: None,
                saved_encoding: None,
                saved_eol: None,
                conflict: false,
                stale: false,
                content_dirty_disk: true,
                indent: (ws.settings.tab_size, false),
                _sub: sub,
            });
            ws.active_tab_id = Some(id);
            ws.flush_debounced_now(cx);
        }

        let json_ids: Vec<TabId> = ws
            .tabs
            .iter()
            .filter(|t| t.meta.effective_language() == LanguageId::Json)
            .map(|t| t.meta.id)
            .collect();
        for jid in json_ids {
            ws.validate_tab_json(jid, cx);
        }

        if let Some(path) = startup_file {
            ws.open_file_path(path, window, cx);
        } else {
            ws.scroll_to_active_tab();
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
        if self.settings.spell_check {
            self.pending_spell_check = Some((tab_id, now + 250));
        }
        if self
            .tabs
            .iter()
            .any(|t| t.meta.id == tab_id && t.meta.effective_language() == LanguageId::Json)
        {
            self.pending_json_validate = Some((tab_id, now + 250));
        }
        // Debounce disk writes to 350ms (zero synchronous fsync on every keystroke!)
        self.pending_persist_at_ms = Some(now + 350);
        if dirty_changed {
            cx.notify();
        }
    }

    pub fn maybe_flush_debounced(&mut self, cx: &mut Context<Self>) -> bool {
        let now = now_ms();
        let mut changed = false;
        if let Some(at) = self.pending_persist_at_ms
            && now >= at
        {
            self.flush_debounced_now(cx);
            changed = true;
        }
        if let Some((tab_id, at)) = self.pending_spell_check
            && now >= at
        {
            self.pending_spell_check = None;
            if self.settings.spell_check {
                self.refresh_tab_spell_check(tab_id, cx);
                changed = true;
            }
        }
        if let Some((tab_id, at)) = self.pending_json_validate
            && now >= at
        {
            self.pending_json_validate = None;
            self.validate_tab_json(tab_id, cx);
            changed = true;
        }
        changed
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

    pub fn hide_window_to_tray(&mut self, window: &Window) {
        self.save_window_bounds(window);
        if let Some(hwnd) = self.hwnd {
            zpad_platform::windows_shell::hide_window(hwnd);
        }
    }

    pub fn reset_window_bounds(&mut self, window: &Window) {
        let _ = self.settings_store.update(|s| s.window_bounds = None);
        self.settings = self.settings_store.get();
        if let Some(hwnd) = self.hwnd {
            zpad_platform::windows_shell::reset_window_rect(
                hwnd,
                DEFAULT_WINDOW_W,
                DEFAULT_WINDOW_H,
                window.scale_factor(),
            );
        }
    }

    pub fn new_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let meta = TabMeta::new_internal(now_ms());
        let id = meta.id;
        let (editor, spell_decorations, sub) = create_editor_state(
            "",
            LanguageId::Markdown,
            false,
            &self.settings,
            None,
            &self.spell_checker,
            id,
            window,
            cx,
        );
        self.tabs.push(OpenTab {
            meta,
            editor,
            spell_decorations,
            pristine_content: None,
            saved_encoding: None,
            saved_eol: None,
            conflict: false,
            stale: false,
            content_dirty_disk: true,
            indent: (self.settings.tab_size, false),
            _sub: sub,
        });
        self.active_tab_id = Some(id);
        self.palette = None;
        self.scroll_to_active_tab();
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
        if path.is_dir() {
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
            self.scroll_to_active_tab();
            self.persist_index();
            self.focus_active_editor(window, cx);
            cx.notify();
            return;
        }

        if !path.exists() {
            let default_eol = if cfg!(target_os = "windows") {
                FileEol::Crlf
            } else {
                FileEol::Lf
            };
            let mut meta = TabMeta::new_file_backed(
                path.clone(),
                FileEncoding::Utf8,
                default_eol,
                false,
                None,
                now_ms(),
            );
            let lang = meta.effective_language();
            meta.language = Some(lang);
            let id = meta.id;
            let (editor, spell_decorations, sub) = create_editor_state(
                "",
                lang,
                false,
                &self.settings,
                None,
                &self.spell_checker,
                id,
                window,
                cx,
            );
            self.tabs.push(OpenTab {
                meta,
                editor,
                spell_decorations,
                pristine_content: Some(String::new()),
                saved_encoding: Some(FileEncoding::Utf8),
                saved_eol: Some(default_eol),
                conflict: false,
                stale: false,
                content_dirty_disk: true,
                indent: (self.settings.tab_size, false),
                _sub: sub,
            });
            self.active_tab_id = Some(id);
            self.palette = None;
            self.scroll_to_active_tab();
            self.flash(format!(
                "New file: {} (Ctrl+S to save)",
                path.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("file")
            ));
            self.flush_debounced_now(cx);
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
                let indent = zpad_core::detect_indent(&opened.text, self.settings.tab_size);
                let (editor, spell_decorations, sub) = create_editor_state(
                    &opened.text,
                    lang,
                    lossy,
                    &self.settings,
                    Some(indent),
                    &self.spell_checker,
                    id,
                    window,
                    cx,
                );
                self.tabs.push(OpenTab {
                    meta,
                    editor,
                    spell_decorations,
                    pristine_content: Some(opened.text),
                    saved_encoding: Some(opened.encoding),
                    saved_eol: Some(opened.eol),
                    conflict: false,
                    stale: false,
                    content_dirty_disk: true,
                    indent,
                    _sub: sub,
                });
                self.active_tab_id = Some(id);
                self.palette = None;
                self.scroll_to_active_tab();
                let _ = self.settings_store.update(|s| s.push_recent_file(path));
                self.settings = self.settings_store.get();
                if lossy {
                    self.flash("Opened read-only (lossy decode) — use Save As (F12) to re-encode");
                }
                if lang == LanguageId::Json {
                    self.validate_tab_json(id, cx);
                }
                self.flush_debounced_now(cx);
                self.focus_active_editor(window, cx);
            }
            Err(e) => {
                let msg = match e {
                    zpad_core::FileIoError::BinaryFile { path } => format!(
                        "Cannot open {}: binary file",
                        path.file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("file")
                    ),
                    zpad_core::FileIoError::FileTooLarge {
                        path,
                        size_bytes,
                        max_bytes,
                    } => {
                        let name = path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("file");
                        let size_mb = size_bytes as f64 / (1024.0 * 1024.0);
                        let max_mb = max_bytes as f64 / (1024.0 * 1024.0);
                        format!("Cannot open {name}: {size_mb:.1} MB exceeds {max_mb:.0} MB limit")
                    }
                    other => format!("Open failed: {other}"),
                };
                self.flash(msg);
            }
        }
        cx.notify();
    }

    /// Saves a specific file-backed tab with an mtime conflict guard.
    /// Returns `Ok(lossy)` when saved, or `Err(reason)` when blocked or failed.
    fn save_tab_in_place(&mut self, tab_id: TabId, cx: &gpui_kit::App) -> Result<bool, String> {
        let Some(pos) = self.tabs.iter().position(|t| t.meta.id == tab_id) else {
            return Err("Tab not found".to_string());
        };
        if !self.tabs[pos].meta.can_save_in_place() {
            return Err("Read-only / lossy file — use Save As (F12)".to_string());
        }
        let (Some(path), Some(encoding), Some(eol)) = (
            self.tabs[pos].meta.file_path.clone(),
            self.tabs[pos].meta.file_encoding,
            self.tabs[pos].meta.file_eol,
        ) else {
            return Err("Incomplete file metadata — use Save As (F12)".to_string());
        };

        let observed = file_mtime_ms(&path);
        match (self.tabs[pos].meta.synced_mtime, observed) {
            (Some(synced), Some(disk)) if disk != synced => {
                self.tabs[pos].conflict = true;
                self.tabs[pos].stale = true;
                return Err("File changed on disk — resolve conflict above".to_string());
            }
            (None, Some(_)) => {
                self.tabs[pos].conflict = true;
                self.tabs[pos].stale = true;
                return Err("File created on disk — resolve conflict above".to_string());
            }
            _ => {}
        }

        let text = self.tabs[pos].editor.read(cx).value().to_string();
        match write_file_encoded(&path, &text, encoding, eol) {
            Ok(res) => {
                let t = &mut self.tabs[pos];
                t.meta.synced_mtime = res.mtime;
                t.meta.is_dirty = false;
                t.saved_encoding = Some(encoding);
                t.saved_eol = Some(eol);
                t.conflict = false;
                t.stale = false;
                t.pristine_content = Some(text);
                t.content_dirty_disk = false;
                let _ = self.store.delete_tab_content(tab_id);
                Ok(res.lossy)
            }
            Err(e) => Err(format!("Save failed: {e}")),
        }
    }

    pub fn save_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else { return };
        if !tab.meta.is_file_backed() {
            self.save_active_as(window, cx);
            return;
        }
        let tab_id = tab.meta.id;
        let path_name = tab
            .meta
            .file_path
            .as_deref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("file")
            .to_string();

        match self.save_tab_in_place(tab_id, cx) {
            Ok(lossy) => {
                if let Some(path) = self.active_tab().and_then(|t| t.meta.file_path.clone()) {
                    let _ = self.settings_store.update(|s| s.push_recent_file(path));
                    self.settings = self.settings_store.get();
                }
                self.persist_index();
                if lossy {
                    self.flash("Saved with lossy character substitution (Windows-1252)");
                } else {
                    self.flash(format!("Saved {path_name}"));
                }
            }
            Err(msg) => self.flash(msg),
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
                .map(zpad_core::sanitize_suggested_filename)
                .unwrap_or_else(|| "note.md".to_string())
        } else {
            let raw = zpad_core::sanitize_suggested_filename(&tab.display_title(cx));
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

    pub fn open_file_paths(&self) -> Vec<PathBuf> {
        self.tabs
            .iter()
            .filter(|t| t.meta.open)
            .filter_map(|t| t.meta.file_path.clone())
            .collect()
    }

    fn reconcile_tab_at(&mut self, pos: usize, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(path) = self.tabs[pos].meta.file_path.clone() else {
            return false;
        };
        let is_active = self.active_tab_id == Some(self.tabs[pos].meta.id);
        let is_dirty = self.tabs[pos].meta.is_dirty;
        let synced_mtime = self.tabs[pos].meta.synced_mtime;
        let observed = file_mtime_ms(&path);

        // Handle a never-saved CLI path that was created externally on disk.
        if synced_mtime.is_none() && observed.is_some() {
            let was_conflict = self.tabs[pos].conflict;
            if is_dirty {
                self.tabs[pos].stale = true;
                self.tabs[pos].conflict = true;
                if !was_conflict && is_active {
                    self.flash("File created on disk — resolve conflict above");
                }
                return !was_conflict;
            }
            if let Ok(opened) = read_file_encoded(&path) {
                let text_for_ed = opened.text.clone();
                let t = &mut self.tabs[pos];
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
                self.persist_index();
                return true;
            }
            return false;
        }

        let freshness = zpad_core::compute_freshness(is_dirty, synced_mtime, observed);
        match freshness {
            Freshness::InSync | Freshness::LocalOnly => {
                let changed = self.tabs[pos].stale || self.tabs[pos].conflict;
                self.tabs[pos].stale = false;
                self.tabs[pos].conflict = false;
                changed
            }
            Freshness::Conflict => {
                let was_conflict = self.tabs[pos].conflict;
                self.tabs[pos].stale = true;
                self.tabs[pos].conflict = true;
                if !was_conflict && is_active {
                    self.flash("File changed on disk — resolve conflict above");
                }
                !was_conflict
            }
            Freshness::Stale => {
                // Reload silently only when clean
                match read_file_encoded(&path) {
                    Ok(opened) => {
                        let text_for_ed = opened.text.clone();
                        let t = &mut self.tabs[pos];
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
                        if is_active {
                            let name = path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("file");
                            self.flash(format!("Reloaded {name} from disk"));
                        }
                        self.persist_index();
                        true
                    }
                    Err(err) => {
                        if is_active {
                            self.flash(format!("Auto-reload skipped: {err}"));
                        }
                        false
                    }
                }
            }
            Freshness::Unknown => false,
        }
    }

    pub fn reconcile_active_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.active_tab_id else { return };
        if let Some(pos) = self.tabs.iter().position(|t| t.meta.id == id)
            && self.reconcile_tab_at(pos, window, cx)
        {
            cx.notify();
        }
    }

    pub fn reconcile_changed_paths(
        &mut self,
        paths: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut changed = false;
        for pos in 0..self.tabs.len() {
            if !self.tabs[pos].meta.open {
                continue;
            }
            let matches = self.tabs[pos]
                .meta
                .file_path
                .as_deref()
                .is_some_and(|tab_path| paths.iter().any(|p| paths_match(tab_path, p)));
            if matches && self.reconcile_tab_at(pos, window, cx) {
                changed = true;
            }
        }
        if changed {
            cx.notify();
        }
    }

    pub fn reconcile_all_file_tabs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut changed = false;
        for pos in 0..self.tabs.len() {
            if self.tabs[pos].meta.open
                && self.tabs[pos].meta.is_file_backed()
                && self.reconcile_tab_at(pos, window, cx)
            {
                changed = true;
            }
        }
        if changed {
            cx.notify();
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

    /// Probes all dirty/conflicted file-backed tabs (or a specified subset) without
    /// silently writing any external file to disk.
    fn collect_unsaved_file_items(
        &mut self,
        only_ids: Option<&[TabId]>,
        cx: &gpui_kit::App,
    ) -> Vec<UnsavedTabItem> {
        let mut items = Vec::new();
        for tab in &mut self.tabs {
            if !tab.meta.is_file_backed() {
                continue;
            }
            if let Some(ids) = only_ids
                && !ids.contains(&tab.meta.id)
            {
                continue;
            }
            if !tab.conflict && !tab.meta.is_dirty {
                continue;
            }
            if let Some(path) = tab.meta.file_path.as_deref() {
                let observed = file_mtime_ms(path);
                let disk_conflict = match (tab.meta.synced_mtime, observed) {
                    (Some(synced), Some(disk)) => disk != synced,
                    (None, Some(_)) => true,
                    _ => false,
                };
                if disk_conflict {
                    tab.conflict = true;
                    tab.stale = true;
                }
            }
            let (reason, can_save) = if tab.conflict {
                ("Changed on disk (conflict — resolve before saving)".to_string(), false)
            } else if tab.meta.decoded_lossy {
                ("Read-only lossy decode (use Save As)".to_string(), false)
            } else if !tab.meta.can_save_in_place() {
                ("Incomplete file metadata (use Save As)".to_string(), false)
            } else {
                ("Unsaved changes".to_string(), true)
            };
            items.push(UnsavedTabItem {
                tab_id: tab.meta.id,
                title: tab.display_title(cx),
                reason,
                can_save,
            });
        }
        items
    }

    fn finish_close_action(&mut self, action: CloseConfirmAction, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            CloseConfirmAction::CloseTabs(_) => {
                if self
                    .active_tab_id
                    .is_none_or(|aid| !self.open_tabs().iter().any(|t| t.meta.id == aid))
                {
                    self.active_tab_id = self.open_tabs().first().map(|t| t.meta.id);
                }
                if self.open_tabs().is_empty() {
                    self.new_note(window, cx);
                } else {
                    self.scroll_to_active_tab();
                    self.persist_index();
                    self.focus_active_editor(window, cx);
                    cx.notify();
                }
            }
            CloseConfirmAction::Quit => {
                self.save_window_bounds(window);
                self.persist_index();
                cx.quit();
            }
            CloseConfirmAction::InstallUpdate(path) => {
                self.save_window_bounds(window);
                self.persist_index();
                match zpad_platform::updater::launch_silent_installer(&path) {
                    Ok(()) => cx.quit(),
                    Err(e) => {
                        self.flash(format!("Could not launch updater: {e}"));
                        cx.notify();
                    }
                }
            }
        }
    }

    /// Persists internal notes and checks for unsaved/conflicted file-backed tabs.
    /// Returns `true` when safe to quit immediately, or `false` when confirmation is shown.
    pub fn request_quit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.save_window_bounds(window);
        self.flush_debounced_now(cx);
        let items = self.collect_unsaved_file_items(None, cx);
        if items.is_empty() {
            true
        } else {
            self.palette = None;
            self.close_confirm = Some(CloseConfirmState {
                action: CloseConfirmAction::Quit,
                items,
            });
            cx.notify();
            false
        }
    }

    pub fn cancel_close_confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(target_id) = self
            .close_confirm
            .as_ref()
            .and_then(|c| c.items.first().map(|i| i.tab_id))
            && self.tabs.iter().any(|t| t.meta.id == target_id)
        {
            self.active_tab_id = Some(target_id);
            self.scroll_to_active_tab();
        }
        self.close_confirm = None;
        self.focus_active_editor(window, cx);
        cx.notify();
    }

    pub fn confirm_discard_and_proceed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.close_confirm.take() else {
            return;
        };
        match &state.action {
            CloseConfirmAction::CloseTabs(ids) => {
                for id in ids {
                    self.force_close_tab(*id, cx);
                }
            }
            CloseConfirmAction::Quit | CloseConfirmAction::InstallUpdate(_) => {
                // Clear explicitly discarded non-conflicted file-backed edits so next launch
                // loads the on-disk state; keep conflicted/blocked backups untouched.
                for item in &state.items {
                    if !item.can_save {
                        continue;
                    }
                    let _ = self.store.delete_tab_content(item.tab_id);
                    if let Some(pos) = self.tabs.iter().position(|t| t.meta.id == item.tab_id) {
                        if self.tabs[pos].meta.synced_mtime.is_none()
                            && self.tabs[pos]
                                .meta
                                .file_path
                                .as_deref()
                                .is_some_and(|p| !p.exists())
                        {
                            self.tabs.remove(pos);
                        } else {
                            self.tabs[pos].meta.is_dirty = false;
                            self.tabs[pos].content_dirty_disk = false;
                        }
                    }
                }
            }
        }
        self.finish_close_action(state.action, window, cx);
    }

    pub fn confirm_save_and_proceed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.close_confirm.take() else {
            return;
        };
        let mut remaining_items = Vec::new();
        let mut remaining_ids = Vec::new();
        let mut failed_any = false;
        for item in state.items {
            if !self.tabs.iter().any(|t| t.meta.id == item.tab_id) {
                continue;
            }
            if !item.can_save {
                remaining_ids.push(item.tab_id);
                remaining_items.push(item);
                continue;
            }
            match self.save_tab_in_place(item.tab_id, cx) {
                Ok(_) => {
                    if matches!(state.action, CloseConfirmAction::CloseTabs(_)) {
                        self.force_close_tab(item.tab_id, cx);
                    }
                }
                Err(reason) => {
                    failed_any = true;
                    remaining_ids.push(item.tab_id);
                    remaining_items.push(UnsavedTabItem {
                        tab_id: item.tab_id,
                        title: item.title,
                        reason,
                        can_save: false,
                    });
                }
            }
        }
        self.persist_index();
        if remaining_items.is_empty() {
            self.finish_close_action(state.action, window, cx);
        } else {
            if let Some(first) = remaining_items.first() {
                self.active_tab_id = Some(first.tab_id);
                self.scroll_to_active_tab();
            }
            let next_action = match state.action {
                CloseConfirmAction::CloseTabs(_) => CloseConfirmAction::CloseTabs(remaining_ids),
                other => other,
            };
            self.close_confirm = Some(CloseConfirmState {
                action: next_action,
                items: remaining_items,
            });
            if failed_any {
                self.flash("Some files could not be saved — resolve above");
            }
            cx.notify();
        }
    }

    pub fn check_for_updates(&mut self, manual: bool, cx: &mut Context<Self>) {
        if matches!(self.update_state, UpdateState::Checking | UpdateState::Downloading(_)) {
            if manual {
                self.flash("Update check already in progress…");
                cx.notify();
            }
            return;
        }
        self.update_state = UpdateState::Checking;
        if manual {
            self.flash("Checking GitHub Releases for updates…");
        }
        let tx = self.update_tx.clone();
        std::thread::spawn(move || {
            let result = zpad_platform::updater::check_for_update(env!("CARGO_PKG_VERSION"));
            let _ = tx.send(UpdateEvent::CheckResult { manual, result });
        });
        cx.notify();
    }

    pub fn on_update_event(&mut self, event: UpdateEvent, cx: &mut Context<Self>) {
        match event {
            UpdateEvent::CheckResult { manual, result } => match result {
                Ok(Some(info)) => {
                    self.update_dismissed = false;
                    self.flash(format!("Z Pad v{} is available", info.version));
                    self.update_state = UpdateState::Available(info);
                }
                Ok(None) => {
                    self.update_state = UpdateState::Idle;
                    if manual {
                        self.flash(format!("Z Pad is up to date (v{})", env!("CARGO_PKG_VERSION")));
                    }
                }
                Err(e) => {
                    self.update_state = UpdateState::Idle;
                    if manual {
                        self.flash(format!("Update check failed: {e}"));
                    }
                }
            },
            UpdateEvent::DownloadResult { info, result } => match result {
                Ok(path) => {
                    self.update_dismissed = false;
                    self.flash(format!("Z Pad v{} verified and ready to install", info.version));
                    self.update_state = UpdateState::ReadyToInstall { info, path };
                }
                Err(e) => {
                    self.update_state = UpdateState::Available(info);
                    self.flash(format!("Update download failed: {e}"));
                }
            },
        }
        cx.notify();
    }

    pub fn download_update(&mut self, cx: &mut Context<Self>) {
        let info = match &self.update_state {
            UpdateState::Available(info) => info.clone(),
            _ => return,
        };
        self.update_state = UpdateState::Downloading(info.clone());
        self.flash(format!("Downloading and verifying v{}…", info.version));
        let tx = self.update_tx.clone();
        std::thread::spawn(move || {
            let result = zpad_platform::updater::download_and_verify_installer(
                &info,
                env!("CARGO_PKG_VERSION"),
            );
            let _ = tx.send(UpdateEvent::DownloadResult { info, result });
        });
        cx.notify();
    }

    pub fn dismiss_update_banner(&mut self, cx: &mut Context<Self>) {
        self.update_dismissed = true;
        cx.notify();
    }

    pub fn open_update_release_notes(&mut self, cx: &mut Context<Self>) {
        let url = match &self.update_state {
            UpdateState::Available(i)
            | UpdateState::Downloading(i)
            | UpdateState::ReadyToInstall { info: i, .. } => i.html_url.clone(),
            _ => return,
        };
        if !url.is_empty()
            && let Err(e) = zpad_platform::open_external(&url)
        {
            self.flash(format!("Could not open release notes: {e}"));
            cx.notify();
        }
    }

    pub fn install_update_and_restart(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = match &self.update_state {
            UpdateState::ReadyToInstall { path, .. } => path.clone(),
            _ => return,
        };
        // Never bypass unsaved/conflict safety before running the silent installer.
        self.save_window_bounds(window);
        self.flush_debounced_now(cx);
        let items = self.collect_unsaved_file_items(None, cx);
        if !items.is_empty() {
            self.palette = None;
            self.close_confirm = Some(CloseConfirmState {
                action: CloseConfirmAction::InstallUpdate(path),
                items,
            });
            cx.notify();
            return;
        }
        match zpad_platform::updater::launch_silent_installer(&path) {
            Ok(()) => cx.quit(),
            Err(e) => {
                self.flash(format!("Could not launch updater: {e}"));
                cx.notify();
            }
        }
    }

    pub fn select_tab(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(t) = self.tabs.iter_mut().find(|t| t.meta.id == id) {
            t.meta.open = true;
            t.meta.closed_at = None;
            self.active_tab_id = Some(id);
            self.palette = None;
            self.reconcile_active_tab(window, cx);
            self.scroll_to_active_tab();
            if self.find_open {
                self.sync_active_find_query(cx);
            }
            self.persist_index();
            self.focus_active_editor(window, cx);
            cx.notify();
        }
    }

    /// Closes a tab without prompting or writing file-backed changes to disk.
    fn force_close_tab(&mut self, id: TabId, cx: &mut Context<Self>) {
        let Some(pos) = self.tabs.iter().position(|t| t.meta.id == id) else {
            return;
        };
        if self.tabs[pos].meta.is_file_backed() {
            if let Some(path) = self.tabs[pos].meta.file_path.clone()
                && path.is_file()
            {
                self.push_closed_tab(ClosedTabRecord::File(path));
            }
            let _ = self.store.delete_tab_content(id);
            self.tabs.remove(pos);
        } else {
            self.flush_debounced_now(cx);
            self.tabs[pos].meta.open = false;
            self.tabs[pos].meta.closed_at = Some(now_ms());
            self.push_closed_tab(ClosedTabRecord::Internal(id));
        }
    }

    fn close_tabs_with_prompt(
        &mut self,
        ids: Vec<TabId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if ids.is_empty() {
            return;
        }
        let unsaved = self.collect_unsaved_file_items(Some(&ids), cx);
        let unsaved_ids: Vec<TabId> = unsaved.iter().map(|i| i.tab_id).collect();
        for id in ids {
            if !unsaved_ids.contains(&id) {
                self.force_close_tab(id, cx);
            }
        }
        if !unsaved.is_empty() {
            if let Some(first) = unsaved.first() {
                self.active_tab_id = Some(first.tab_id);
                self.scroll_to_active_tab();
            }
            self.palette = None;
            self.close_confirm = Some(CloseConfirmState {
                action: CloseConfirmAction::CloseTabs(unsaved_ids),
                items: unsaved,
            });
            self.persist_index();
            cx.notify();
            return;
        }
        self.finish_close_action(CloseConfirmAction::CloseTabs(Vec::new()), window, cx);
    }

    /// Safely closes a tab: prompts Save / Don't Save / Cancel for dirty or conflicted files.
    pub fn close_tab(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        self.close_tabs_with_prompt(vec![id], window, cx);
    }

    /// Closes all open tabs regardless of pin status (prompting for dirty/conflicted files)
    /// and ensures at least one empty note remains open.
    pub fn close_all_tabs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids: Vec<TabId> = self.open_tabs().into_iter().map(|t| t.meta.id).collect();
        if ids.is_empty() {
            self.new_note(window, cx);
            return;
        }
        self.close_tabs_with_prompt(ids, window, cx);
    }

    pub fn select_tab_by_index(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.open_tabs().get(index).map(|t| t.meta.id) {
            self.select_tab(id, window, cx);
        }
    }

    pub fn clear_active_content(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        if tab.meta.decoded_lossy {
            self.flash("Lossy file is read-only — use Save As (F12)");
            cx.notify();
            return;
        }
        let tab_id = tab.meta.id;
        let editor = tab.editor.clone();
        if editor.read(cx).value().is_empty() {
            return;
        }
        editor.update(cx, |s, cx| s.replace_all("", window, cx));
        self.on_editor_changed(tab_id, cx);
        self.flash("Cleared tab content");
        cx.notify();
    }

    fn push_closed_tab(&mut self, record: ClosedTabRecord) {
        self.closed_tabs.retain(|r| r != &record);
        self.closed_tabs.push(record);
        if self.closed_tabs.len() > MAX_CLOSED_TABS {
            let drain = self.closed_tabs.len() - MAX_CLOSED_TABS;
            self.closed_tabs.drain(0..drain);
        }
    }

    pub fn reopen_closed_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        while let Some(record) = self.closed_tabs.pop() {
            match record {
                ClosedTabRecord::Internal(id) => {
                    if self.tabs.iter().any(|t| t.meta.id == id) {
                        self.select_tab(id, window, cx);
                        self.flash("Reopened closed note");
                        cx.notify();
                        return;
                    }
                }
                ClosedTabRecord::File(path) => {
                    if path.is_file() {
                        self.open_file_path(path, window, cx);
                        self.flash("Reopened closed file");
                        cx.notify();
                        return;
                    }
                }
            }
        }
        self.flash("No recently closed tabs");
        cx.notify();
    }

    pub fn active_line_count(&self, cx: &gpui_kit::App) -> usize {
        self.active_tab()
            .map(|t| t.editor.read(cx).value().lines().count().max(1))
            .unwrap_or(1)
    }

    pub fn apply_go_to_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.palette_input.read(cx).value().to_string();
        let line_count = self.active_line_count(cx);
        let Some((line_1, col_1)) = zpad_core::parse_line_col(&raw, line_count) else {
            self.flash("Enter a line number or line:col (e.g. 42 or 42:12)");
            cx.notify();
            return;
        };
        let Some(tab) = self.active_tab() else {
            self.palette = None;
            cx.notify();
            return;
        };
        let line_0 = line_1 - 1;
        let col_0 = col_1 - 1;
        tab.editor.update(cx, |s, cx| {
            s.set_cursor_position(Position::new(line_0 as u32, col_0 as u32), window, cx);
        });
        if let Some(t) = self.active_tab_mut() {
            t.meta.view_mode = ViewMode::Raw;
        }
        self.palette = None;
        self.focus_active_editor(window, cx);
        self.flash(format!("Jumped to Ln {line_1}, Col {col_1}"));
        cx.notify();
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
            .filter(|t| t.meta.id != keep_id && !t.meta.pinned)
            .map(|t| t.meta.id)
            .collect();
        self.close_tabs_with_prompt(ids, window, cx);
    }

    pub fn close_right_tabs(
        &mut self,
        anchor_id: TabId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let open: Vec<(TabId, bool)> = self
            .open_tabs()
            .into_iter()
            .map(|t| (t.meta.id, t.meta.pinned))
            .collect();
        let Some(idx) = open.iter().position(|(id, _)| *id == anchor_id) else {
            return;
        };
        let ids: Vec<TabId> = open
            .into_iter()
            .skip(idx + 1)
            .filter_map(|(id, pinned)| (!pinned).then_some(id))
            .collect();
        self.close_tabs_with_prompt(ids, window, cx);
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

    pub fn scroll_to_active_tab(&self) {
        let open = self.open_tabs();
        let pinned_count = open.iter().filter(|t| t.meta.pinned).count();
        if let Some(active_id) = self.active_tab_id
            && let Some(ix) = open.iter().position(|t| t.meta.id == active_id)
            && ix >= pinned_count
        {
            self.tab_bar_scroll.scroll_to_item(ix - pinned_count);
        }
    }

    pub fn toggle_pin(&mut self, id: TabId) {
        if let Some(t) = self.tabs.iter_mut().find(|t| t.meta.id == id) {
            t.meta.pinned = !t.meta.pinned;
            let pinned = t.meta.pinned;
            self.flash(if pinned { "Pinned tab" } else { "Unpinned tab" });
        }
        self.persist_index();
    }

    fn tab_disk_path(&self, id: TabId) -> Option<(PathBuf, bool)> {
        let tab = self.tabs.iter().find(|t| t.meta.id == id)?;
        if let Some(path) = tab.meta.file_path.as_ref() {
            Some((path.clone(), true))
        } else {
            Some((self.store.tab_content_path(id), false))
        }
    }

    pub fn reveal_tab_in_explorer(&mut self, id: TabId, cx: &mut Context<Self>) {
        let Some((path, is_file)) = self.tab_disk_path(id) else {
            return;
        };
        if !is_file
            && let Some(tab) = self.tabs.iter_mut().find(|t| t.meta.id == id)
            && (!path.exists() || tab.content_dirty_disk)
        {
            let text = tab.editor.read(cx).value();
            if self.store.save_tab_content(id, text.as_ref()).is_ok() {
                tab.content_dirty_disk = false;
            }
        }
        #[cfg(target_os = "windows")]
        {
            if path.exists() {
                let _ = std::process::Command::new("explorer")
                    .arg(format!("/select,{}", path.display()))
                    .spawn();
            } else if let Some(parent) = path.parent() {
                let _ = std::process::Command::new("explorer").arg(parent).spawn();
            }
        }
    }

    pub fn copy_tab_path(&mut self, id: TabId, cx: &mut Context<Self>) {
        if let Some((path, is_file)) = self.tab_disk_path(id) {
            cx.write_to_clipboard(ClipboardItem::new_string(path.display().to_string()));
            self.flash(if is_file {
                "Copied file path"
            } else {
                "Copied note path"
            });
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
        let (editor, spell_decorations, sub) = create_editor_state(
            &entry.content,
            LanguageId::Markdown,
            false,
            &self.settings,
            None,
            &self.spell_checker,
            meta.id,
            window,
            cx,
        );
        self.tabs.push(OpenTab {
            meta,
            editor,
            spell_decorations,
            pristine_content: None,
            saved_encoding: None,
            saved_eol: None,
            conflict: false,
            stale: false,
            content_dirty_disk: true,
            indent: (self.settings.tab_size, false),
            _sub: sub,
        });
        self.active_tab_id = Some(id);
        self.palette = None;
        self.scroll_to_active_tab();
        self.flush_debounced_now(cx);
        self.focus_active_editor(window, cx);
        self.flash("Restored note from Trash Bin");
        cx.notify();
    }

    pub fn delete_selected_bin_entry(&mut self, cx: &mut Context<Self>) {
        if self.palette != Some(PaletteKind::Bin) {
            return;
        }
        let items = self.filtered_palette_items(cx);
        let Some(item) = items.get(self.palette_selected) else {
            return;
        };
        let Ok(uuid) = uuid::Uuid::parse_str(&item.id) else {
            return;
        };
        let id = TabId(uuid);
        let Some(idx) = self.bin_entries.iter().position(|e| e.id == id) else {
            return;
        };
        let title = self.bin_entries[idx].display_title();
        self.bin_entries.remove(idx);
        let _ = self.store.delete_bin_entry(id);
        let new_len = self.filtered_palette_items(cx).len();
        self.palette_selected = if new_len == 0 {
            0
        } else {
            self.palette_selected.min(new_len - 1)
        };
        self.flash(format!("Permanently deleted \"{title}\""));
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
        self.refresh_all_spell_check(cx);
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
        self.refresh_all_spell_check(cx);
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

    pub fn refresh_tab_spell_check(&self, tab_id: TabId, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.iter().find(|t| t.meta.id == tab_id) else {
            return;
        };
        if !self.settings.spell_check {
            tab.spell_decorations.clear(cx);
            return;
        }
        let tokens = ZedTokens::for_preset(self.settings.theme_preset, Theme::global(cx).is_dark());
        let (text, cursor, has_selection) = {
            let state = tab.editor.read(cx);
            let sel = state.selected_range();
            (state.value().to_string(), state.cursor(), !sel.is_empty())
        };
        let ranges = self.spell_checker.check_ranges(&text);
        let decos = build_spell_decorations(ranges, cursor, has_selection, tokens);
        tab.spell_decorations.set(decos, cx);
    }

    pub fn refresh_all_spell_check(&self, cx: &mut Context<Self>) {
        let ids: Vec<TabId> = self.tabs.iter().map(|t| t.meta.id).collect();
        for id in ids {
            self.refresh_tab_spell_check(id, cx);
        }
    }

    pub fn validate_tab_json(&self, tab_id: TabId, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.iter().find(|t| t.meta.id == tab_id) else {
            return;
        };
        let is_json = tab.meta.effective_language() == LanguageId::Json;
        let text = if is_json {
            tab.editor.read(cx).value().to_string()
        } else {
            String::new()
        };
        let diag = if is_json && !text.trim().is_empty() {
            match serde_json::from_str::<serde_json::Value>(&text) {
                Ok(_) => None,
                Err(err) => {
                    let line_count = text.lines().count().max(1);
                    let line_0 = err.line().saturating_sub(1).min(line_count - 1);
                    let line_len = text
                        .lines()
                        .nth(line_0)
                        .map(|l| l.chars().count())
                        .unwrap_or(0);
                    let col_0 = err.column().saturating_sub(1).min(line_len);
                    let col_end = if col_0 < line_len {
                        col_0 + 1
                    } else {
                        col_0
                    };
                    let start = Position::new(line_0 as u32, col_0 as u32);
                    let end = Position::new(line_0 as u32, col_end as u32);
                    Some(
                        Diagnostic::new(start..end, err.to_string())
                            .with_severity(DiagnosticSeverity::Error)
                            .with_source("json"),
                    )
                }
            }
        } else {
            None
        };
        tab.editor.update(cx, |s, cx| {
            if let Some(ds) = s.diagnostics_mut() {
                ds.clear();
                if let Some(d) = diag {
                    ds.push(d);
                }
                cx.notify();
            }
        });
    }

    pub fn format_active_json(&mut self, pretty: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        if tab.meta.decoded_lossy {
            self.flash("Read-only file — JSON format blocked");
            self.focus_active_editor(window, cx);
            cx.notify();
            return;
        }
        let tab_id = tab.meta.id;
        let editor = tab.editor.clone();
        let text = editor.read(cx).value().to_string();
        if text.trim().is_empty() {
            self.focus_active_editor(window, cx);
            cx.notify();
            return;
        }
        match serde_json::from_str::<serde_json::Value>(&text) {
            Ok(val) => {
                let formatted = if pretty {
                    serde_json::to_string_pretty(&val)
                } else {
                    serde_json::to_string(&val)
                };
                match formatted {
                    Ok(out) => {
                        if out != text {
                            editor.update(cx, |s, cx| {
                                s.replace_all(out, window, cx);
                            });
                            self.on_editor_changed(tab_id, cx);
                        }
                        self.validate_tab_json(tab_id, cx);
                        self.flash(if pretty {
                            "Formatted JSON"
                        } else {
                            "Minified JSON"
                        });
                    }
                    Err(e) => self.flash(format!("JSON format failed: {e}")),
                }
            }
            Err(err) => {
                let line_count = text.lines().count().max(1);
                let line_0 = err.line().saturating_sub(1).min(line_count - 1);
                let col_0 = err.column().saturating_sub(1);
                editor.update(cx, |s, cx| {
                    s.set_cursor_position(Position::new(line_0 as u32, col_0 as u32), window, cx);
                });
                self.validate_tab_json(tab_id, cx);
                self.flash(format!("Invalid JSON: {err}"));
            }
        }
        self.focus_active_editor(window, cx);
        cx.notify();
    }

    pub fn fold_active_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.active_tab() {
            tab.editor.update(cx, |s, cx| s.fold_all(cx));
            self.flash("Folded all regions");
        }
        self.focus_active_editor(window, cx);
        cx.notify();
    }

    pub fn unfold_active_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.active_tab() {
            tab.editor.update(cx, |s, cx| s.unfold_all(cx));
            self.flash("Unfolded all regions");
        }
        self.focus_active_editor(window, cx);
        cx.notify();
    }

    pub fn fold_active_level(&mut self, level: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.active_tab() {
            tab.editor.update(cx, |s, cx| s.fold_at_level(level, cx));
            self.flash(format!("Folded to level {level}"));
        }
        self.focus_active_editor(window, cx);
        cx.notify();
    }

    pub fn set_active_indent(
        &mut self,
        tab_size: usize,
        hard_tabs: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(tab) = self.active_tab_mut() {
            tab.indent = (tab_size, hard_tabs);
            tab.editor.update(cx, |s, cx| {
                s.set_tab_size(
                    TabSize {
                        tab_size,
                        hard_tabs,
                    },
                    cx,
                );
            });
            let label = if hard_tabs {
                format!("Indent: Tabs ({tab_size})")
            } else {
                format!("Indent: {tab_size} spaces")
            };
            self.flash(label);
        }
        self.focus_active_editor(window, cx);
        cx.notify();
    }

    pub fn convert_active_indent(&mut self, to_tabs: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        if tab.meta.decoded_lossy {
            self.flash("Read-only file — indent conversion blocked");
            self.focus_active_editor(window, cx);
            cx.notify();
            return;
        }
        let tab_id = tab.meta.id;
        let tab_size = tab.indent.0.max(1);
        let editor = tab.editor.clone();
        let current = editor.read(cx).value().to_string();
        let converted = zpad_core::convert_leading_indent(&current, tab_size, to_tabs);
        if converted != current {
            editor.update(cx, |s, cx| {
                s.set_tab_size(
                    TabSize {
                        tab_size,
                        hard_tabs: to_tabs,
                    },
                    cx,
                );
                s.replace_all(converted, window, cx);
            });
            self.on_editor_changed(tab_id, cx);
        } else {
            editor.update(cx, |s, cx| {
                s.set_tab_size(
                    TabSize {
                        tab_size,
                        hard_tabs: to_tabs,
                    },
                    cx,
                );
            });
        }
        if let Some(t) = self.active_tab_mut() {
            t.indent = (tab_size, to_tabs);
        }
        self.flash(if to_tabs {
            format!("Converted indentation to tabs ({tab_size})")
        } else {
            format!("Converted indentation to spaces ({tab_size})")
        });
        self.focus_active_editor(window, cx);
        cx.notify();
    }

    pub fn dispatch_editor_action(
        &mut self,
        action: Box<dyn Action>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus_active_editor(window, cx);
        window.dispatch_action(action, cx);
    }

    pub fn apply_editor_setting(&mut self, which: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let _ = self.settings_store.update(|s| match which {
            "wrap" => s.soft_wrap = !s.soft_wrap,
            "numbers" => s.line_numbers = !s.line_numbers,
            "whitespace" => s.show_whitespace = !s.show_whitespace,
            "spell_check" => s.spell_check = !s.spell_check,
            "title_bar" => s.show_title_bar = !s.show_title_bar,
            _ => {}
        });
        self.settings = self.settings_store.get();
        if which == "spell_check" {
            let enabled = self.settings.spell_check;
            let checker_opt: Option<Rc<dyn SpellChecker>> =
                enabled.then(|| Rc::new(self.spell_checker.clone()) as Rc<dyn SpellChecker>);
            for tab in &self.tabs {
                tab.editor.update(cx, |s, cx| {
                    s.set_spell_checker(checker_opt.clone(), cx);
                });
            }
            self.refresh_all_spell_check(cx);
            self.flash(if enabled {
                "Spell check: on"
            } else {
                "Spell check: off"
            });
        } else if which != "title_bar" {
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

    pub fn ui_scale_for(ui_font_size: f32) -> f32 {
        // 19.0 is the internal layout unit behind render.rs chrome metrics; keeping it
        // preserves the exact 22px UI visual proportions as the new default baseline.
        (ui_font_size / 19.0).clamp(0.5, 1.5)
    }

    pub fn ui_scale(&self) -> f32 {
        Self::ui_scale_for(self.settings.ui_font_size)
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
        let rem_size = 16.0 * self.ui_scale();
        Theme::update(cx, |theme| {
            theme.font_size = px(rem_size);
        });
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
        let font_size = self.settings.font_size;
        Theme::update(cx, |theme| {
            theme.mono_font_size = px(font_size);
        });
        self.flash(if reset {
            format!("Font size: {:.1}px · window reset", self.settings.font_size)
        } else {
            format!("Font size: {:.1}px", self.settings.font_size)
        });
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
            PaletteKind::GoToLine => "Line or line:col (e.g. 42 or 42:12)",
            PaletteKind::Outline => "Filter symbols and headings…",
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
                    ("goto_line", "editor: go to line", "jump to line or line:col", PaletteIcon::Lines, Some("ctrl-g")),
                    ("outline", "outline: go to symbol", "jump to heading function key or declaration", PaletteIcon::Lines, Some("ctrl-shift-o")),
                    ("json_format", "json: format (pretty print)", "validate and pretty-print json buffer", PaletteIcon::Language, None),
                    ("json_minify", "json: minify", "validate and compact json to one line", PaletteIcon::Language, None),
                    ("reopen_tab", "pane: reopen closed tab", "restore most recently closed tab", PaletteIcon::Recent, Some("ctrl-shift-t")),
                    ("pin", "pane: toggle pin tab", "pin or unpin active tab", PaletteIcon::Pin, Some("ctrl-.")),
                    ("rename", "note: rename and tags", "edit note title and tags", PaletteIcon::Rename, Some("f2")),
                    ("close", "pane: close active item", "close the active tab", PaletteIcon::Close, Some("ctrl-w")),
                    ("close_others", "pane: close other items", "keep only active tab open", PaletteIcon::Close, None),
                    ("close_all", "pane: close all items", "close all tabs including pinned", PaletteIcon::Close, Some("ctrl-shift-w")),
                    ("clear_content", "editor: clear content", "empty active tab buffer", PaletteIcon::Trash, Some("ctrl-q")),
                    ("copy_path", "file: copy path", "copy active file or note path", PaletteIcon::File, Some("ctrl-shift-c")),
                    ("delete", "note: move to trash bin", "3-day recoverable bin", PaletteIcon::Trash, Some("ctrl-shift-backspace")),
                    ("themes", "theme selector: toggle", "vercel dark vercel light one dark one light", PaletteIcon::Theme, None),
                    ("theme", "theme: cycle mode", "system dark light", PaletteIcon::Theme, None),
                    ("wrap", "editor: toggle soft wrap", "wrap long lines inside viewport", PaletteIcon::Wrap, Some("alt-z")),
                    ("numbers", "editor: toggle line numbers", "show or hide gutter", PaletteIcon::Lines, None),
                    ("whitespace", "editor: toggle invisibles", "show spaces and tab markers", PaletteIcon::Whitespace, None),
                    ("spell_check", "editor: toggle spell check", "underline misspelled words using os dictionary", PaletteIcon::SpellCheck, None),
                    ("select_next", "selection: select next occurrence", "add cursor at next match", PaletteIcon::Search, Some("ctrl-d")),
                    ("select_all_occ", "selection: select all occurrences", "add cursors at all matches", PaletteIcon::Search, Some("ctrl-shift-l")),
                    ("add_cursor_above", "editor: add cursor above", "add cursor on previous line", PaletteIcon::Lines, Some("ctrl-alt-up")),
                    ("add_cursor_below", "editor: add cursor below", "add cursor on next line", PaletteIcon::Lines, Some("ctrl-alt-down")),
                    ("toggle_comments", "editor: toggle line comment", "comment or uncomment selected lines", PaletteIcon::Rename, Some("ctrl-/")),
                    ("move_line_up", "editor: move line up", "move selected lines up", PaletteIcon::Lines, Some("alt-up")),
                    ("move_line_down", "editor: move line down", "move selected lines down", PaletteIcon::Lines, Some("alt-down")),
                    ("copy_line_up", "editor: duplicate line up", "copy selected lines above", PaletteIcon::Lines, Some("shift-alt-up")),
                    ("copy_line_down", "editor: duplicate line down", "copy selected lines below", PaletteIcon::Lines, Some("shift-alt-down")),
                    ("delete_line", "editor: delete line", "delete current or selected lines", PaletteIcon::Trash, Some("ctrl-shift-k")),
                    ("fold_all", "editor: fold all", "collapse all foldable regions", PaletteIcon::Lines, None),
                    ("unfold_all", "editor: unfold all", "expand all folded regions", PaletteIcon::Lines, None),
                    ("fold_l1", "editor: fold level 1", "collapse regions to level 1", PaletteIcon::Lines, None),
                    ("fold_l2", "editor: fold level 2", "collapse regions to level 2", PaletteIcon::Lines, None),
                    ("indent_2", "editor: indent with 2 spaces", "set active tab indent to 2 spaces", PaletteIcon::Whitespace, None),
                    ("indent_4", "editor: indent with 4 spaces", "set active tab indent to 4 spaces", PaletteIcon::Whitespace, None),
                    ("indent_tabs", "editor: indent with tabs", "set active tab to hard tabs", PaletteIcon::Whitespace, None),
                    ("conv_spaces", "editor: convert indentation to spaces", "convert leading tabs to spaces", PaletteIcon::Whitespace, None),
                    ("conv_tabs", "editor: convert indentation to tabs", "convert leading spaces to tabs", PaletteIcon::Whitespace, None),
                    ("title_bar", "view: toggle title bar", "show or hide top title bar", PaletteIcon::Lines, None),
                    ("lang", "language selector: toggle", "set syntax highlighting grammar", PaletteIcon::Language, None),
                    ("enc", "file: select encoding", "select file save encoding", PaletteIcon::Encoding, None),
                    ("eol", "file: select line ending", "lf crlf cr", PaletteIcon::Eol, None),
                    ("bin", "trash bin: open", "restore deleted notes", PaletteIcon::Trash, Some("ctrl-shift-d")),
                    ("recent", "recent files: open", "jump to a recently opened file", PaletteIcon::Recent, Some("ctrl-r")),
                    ("reload", "file: reload from disk", "discard local edits and re-read", PaletteIcon::Reload, None),
                    ("zoom_in", "editor: increase font size", "zoom in editor", PaletteIcon::ZoomIn, Some("ctrl-=")),
                    ("zoom_out", "editor: decrease font size", "zoom out editor", PaletteIcon::ZoomOut, Some("ctrl--")),
                    ("zoom_reset", "editor: reset font size & window", "restore default font size and window bounds", PaletteIcon::ZoomReset, Some("ctrl-0")),
                    ("ui_zoom_in", "view: increase ui size", "zoom in title bar tab bar status bar chrome", PaletteIcon::ZoomIn, Some("ctrl-shift-=")),
                    ("ui_zoom_out", "view: decrease ui size", "zoom out title bar tab bar status bar chrome", PaletteIcon::ZoomOut, Some("ctrl-shift--")),
                    ("ui_zoom_reset", "view: reset ui size", "restore default ui chrome size", PaletteIcon::ZoomReset, Some("ctrl-shift-0")),
                    ("check_updates", "app: check for updates", "check github releases for a newer version", PaletteIcon::Reload, None),
                    ("quit", "app: quit", "flush dirty files and exit", PaletteIcon::Quit, None),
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
            PaletteKind::Outline => {
                let Some(tab) = self.active_tab() else {
                    return Vec::new();
                };
                let lang = tab.meta.effective_language();
                let text = tab.editor.read(cx).value();
                let entries = zpad_core::extract_outline(text.as_ref(), lang);
                entries
                    .into_iter()
                    .filter_map(|e| {
                        let m = fuzzy_match(q, &format!("{} {}", e.label, e.kind))?;
                        Some(PaletteItem {
                            id: e.line.to_string(),
                            label: e.label,
                            subtitle: format!("Ln {}", e.line),
                            icon: PaletteIcon::Lines,
                            language: None,
                            shortcut: None,
                            badge: Some(e.kind.to_string()),
                            active: false,
                            score: m.score,
                        })
                    })
                    .collect()
            }
            PaletteKind::RenameMeta | PaletteKind::GoToLine => Vec::new(),
        };
        items.sort_by_key(|a| std::cmp::Reverse(a.score));
        items
    }

    fn confirm_palette_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette == Some(PaletteKind::GoToLine) {
            self.apply_go_to_line(window, cx);
            return;
        }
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
                    let active_id = self.active_tab_id;
                    if let Some(tab) = self.active_tab_mut() {
                        tab.meta.language = Some(lang);
                        tab.editor.update(cx, |s, cx| s.set_highlighter(kit_name, cx));
                        if !lang.supports_preview() {
                            tab.meta.view_mode = ViewMode::Raw;
                        }
                    }
                    if let Some(id) = active_id {
                        self.validate_tab_json(id, cx);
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
                    "goto_line" => self.open_palette(PaletteKind::GoToLine, window, cx),
                    "outline" => self.open_palette(PaletteKind::Outline, window, cx),
                    "json_format" => self.format_active_json(true, window, cx),
                    "json_minify" => self.format_active_json(false, window, cx),
                    "reopen_tab" => self.reopen_closed_tab(window, cx),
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
                    "close_all" => self.close_all_tabs(window, cx),
                    "clear_content" => self.clear_active_content(window, cx),
                    "copy_path" => {
                        if let Some(id) = self.active_tab_id {
                            self.copy_tab_path(id, cx);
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
                    "spell_check" => self.apply_editor_setting("spell_check", window, cx),
                    "select_next" => self.dispatch_editor_action(Box::new(SelectNextOccurrence), window, cx),
                    "select_all_occ" => self.dispatch_editor_action(Box::new(SelectAllOccurrences), window, cx),
                    "add_cursor_above" => self.dispatch_editor_action(Box::new(AddCursorAbove), window, cx),
                    "add_cursor_below" => self.dispatch_editor_action(Box::new(AddCursorBelow), window, cx),
                    "toggle_comments" => self.dispatch_editor_action(Box::new(ToggleComments), window, cx),
                    "move_line_up" => self.dispatch_editor_action(Box::new(MoveLineUp), window, cx),
                    "move_line_down" => self.dispatch_editor_action(Box::new(MoveLineDown), window, cx),
                    "copy_line_up" => self.dispatch_editor_action(Box::new(CopyLineUp), window, cx),
                    "copy_line_down" => self.dispatch_editor_action(Box::new(CopyLineDown), window, cx),
                    "delete_line" => self.dispatch_editor_action(Box::new(DeleteLine), window, cx),
                    "fold_all" => self.fold_active_all(window, cx),
                    "unfold_all" => self.unfold_active_all(window, cx),
                    "fold_l1" => self.fold_active_level(1, window, cx),
                    "fold_l2" => self.fold_active_level(2, window, cx),
                    "indent_2" => self.set_active_indent(2, false, window, cx),
                    "indent_4" => self.set_active_indent(4, false, window, cx),
                    "indent_tabs" => self.set_active_indent(self.settings.tab_size, true, window, cx),
                    "conv_spaces" => self.convert_active_indent(false, window, cx),
                    "conv_tabs" => self.convert_active_indent(true, window, cx),
                    "title_bar" => self.apply_editor_setting("title_bar", window, cx),
                    "lang" => self.open_palette(PaletteKind::Languages, window, cx),
                    "enc" => self.open_palette(PaletteKind::Encodings, window, cx),
                    "eol" => self.open_palette(PaletteKind::Eols, window, cx),
                    "bin" => self.open_palette(PaletteKind::Bin, window, cx),
                    "recent" => self.open_palette(PaletteKind::Recent, window, cx),
                    "reload" => self.reload_active_from_disk(window, cx),
                    "zoom_in" => self.adjust_zoom(1.0, false, cx),
                    "zoom_out" => self.adjust_zoom(-1.0, false, cx),
                    "zoom_reset" => {
                        self.adjust_zoom(0.0, true, cx);
                        self.reset_window_bounds(window);
                    }
                    "ui_zoom_in" => self.adjust_ui_zoom(1.0, false, cx),
                    "ui_zoom_out" => self.adjust_ui_zoom(-1.0, false, cx),
                    "ui_zoom_reset" => self.adjust_ui_zoom(0.0, true, cx),
                    "check_updates" => self.check_for_updates(true, cx),
                    "quit" => {
                        if self.request_quit(window, cx) {
                            cx.quit();
                        }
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
            PaletteKind::Outline => {
                if let Ok(line_1) = item_id.parse::<usize>() {
                    let line_0 = line_1.saturating_sub(1);
                    if let Some(tab) = self.active_tab_mut() {
                        tab.meta.view_mode = ViewMode::Raw;
                        tab.editor.update(cx, |s, cx| {
                            s.set_cursor_position(Position::new(line_0 as u32, 0), window, cx);
                        });
                    }
                    self.palette = None;
                    self.focus_active_editor(window, cx);
                    self.flash(format!("Jumped to line {line_1}"));
                    cx.notify();
                }
            }
            PaletteKind::RenameMeta | PaletteKind::GoToLine => {}
        }
    }
}
