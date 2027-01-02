use crate::actions::*;
use crate::icons::{self, file_icon_spec, zed_icon};
use crate::workspace::{PaletteIcon, PaletteKind, Workspace};
use crate::zed_theme::ZedTokens;
use gpui_kit::{
    Anchor, App, ClipboardItem, Context, Entity, ExternalPaths, FontWeight, HighlightStyle, Hsla,
    ImageSource, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    ParentElement, Render, Role, ScrollHandle, SharedString, SharedUri, StatefulInteractiveElement,
    StyleRefinement, Styled, TestSupportExt as _, WhiteSpace, Window, WindowControlArea,
    base::{
        Scrollbar,
        input::Rope,
        text::{
            CodeBlock, MarkdownExtensions, MarkdownNode, MarkdownParseContext, MarkdownPlugin,
            TextView, TextViewStyle, markdown_ast,
        },
    },
    component::{
        ActiveTheme as _, Icon, IconName, Side, Sizable as _,
        button::{Button, ButtonVariants as _},
        highlighter::{HighlightTheme, LanguageRegistry, SyntaxHighlighter},
        input::{Editor, GutterStyle, Input, LearnSpelling},
        menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem},
    },
    div, point, prelude::*, px, relative, rems, rgb, rgba, transparent_black,
};
use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use zpad_core::{LanguageId, TabId, ThemeMode, ThemePreset, ViewMode};

#[derive(Clone)]
struct TabDrag {
    index: usize,
    title: SharedString,
    is_file: bool,
    preset: ThemePreset,
}

struct TabDragPreview {
    title: SharedString,
    is_file: bool,
    preset: ThemePreset,
}

impl Render for TabDragPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = ZedTokens::for_preset(self.preset, cx.theme().is_dark());
        div()
            .px(px(12.0))
            .h(px(32.0))
            .rounded(px(4.0))
            .bg(tokens.elevated_surface_bg)
            .border_1()
            .border_color(tokens.border)
            .shadow_md()
            .flex()
            .items_center()
            .gap(px(6.5))
            .text_size(rems(1.0))
            .text_color(tokens.text)
            .child(zed_icon(icons::tab_icon(self.is_file), 17.0, tokens.icon_muted))
            .child(div().child(self.title.clone()))
    }
}

fn palette_icon_svg(icon: PaletteIcon) -> &'static [u8] {
    match icon {
        PaletteIcon::Note => icons::FILE_NOTE,
        PaletteIcon::File => icons::FILE_GENERIC,
        PaletteIcon::Plus => icons::PLUS,
        PaletteIcon::FolderOpen => icons::FOLDER_OPEN,
        PaletteIcon::Save => icons::SAVE,
        PaletteIcon::SaveAs => icons::COPY,
        PaletteIcon::Preview => icons::EYE,
        PaletteIcon::Search => icons::SEARCH,
        PaletteIcon::Pin => icons::PIN,
        PaletteIcon::Rename => icons::EDIT,
        PaletteIcon::Close => icons::CLOSE,
        PaletteIcon::Trash => icons::TRASH,
        PaletteIcon::Theme => icons::SUN,
        PaletteIcon::Wrap => icons::WRAP_TEXT,
        PaletteIcon::Lines => icons::HASH,
        PaletteIcon::Whitespace => icons::WHITESPACE,
        PaletteIcon::SpellCheck => icons::SPELL_CHECK,
        PaletteIcon::Language => icons::FILE_CODE,
        PaletteIcon::Encoding => icons::INFO,
        PaletteIcon::Eol => icons::REFRESH,
        PaletteIcon::Recent => icons::FOLDER,
        PaletteIcon::Reload => icons::REFRESH,
        PaletteIcon::ZoomIn => icons::PLUS,
        PaletteIcon::ZoomOut => icons::MINUS,
        PaletteIcon::ZoomReset => icons::HASH,
        PaletteIcon::Quit => icons::QUIT,
        PaletteIcon::Check => icons::CHECK,
    }
}

#[derive(Clone, Copy)]
struct PreviewPalette {
    canvas_bg: Hsla,
    code_bg: Hsla,
    inline_code_bg: Hsla,
    border: Hsla,
    text: Hsla,
    muted: Hsla,
    marker: Hsla,
    link: Hsla,
    link_hover: Hsla,
    table_head_bg: Hsla,
    table_hover: Hsla,
    action_hover: Hsla,
    selection: Hsla,
    is_dark: bool,
}

impl PreviewPalette {
    fn for_theme(preset: ThemePreset, tokens: ZedTokens, selection: Hsla) -> Self {
        match (preset, tokens.is_dark) {
            // Live Vercel blog dark: pure #000000 canvas, #0a0a0a code surfaces, monochrome links.
            (ThemePreset::Vercel, true) => Self {
                canvas_bg: rgb(0x000000).into(),
                code_bg: rgb(0x0a0a0a).into(),
                inline_code_bg: rgb(0x0a0a0a).into(),
                border: rgb(0x2e2e2e).into(),
                text: rgb(0xededed).into(),
                muted: rgb(0xa1a1a1).into(),
                marker: rgb(0x878787).into(),
                link: rgb(0xededed).into(),
                link_hover: rgb(0xa1a1a1).into(),
                table_head_bg: rgb(0x000000).into(),
                table_hover: rgb(0x111111).into(),
                action_hover: rgb(0x1a1a1a).into(),
                selection,
                is_dark: true,
            },
            // Live Vercel blog light: #ffffff canvas & code body, #fafafa table head, #eaeaea rules.
            (ThemePreset::Vercel, false) => Self {
                canvas_bg: rgb(0xffffff).into(),
                code_bg: rgb(0xffffff).into(),
                inline_code_bg: rgb(0xffffff).into(),
                border: rgb(0xeaeaea).into(),
                text: rgb(0x171717).into(),
                muted: rgb(0x4d4d4d).into(),
                marker: rgb(0x8f8f8f).into(),
                link: rgb(0x171717).into(),
                link_hover: rgb(0x4d4d4d).into(),
                table_head_bg: rgb(0xfafafa).into(),
                table_hover: rgb(0xfafafa).into(),
                action_hover: rgb(0xf2f2f2).into(),
                selection,
                is_dark: false,
            },
            _ => Self {
                canvas_bg: tokens.editor_bg,
                code_bg: tokens.code_block_bg,
                inline_code_bg: tokens.inline_code_bg,
                border: tokens.border_variant,
                text: tokens.text,
                muted: tokens.text_muted,
                marker: tokens.text_placeholder,
                link: tokens.text,
                link_hover: tokens.text_muted,
                table_head_bg: tokens.elevated_surface_bg,
                table_hover: tokens.element_hover,
                action_hover: tokens.element_hover,
                selection,
                is_dark: tokens.is_dark,
            },
        }
    }
}

fn percent_decode_uri(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| input.to_string())
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn strip_query_and_fragment(raw: &str) -> &str {
    let no_frag = raw.split('#').next().unwrap_or(raw);
    no_frag.split('?').next().unwrap_or(no_frag)
}

fn resolve_markdown_image_path(base_dir: Option<&Path>, raw_uri: &str) -> Option<PathBuf> {
    let trimmed = raw_uri.trim();
    if trimmed.is_empty()
        || trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("data:")
    {
        return None;
    }

    if let Some(rest) = trimmed.strip_prefix("file://") {
        let cleaned = strip_query_and_fragment(rest);
        let decoded = percent_decode_uri(cleaned);
        let path_str = if cfg!(windows) {
            let bytes = decoded.as_bytes();
            if bytes.len() >= 3 && bytes[0] == b'/' && bytes[2] == b':' {
                &decoded[1..]
            } else {
                &decoded
            }
        } else {
            &decoded
        };
        let candidate = PathBuf::from(path_str);
        return candidate.is_file().then_some(candidate);
    }

    let cleaned = strip_query_and_fragment(trimmed);
    let decoded = percent_decode_uri(cleaned);
    let path = Path::new(&decoded);
    let candidate = if path.is_absolute() {
        path.to_path_buf()
    } else {
        base_dir?.join(path)
    };
    candidate.is_file().then_some(candidate)
}

fn resolve_markdown_image(base_dir: Option<&Path>, uri: &SharedUri) -> ImageSource {
    if let Some(path) = resolve_markdown_image_path(base_dir, uri.as_ref()) {
        ImageSource::from(path)
    } else {
        uri.clone().into()
    }
}

const FRONTMATTER_NODE_NAME: &str = "frontmatter";

#[derive(Debug, Clone, PartialEq)]
struct FrontmatterEntry {
    key: SharedString,
    value: SharedString,
}

#[derive(Debug, Clone, PartialEq)]
struct FrontmatterTable {
    entries: Vec<FrontmatterEntry>,
}

impl FrontmatterTable {
    fn plain_text(&self) -> String {
        self.entries
            .iter()
            .map(|entry| format!("{}: {}", entry.key, entry.value))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// Renders top-level YAML frontmatter as a GitHub-style bordered key/value table
/// styled with the active preview palette. Unsupported/nested YAML returns `None`
/// so TextView falls back cleanly to a fenced YAML code block.
struct FrontmatterTablePlugin {
    palette: PreviewPalette,
    scale: f32,
    ui_font: SharedString,
}

impl MarkdownPlugin for FrontmatterTablePlugin {
    fn is_block(&self) -> bool {
        true
    }

    fn name(&self) -> &str {
        FRONTMATTER_NODE_NAME
    }

    fn parse(
        &self,
        node: &markdown_ast::Node,
        cx: &MarkdownParseContext<'_>,
    ) -> Option<MarkdownNode> {
        let markdown_ast::Node::Yaml(yaml) = node else {
            return None;
        };
        let table = parse_frontmatter_entries(&yaml.value)?;
        let text = table.plain_text();
        Some(
            MarkdownNode::new(FRONTMATTER_NODE_NAME, table)
                .text(text)
                .markdown(cx.node_source(node).unwrap_or(yaml.value.as_str())),
        )
    }

    fn render(&self, node: &MarkdownNode, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let Some(table) = node.data::<FrontmatterTable>() else {
            return div().into_any_element();
        };
        let palette = self.palette;
        let u = self.scale;
        let ui_font = self.ui_font.clone();
        let row_count = table.entries.len();

        div()
            .w_full()
            .border_1()
            .border_color(palette.border)
            .rounded(px(8.0))
            .overflow_hidden()
            .font_family(ui_font)
            .text_size(px(14.5 * u))
            .line_height(relative(1.45))
            .text_color(palette.text)
            .children(table.entries.iter().enumerate().map(|(ix, entry)| {
                let is_last = ix + 1 == row_count;
                div()
                    .w_full()
                    .flex()
                    .items_stretch()
                    .when(!is_last, |this| {
                        this.border_b_1().border_color(palette.border)
                    })
                    .child(
                        div()
                            .w(relative(0.32))
                            .min_w(px(120.0 * u))
                            .max_w(px(240.0 * u))
                            .flex_none()
                            .bg(palette.table_head_bg)
                            .border_r_1()
                            .border_color(palette.border)
                            .px(px(16.0 * u))
                            .py(px(11.0 * u))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_center()
                            .font_weight(FontWeight::MEDIUM)
                            .child(entry.key.clone()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .px(px(16.0 * u))
                            .py(px(11.0 * u))
                            .flex()
                            .items_center()
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .whitespace_normal()
                                    .child(entry.value.clone()),
                            ),
                    )
            }))
            .into_any_element()
    }
}

fn unquote_yaml_scalar(raw: &str) -> Option<String> {
    if let Some(inner) = raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                match chars.next()? {
                    '\\' => out.push('\\'),
                    '"' => out.push('"'),
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    _ => return None,
                }
            } else {
                out.push(ch);
            }
        }
        return Some(out);
    }
    if let Some(inner) = raw.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        return Some(inner.replace("''", "'"));
    }
    None
}

fn parse_frontmatter_entries(value: &str) -> Option<FrontmatterTable> {
    #[derive(Clone, Copy)]
    enum ScalarStyle {
        Plain,
        Folded,
        Literal,
        Empty,
    }

    struct Entry {
        key: String,
        value: String,
        style: ScalarStyle,
        indent: Option<usize>,
        lines: usize,
    }

    fn push_continuation(entry: &mut Entry, line: &str) -> Option<()> {
        let line = if line.is_empty() {
            ""
        } else {
            let indent = line.bytes().take_while(|byte| *byte == b' ').count();
            if indent == line.len() && entry.indent.is_none() {
                return None;
            }
            let required = *entry.indent.get_or_insert(indent);
            if required == 0 || (indent < required && indent != line.len()) {
                return None;
            }
            &line[required.min(line.len())..]
        };
        match entry.style {
            ScalarStyle::Folded => {
                if line.starts_with([' ', '\t']) {
                    return None;
                }
                if line.is_empty() {
                    entry.value.push('\n');
                    entry.lines += 1;
                    return Some(());
                }
                if !entry.value.is_empty() && !entry.value.ends_with('\n') {
                    entry.value.push(' ');
                }
            }
            ScalarStyle::Literal => {
                if entry.lines > 0 {
                    entry.value.push('\n');
                }
            }
            ScalarStyle::Plain | ScalarStyle::Empty => return None,
        }
        entry.value.push_str(line);
        entry.lines += 1;
        Some(())
    }

    fn is_plain_key(key: &str) -> bool {
        !key.is_empty()
            && key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    }

    let mut entries = Vec::new();
    let mut current: Option<Entry> = None;

    for line in value.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if current
                .as_ref()
                .is_some_and(|e| matches!(e.style, ScalarStyle::Folded | ScalarStyle::Literal))
            {
                push_continuation(current.as_mut()?, line)?;
            }
            continue;
        }

        let is_top_level = !line.starts_with([' ', '\t']);
        if trimmed.starts_with('#') && is_top_level {
            continue;
        }

        if is_top_level {
            let (key, raw_value) = line.split_once(':')?;
            if !raw_value.is_empty() && !raw_value.starts_with([' ', '\t']) {
                return None;
            }
            let key = key.trim();
            if !is_plain_key(key) {
                return None;
            }
            if let Some(entry) = current.take() {
                entries.push(entry);
            }

            let raw_value = raw_value.trim();
            let (val, style) = match raw_value {
                ">-" | ">" => (String::new(), ScalarStyle::Folded),
                "|-" | "|" => (String::new(), ScalarStyle::Literal),
                "" => (String::new(), ScalarStyle::Empty),
                _ if raw_value.starts_with('"') || raw_value.starts_with('\'') => {
                    (unquote_yaml_scalar(raw_value)?, ScalarStyle::Plain)
                }
                _ if raw_value.starts_with('[') && raw_value.ends_with(']') => {
                    let inner = raw_value[1..raw_value.len() - 1].trim();
                    if inner.contains(['[', ']', '{', '}']) {
                        return None;
                    }
                    let joined = inner
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(|item| {
                            if item.starts_with('"') || item.starts_with('\'') {
                                unquote_yaml_scalar(item).unwrap_or_else(|| item.to_string())
                            } else {
                                item.to_string()
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    (joined, ScalarStyle::Plain)
                }
                _ => {
                    if raw_value
                        .starts_with(['{', '}', '&', '*', '!', '|', '>', '#', '%', '@', '`', ']'])
                        || ["- ", "? ", ": ", "-\t", "?\t", ":\t"]
                            .iter()
                            .any(|prefix| raw_value.starts_with(prefix))
                        || raw_value.ends_with(':')
                        || [" #", "\t#", ": ", ":\t"]
                            .iter()
                            .any(|pat| raw_value.contains(pat))
                    {
                        return None;
                    }
                    (raw_value.to_string(), ScalarStyle::Plain)
                }
            };
            current = Some(Entry {
                key: key.to_string(),
                value: val,
                style,
                indent: None,
                lines: 0,
            });
        } else if current
            .as_ref()
            .is_some_and(|e| matches!(e.style, ScalarStyle::Folded | ScalarStyle::Literal))
        {
            push_continuation(current.as_mut()?, line)?;
        } else {
            return None;
        }
    }

    if let Some(entry) = current {
        entries.push(entry);
    }
    if entries.is_empty() {
        return None;
    }

    Some(FrontmatterTable {
        entries: entries
            .into_iter()
            .map(|entry| FrontmatterEntry {
                key: entry.key.into(),
                value: if matches!(entry.style, ScalarStyle::Folded | ScalarStyle::Literal) {
                    entry.value.trim_end_matches('\n').to_owned().into()
                } else {
                    entry.value.into()
                },
            })
            .collect(),
    })
}

const CODE_BLOCK_NODE_NAME: &str = "zpad-code-block";

#[derive(Debug, Clone, PartialEq)]
struct CodeBlockData {
    lang: Option<SharedString>,
    code: SharedString,
    fenced: SharedString,
}

fn wrap_in_fence(code: &str) -> String {
    let mut max_run = 0usize;
    let mut cur = 0usize;
    for b in code.bytes() {
        if b == b'`' {
            cur += 1;
            max_run = max_run.max(cur);
        } else {
            cur = 0;
        }
    }
    let fence = "`".repeat(max_run.max(2) + 1);
    if code.ends_with('\n') {
        format!("{fence}\n{code}{fence}")
    } else {
        format!("{fence}\n{code}\n{fence}")
    }
}

fn code_block_element_key(node: &MarkdownNode, data: &CodeBlockData) -> u64 {
    let mut h = DefaultHasher::new();
    node.source_range().hash(&mut h);
    data.lang.hash(&mut h);
    data.code.hash(&mut h);
    h.finish()
}

type SharedCodeHighlighter =
    dyn Fn(&CodeBlock) -> Vec<(Range<usize>, HighlightStyle)> + Send + Sync;

/// Returns a stable `Arc` highlighter per `(lang, theme)` so `gpui-base` keeps its
/// own highlight cache across frames. Uses `Weak<HighlightTheme>` to avoid both
/// retain cycles and raw-pointer address reuse after a theme is dropped.
fn shared_code_block_highlighter(
    lang: &SharedString,
    theme: &Arc<HighlightTheme>,
) -> Arc<SharedCodeHighlighter> {
    struct Entry {
        theme: Weak<HighlightTheme>,
        lang: SharedString,
        highlighter: Arc<SharedCodeHighlighter>,
    }

    const MAX_ENTRIES: usize = 32;
    thread_local! {
        static CACHE: RefCell<Vec<Entry>> = const { RefCell::new(Vec::new()) };
        static HIGHLIGHTERS: RefCell<HashMap<SharedString, SyntaxHighlighter>> =
            RefCell::new(HashMap::new());
    }

    let weak_theme = Arc::downgrade(theme);
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        cache.retain(|entry| entry.theme.strong_count() > 0);
        if let Some(hit) = cache
            .iter()
            .find(|entry| entry.lang == *lang && Weak::ptr_eq(&entry.theme, &weak_theme))
        {
            return hit.highlighter.clone();
        }
        if cache.len() >= MAX_ENTRIES {
            cache.remove(0);
        }

        let hl_lang = lang.clone();
        let hl_theme = weak_theme.clone();
        let highlighter: Arc<SharedCodeHighlighter> = Arc::new(move |block: &CodeBlock| {
            let Some(theme) = hl_theme.upgrade() else {
                return Vec::new();
            };
            let code = block.code();
            HIGHLIGHTERS.with(|map| {
                let mut map = map.borrow_mut();
                let sh = map
                    .entry(hl_lang.clone())
                    .or_insert_with(|| SyntaxHighlighter::new(hl_lang.as_ref()));
                if let Some(cfg) = LanguageRegistry::singleton().language(hl_lang.as_ref())
                    && sh.language() != &cfg.name
                {
                    *sh = SyntaxHighlighter::new(hl_lang.as_ref());
                }
                let rope = Rope::from_str(code.as_ref());
                sh.update(None, &rope, None);
                sh.styles(&(0..code.len()), theme.as_ref())
            })
        });
        cache.push(Entry {
            theme: weak_theme,
            lang: lang.clone(),
            highlighter: highlighter.clone(),
        });
        highlighter
    })
}

fn copy_code_block(code: &SharedString, ws: &Entity<Workspace>, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(code.to_string()));
    ws.update(cx, |ws, cx| {
        ws.flash("Copied code block");
        cx.notify();
    });
}

/// Renders fenced code blocks without `gpui-base`'s opaque corner action background,
/// enabling full-block hover to reveal the copy button, clean transparent language
/// labels, and Alt+Click anywhere on the block to copy.
struct CodeBlockPlugin {
    palette: PreviewPalette,
    scale: f32,
    ui_font: SharedString,
    mono_font: SharedString,
    highlight_theme: Arc<HighlightTheme>,
    workspace: Entity<Workspace>,
}

impl MarkdownPlugin for CodeBlockPlugin {
    fn is_block(&self) -> bool {
        true
    }

    fn name(&self) -> &str {
        CODE_BLOCK_NODE_NAME
    }

    fn parse(
        &self,
        node: &markdown_ast::Node,
        cx: &MarkdownParseContext<'_>,
    ) -> Option<MarkdownNode> {
        let markdown_ast::Node::Code(raw) = node else {
            return None;
        };
        let lang = raw
            .lang
            .as_deref()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(|l| SharedString::from(l.to_string()));
        let code = SharedString::from(raw.value.clone());
        let fenced = SharedString::from(wrap_in_fence(&raw.value));
        let data = CodeBlockData { lang, code, fenced };
        let markdown_src = cx.node_source(node).unwrap_or(raw.value.as_str());
        Some(
            MarkdownNode::new(CODE_BLOCK_NODE_NAME, data)
                .text(raw.value.clone())
                .markdown(markdown_src),
        )
    }

    fn render(&self, node: &MarkdownNode, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let Some(data) = node.data::<CodeBlockData>() else {
            return div().into_any_element();
        };

        let key = code_block_element_key(node, data);
        let grp = SharedString::from(format!("cb-grp-{key}"));
        let palette = self.palette;
        let u = self.scale;
        let ui_font = self.ui_font.clone();
        let mono_font = self.mono_font.clone();
        let highlight_theme = self.highlight_theme.clone();
        let code_for_alt = data.code.clone();
        let code_for_btn = data.code.clone();
        let ws_for_alt = self.workspace.clone();
        let ws_for_btn = self.workspace.clone();
        let lang = data.lang.clone();
        let lang_for_hl = lang.clone();

        let mut inner_code_style = StyleRefinement::default()
            .bg(transparent_black())
            .border_0()
            .rounded(px(0.0))
            .px(px(16.0 * u))
            .py(px(14.0 * u))
            .font_family(mono_font.clone())
            .text_size(px(14.0 * u))
            .line_height(relative(1.6));
        inner_code_style.overflow.x = Some(gpui_kit::Overflow::Scroll);
        inner_code_style.text.white_space = Some(WhiteSpace::Nowrap);

        let inner_tv_style = TextViewStyle::default()
            .with_foreground(palette.text)
            .with_muted_foreground(palette.muted)
            .with_selection(palette.selection)
            .with_code_background(transparent_black())
            .with_border(transparent_black())
            .with_code_block(inner_code_style)
            .with_dark(palette.is_dark);

        let mut inner_tv = TextView::markdown(("cb-inner", key), data.fenced.clone())
            .w_full()
            .font_family(mono_font)
            .text_size(px(14.0 * u))
            .line_height(relative(1.6))
            .text_color(palette.text)
            .selectable(true)
            .scrollable(false)
            .style(inner_tv_style);

        if let Some(hl_lang) = lang_for_hl {
            inner_tv = inner_tv.shared_code_block_highlighter(shared_code_block_highlighter(
                &hl_lang,
                &highlight_theme,
            ));
        }

        div()
            .id(("cb-outer", key))
            .group(grp.clone())
            .relative()
            .w_full()
            .min_w_0()
            .bg(palette.code_bg)
            .border_1()
            .border_color(palette.border)
            .rounded(px(8.0))
            .overflow_hidden()
            .capture_any_mouse_down(move |ev: &MouseDownEvent, _window, cx| {
                if ev.button == MouseButton::Left && ev.modifiers.alt {
                    cx.stop_propagation();
                    copy_code_block(&code_for_alt, &ws_for_alt, cx);
                }
            })
            .child(inner_tv)
            .child(
                div()
                    .absolute()
                    .top(px(8.0 * u))
                    .right(px(8.0 * u))
                    .h(px(26.0 * u))
                    .flex()
                    .items_center()
                    .justify_end()
                    .when_some(lang, |this, label| {
                        this.child(
                            div()
                                .px(px(6.0 * u))
                                .font_family(ui_font)
                                .text_size(px(11.5 * u))
                                .line_height(relative(1.2))
                                .text_color(palette.muted)
                                .opacity(0.65)
                                .group_hover(grp.clone(), |st| st.opacity(0.0))
                                .child(label),
                        )
                    })
                    .child(
                        div()
                            .id(("copy-code", key))
                            .absolute()
                            .right_0()
                            .top_0()
                            .size(px(26.0 * u))
                            .rounded(px(6.0))
                            .border_1()
                            .border_color(palette.border)
                            .bg(palette.code_bg)
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .opacity(0.0)
                            .group_hover(grp, |st| st.opacity(1.0))
                            .hover(move |st| st.bg(palette.action_hover))
                            .on_click(move |_, _, cx| {
                                cx.stop_propagation();
                                copy_code_block(&code_for_btn, &ws_for_btn, cx);
                            })
                            .child(zed_icon(icons::COPY, 13.0 * u, palette.muted)),
                    ),
            )
            .into_any_element()
    }
}

fn format_number_commas(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

#[allow(clippy::too_many_arguments)]
fn icon_btn(
    id: &'static str,
    svg: &'static [u8],
    size_px: f32,
    btn_px: f32,
    active: bool,
    wash_when_active: bool,
    tokens: ZedTokens,
    tooltip: &'static str,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let icon_color = if active {
        tokens.icon_accent
    } else {
        tokens.icon_muted
    };
    let hover_fg = tokens.icon;
    let hover_bg = tokens.ghost_hover;
    let active_bg = tokens.accent_wash;
    div()
        .id(id)
        .w(px(btn_px))
        .h(px(btn_px))
        .flex_shrink_0()
        .rounded(px(5.0))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when(active && wash_when_active, |el| el.bg(active_bg))
        .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
        .tooltip(move |window, cx| {
            gpui_kit::component::tooltip::Tooltip::new(tooltip).build(window, cx)
        })
        .child(zed_icon(svg, size_px, icon_color))
}

fn current_markdown_heading(text: &str, cursor_line: usize) -> Option<String> {
    let mut heading = None;
    for (ix, line) in text.lines().enumerate() {
        if ix > cursor_line {
            break;
        }
        let t = line.trim();
        if t.starts_with('#') && t.chars().find(|c| *c != '#') == Some(' ') {
            heading = Some(t.to_string());
        }
    }
    heading
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let tokens = ZedTokens::for_preset(self.settings.theme_preset, theme.is_dark());
        let win_w = f32::from(window.bounds().size.width);
        let s = self.ui_scale();
        let ui_font = SharedString::from(self.settings.ui_font_family.clone());

        let root = div()
            .id("zpad-root")
            .track_focus(&self.focus_handle)
            .key_context("ZPad")
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(tokens.editor_bg)
            .text_color(tokens.text)
            .font_family(ui_font)
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                let mut opened_any = false;
                for p in paths.paths() {
                    if p.is_file() {
                        this.open_file_path(p.clone(), window, cx);
                        opened_any = true;
                    }
                }
                if !opened_any && !paths.paths().is_empty() {
                    this.flash("Only files can be opened");
                    cx.notify();
                }
            }));

        let root = bind_actions(root, cx);

        let show_title_bar = self.settings.show_title_bar;
        let title_bar = show_title_bar
            .then(|| self.render_title_bar(win_w, s, tokens, window, cx));
        let tab_bar = self.render_tab_bar(win_w, s, !show_title_bar, tokens, window, cx);
        let toolbar = self.render_toolbar(win_w, s, tokens, cx);
        let find_bar = self.render_find_bar(s, tokens, cx);
        let banner = self.render_banners(s, tokens, cx);
        let update_banner = self.render_update_banner(s, tokens, cx);
        let main_area = self.render_main_area(win_w, tokens, window, cx);
        let status_bar = self.render_status_bar(win_w, s, tokens, cx);
        let overlay = self
            .render_close_confirm_overlay(s, tokens, cx)
            .or_else(|| self.render_palette_overlay(s, tokens, cx));

        root.when_some(title_bar, |el, tb| el.child(tb))
            .child(tab_bar)
            .when_some(toolbar, |el, tb| el.child(tb))
            .when_some(find_bar, |el, fb| el.child(fb))
            .when_some(update_banner, |el, b| el.child(b))
            .when_some(banner, |el, b| el.child(b))
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .overflow_hidden()
                    .bg(tokens.editor_bg)
                    .child(main_area),
            )
            .child(status_bar)
            .when_some(overlay, |el, o| el.child(o))
    }
}

#[allow(clippy::too_many_arguments)]
fn build_app_menu_from_state(
    mut menu: PopupMenu,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
    s: f32,
    active_theme: ThemeMode,
    active_preset: ThemePreset,
    show_title_bar: bool,
    soft_wrap: bool,
    line_numbers: bool,
    show_whitespace: bool,
    spell_check: bool,
    can_preview: bool,
    is_preview: bool,
    is_pinned: bool,
    is_file: bool,
    has_tab: bool,
    workspace_entity: gpui_kit::Entity<Workspace>,
) -> PopupMenu {
    let ws_vd = workspace_entity.clone();
    let ws_vl = workspace_entity.clone();
    let ws_od = workspace_entity.clone();
    let ws_ol = workspace_entity.clone();
    let ws_sys = workspace_entity;

    menu = menu
        .min_w(px(230.0 * s))
        .item(PopupMenuItem::new("New Note").action(Box::new(NewNote)))
        .item(PopupMenuItem::new("Open File…").action(Box::new(OpenFile)))
        .item(
            PopupMenuItem::new("Save")
                .disabled(!has_tab)
                .action(Box::new(SaveFile)),
        )
        .item(
            PopupMenuItem::new("Save As…")
                .disabled(!has_tab)
                .action(Box::new(SaveFileAs)),
        )
        .separator()
        .item(
            PopupMenuItem::new("Command Palette…")
                .action(Box::new(ToggleCommandPalette)),
        )
        .submenu("Go", window, cx, move |sub, _, _| {
            sub.min_w(px(220.0 * s))
                .item(
                    PopupMenuItem::new("Notes & Open Files…")
                        .action(Box::new(ToggleNotesPalette)),
                )
                .item(
                    PopupMenuItem::new("Recent Files…")
                        .action(Box::new(ToggleRecentPalette)),
                )
                .item(
                    PopupMenuItem::new("Trash Bin…")
                        .action(Box::new(ToggleBinPalette)),
                )
        })
        .submenu("View", window, cx, move |sub, _, _| {
            sub.min_w(px(220.0 * s))
                .check_side(Side::Right)
                .item(
                    PopupMenuItem::new(if is_preview {
                        "Raw Editor"
                    } else {
                        "Markdown Preview"
                    })
                    .disabled(!can_preview)
                    .action(Box::new(TogglePreview)),
                )
                .separator()
                .item(
                    PopupMenuItem::new("Title Bar")
                        .checked(show_title_bar)
                        .action(Box::new(ToggleTitleBar)),
                )
                .item(
                    PopupMenuItem::new("Soft Wrap")
                        .checked(soft_wrap)
                        .action(Box::new(ToggleSoftWrap)),
                )
                .item(
                    PopupMenuItem::new("Line Numbers")
                        .checked(line_numbers)
                        .action(Box::new(ToggleLineNumbers)),
                )
                .item(
                    PopupMenuItem::new("Show Invisibles")
                        .checked(show_whitespace)
                        .action(Box::new(ToggleWhitespace)),
                )
                .item(
                    PopupMenuItem::new("Spell Check")
                        .checked(spell_check)
                        .action(Box::new(ToggleSpellCheck)),
                )
                .separator()
                .item(PopupMenuItem::new("Zoom In").action(Box::new(ZoomIn)))
                .item(PopupMenuItem::new("Zoom Out").action(Box::new(ZoomOut)))
                .item(PopupMenuItem::new("Reset Zoom & Window").action(Box::new(ZoomReset)))
                .separator()
                .item(PopupMenuItem::new("Increase UI Size").action(Box::new(UiZoomIn)))
                .item(PopupMenuItem::new("Decrease UI Size").action(Box::new(UiZoomOut)))
                .item(PopupMenuItem::new("Reset UI Size").action(Box::new(UiZoomReset)))
        })
        .submenu("Note", window, cx, move |sub, _, _| {
            let mut m = sub
                .min_w(px(200.0 * s))
                .item(
                    PopupMenuItem::new("Rename & Tags…")
                        .disabled(!has_tab)
                        .action(Box::new(ToggleRenameModal)),
                )
                .item(
                    PopupMenuItem::new(if is_pinned { "Unpin Tab" } else { "Pin Tab" })
                        .disabled(!has_tab)
                        .action(Box::new(TogglePinTab)),
                );
            if has_tab && !is_file {
                m = m.separator().item(
                    PopupMenuItem::new("Move to Trash Bin")
                        .danger()
                        .action(Box::new(DeleteNoteToBin)),
                );
            }
            m
        })
        .submenu("Theme", window, cx, move |sub, _, _| {
            let e1 = ws_vd.clone();
            let e2 = ws_vl.clone();
            let e3 = ws_od.clone();
            let e4 = ws_ol.clone();
            let e5 = ws_sys.clone();
            sub.min_w(px(200.0 * s))
                .check_side(Side::Right)
                .item(
                    PopupMenuItem::new("Vercel Dark")
                        .checked(active_preset == ThemePreset::Vercel && active_theme == ThemeMode::Dark)
                        .on_click(move |_, window, cx| {
                            e1.update(cx, |ws, cx| {
                                ws.set_theme_preset_and_mode(ThemePreset::Vercel, ThemeMode::Dark, window, cx)
                            });
                        }),
                )
                .item(
                    PopupMenuItem::new("Vercel Light")
                        .checked(active_preset == ThemePreset::Vercel && active_theme == ThemeMode::Light)
                        .on_click(move |_, window, cx| {
                            e2.update(cx, |ws, cx| {
                                ws.set_theme_preset_and_mode(ThemePreset::Vercel, ThemeMode::Light, window, cx)
                            });
                        }),
                )
                .separator()
                .item(
                    PopupMenuItem::new("One Dark")
                        .checked(active_preset == ThemePreset::ZedOne && active_theme == ThemeMode::Dark)
                        .on_click(move |_, window, cx| {
                            e3.update(cx, |ws, cx| {
                                ws.set_theme_preset_and_mode(ThemePreset::ZedOne, ThemeMode::Dark, window, cx)
                            });
                        }),
                )
                .item(
                    PopupMenuItem::new("One Light")
                        .checked(active_preset == ThemePreset::ZedOne && active_theme == ThemeMode::Light)
                        .on_click(move |_, window, cx| {
                            e4.update(cx, |ws, cx| {
                                ws.set_theme_preset_and_mode(ThemePreset::ZedOne, ThemeMode::Light, window, cx)
                            });
                        }),
                )
                .separator()
                .item(
                    PopupMenuItem::new("Follow System")
                        .checked(active_theme == ThemeMode::System)
                        .on_click(move |_, window, cx| {
                            e5.update(cx, |ws, cx| {
                                ws.set_theme_mode(ThemeMode::System, window, cx)
                            });
                        }),
                )
                .item(
                    PopupMenuItem::new("Theme Selector…")
                        .action(Box::new(ToggleThemePicker)),
                )
        })
        .separator()
        .item(
            PopupMenuItem::new("Quit Z Pad")
                .danger()
                .action(Box::new(Quit)),
        );
    menu
}

fn bind_actions<E: InteractiveElement>(el: E, cx: &mut Context<Workspace>) -> E {
    el.on_action(cx.listener(|this, _: &NewNote, window, cx| this.new_note(window, cx)))
        .on_action(cx.listener(|this, _: &OpenFile, window, cx| this.open_file_dialog(window, cx)))
        .on_action(cx.listener(|this, _: &SaveFile, window, cx| this.save_active(window, cx)))
        .on_action(cx.listener(|this, _: &SaveFileAs, window, cx| this.save_active_as(window, cx)))
        .on_action(cx.listener(|this, _: &CloseTab, window, cx| {
            if let Some(id) = this.active_tab_id {
                this.close_tab(id, window, cx);
            }
        }))
        .on_action(cx.listener(|this, _: &ReopenClosedTab, window, cx| {
            this.reopen_closed_tab(window, cx);
        }))
        .on_action(cx.listener(|this, _: &GoToLine, window, cx| {
            this.open_palette(PaletteKind::GoToLine, window, cx);
        }))
        .on_action(cx.listener(|this, _: &CloseOtherTabs, window, cx| {
            if let Some(id) = this.active_tab_id {
                this.close_other_tabs_except(id, window, cx);
            }
        }))
        .on_action(cx.listener(|this, _: &CloseAllTabs, window, cx| {
            this.close_all_tabs(window, cx);
        }))
        .on_action(cx.listener(|this, _: &ClearActiveContent, window, cx| {
            this.clear_active_content(window, cx);
        }))
        .on_action(cx.listener(|this, _: &CopyTabPath, _, cx| {
            if let Some(id) = this.active_tab_id {
                this.copy_tab_path(id, cx);
                cx.notify();
            }
        }))
        .on_action(cx.listener(|this, _: &SelectTab1, window, cx| this.select_tab_by_index(0, window, cx)))
        .on_action(cx.listener(|this, _: &SelectTab2, window, cx| this.select_tab_by_index(1, window, cx)))
        .on_action(cx.listener(|this, _: &SelectTab3, window, cx| this.select_tab_by_index(2, window, cx)))
        .on_action(cx.listener(|this, _: &SelectTab4, window, cx| this.select_tab_by_index(3, window, cx)))
        .on_action(cx.listener(|this, _: &SelectTab5, window, cx| this.select_tab_by_index(4, window, cx)))
        .on_action(cx.listener(|this, _: &SelectTab6, window, cx| this.select_tab_by_index(5, window, cx)))
        .on_action(cx.listener(|this, _: &SelectTab7, window, cx| this.select_tab_by_index(6, window, cx)))
        .on_action(cx.listener(|this, _: &SelectTab8, window, cx| this.select_tab_by_index(7, window, cx)))
        .on_action(cx.listener(|this, _: &SelectTab9, window, cx| this.select_tab_by_index(8, window, cx)))
        .on_action(cx.listener(|this, _: &TogglePinTab, _, cx| {
            if let Some(id) = this.active_tab_id {
                this.toggle_pin(id);
                cx.notify();
            }
        }))
        .on_action(cx.listener(|this, _: &NextTab, window, cx| this.cycle_tab(1, window, cx)))
        .on_action(cx.listener(|this, _: &PrevTab, window, cx| this.cycle_tab(-1, window, cx)))
        .on_action(
            cx.listener(|this, _: &TogglePreview, window, cx| this.toggle_preview(window, cx)),
        )
        .on_action(cx.listener(|this, _: &ToggleFindBar, window, cx| {
            this.open_find_bar(false, window, cx);
        }))
        .on_action(cx.listener(|this, _: &ToggleReplaceBar, window, cx| {
            this.open_find_bar(true, window, cx);
        }))
        .on_action(cx.listener(|this, _: &ToggleNotesPalette, window, cx| {
            this.open_palette(PaletteKind::Notes, window, cx);
        }))
        .on_action(cx.listener(|this, _: &ToggleThemePicker, window, cx| {
            this.open_palette(PaletteKind::Themes, window, cx);
        }))
        .on_action(cx.listener(|this, _: &ToggleCommandPalette, window, cx| {
            this.open_palette(PaletteKind::Commands, window, cx);
        }))
        .on_action(cx.listener(|this, _: &ToggleRecentPalette, window, cx| {
            this.open_palette(PaletteKind::Recent, window, cx);
        }))
        .on_action(cx.listener(|this, _: &ToggleBinPalette, window, cx| {
            this.open_palette(PaletteKind::Bin, window, cx);
        }))
        .on_action(cx.listener(|this, _: &ToggleOutlinePalette, window, cx| {
            this.open_palette(PaletteKind::Outline, window, cx);
        }))
        .on_action(cx.listener(|this, _: &ToggleRenameModal, window, cx| {
            this.open_palette(PaletteKind::RenameMeta, window, cx);
        }))
        .on_action(cx.listener(|this, _: &ToggleSoftWrap, window, cx| {
            this.apply_editor_setting("wrap", window, cx);
        }))
        .on_action(cx.listener(|this, _: &ToggleLineNumbers, window, cx| {
            this.apply_editor_setting("numbers", window, cx);
        }))
        .on_action(cx.listener(|this, _: &ToggleWhitespace, window, cx| {
            this.apply_editor_setting("whitespace", window, cx);
        }))
        .on_action(cx.listener(|this, _: &ToggleSpellCheck, window, cx| {
            this.apply_editor_setting("spell_check", window, cx);
        }))
        .on_action(cx.listener(|this, _: &ToggleTitleBar, window, cx| {
            this.apply_editor_setting("title_bar", window, cx);
        }))
        .on_action(cx.listener(|this, _: &CycleTheme, window, cx| this.cycle_theme(window, cx)))
        .on_action(cx.listener(|this, _: &ZoomIn, _, cx| this.adjust_zoom(1.0, false, cx)))
        .on_action(cx.listener(|this, _: &ZoomOut, _, cx| this.adjust_zoom(-1.0, false, cx)))
        .on_action(cx.listener(|this, _: &ZoomReset, window, cx| {
            this.adjust_zoom(0.0, true, cx);
            this.reset_window_bounds(window);
        }))
        .on_action(cx.listener(|this, _: &UiZoomIn, _, cx| this.adjust_ui_zoom(1.0, false, cx)))
        .on_action(cx.listener(|this, _: &UiZoomOut, _, cx| this.adjust_ui_zoom(-1.0, false, cx)))
        .on_action(cx.listener(|this, _: &UiZoomReset, _, cx| this.adjust_ui_zoom(0.0, true, cx)))
        .on_action(cx.listener(|this, _: &FoldAll, window, cx| this.fold_active_all(window, cx)))
        .on_action(cx.listener(|this, _: &UnfoldAll, window, cx| this.unfold_active_all(window, cx)))
        .on_action(cx.listener(|this, _: &FormatJson, window, cx| {
            this.format_active_json(true, window, cx);
        }))
        .on_action(cx.listener(|this, _: &MinifyJson, window, cx| {
            this.format_active_json(false, window, cx);
        }))
        .on_action(cx.listener(|this, _: &DeleteNoteToBin, window, cx| {
            if let Some(id) = this.active_tab_id {
                this.delete_to_bin(id, window, cx);
            }
        }))
        .on_action(cx.listener(|this, _: &Dismiss, window, cx| {
            if this.close_confirm.is_some() {
                this.cancel_close_confirm(window, cx);
            } else if this.palette.is_some() {
                this.palette = None;
                this.focus_active_editor(window, cx);
                cx.notify();
            } else if this.find_open {
                this.close_find_bar(window, cx);
            } else {
                this.hide_window_to_tray(window);
            }
        }))
        .on_action(cx.listener(|this, _: &Quit, window, cx| {
            if this.request_quit(window, cx) {
                cx.quit();
            }
        }))
}

fn render_logo_menu_button(
    entity_menu: gpui_kit::Entity<Workspace>,
    btn_w: f32,
    btn_h: f32,
    icon_sz: f32,
    tokens: ZedTokens,
) -> gpui_kit::AnyElement {
    Button::new("tb-menu")
        .ghost()
        .small()
        .w(px(btn_w))
        .h(px(btn_h))
        .p_0()
        .cursor_pointer()
        .child(zed_icon(icons::ZPAD_MARK, icon_sz, tokens.icon_muted))
        .tooltip("Z Pad Menu")
        .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, window, cx| {
            let snapshot = entity_menu.read(cx);
            let s = snapshot.ui_scale();
            let active_theme = snapshot.settings.theme;
            let active_preset = snapshot.settings.theme_preset;
            let show_title_bar = snapshot.settings.show_title_bar;
            let soft_wrap = snapshot.settings.soft_wrap;
            let line_numbers = snapshot.settings.line_numbers;
            let show_whitespace = snapshot.settings.show_whitespace;
            let spell_check = snapshot.settings.spell_check;
            let active_tab = snapshot.active_tab();
            let can_preview = active_tab.is_some_and(|t| t.meta.can_preview());
            let is_preview = active_tab.is_some_and(|t| t.meta.view_mode == ViewMode::Preview);
            let is_pinned = active_tab.is_some_and(|t| t.meta.pinned);
            let is_file = active_tab.is_some_and(|t| t.meta.is_file_backed());
            let has_tab = active_tab.is_some();
            let ws = entity_menu.clone();
            build_app_menu_from_state(
                menu,
                window,
                cx,
                s,
                active_theme,
                active_preset,
                show_title_bar,
                soft_wrap,
                line_numbers,
                show_whitespace,
                spell_check,
                can_preview,
                is_preview,
                is_pinned,
                is_file,
                has_tab,
                ws,
            )
        })
        .into_any_element()
}

fn render_window_controls(
    is_max: bool,
    ctrl_w: f32,
    icon_sz: f32,
    tokens: ZedTokens,
    cx: &gpui_kit::App,
) -> gpui_kit::AnyElement {
    let win_ctrl = |id: &'static str,
                    label: &'static str,
                    icon: IconName,
                    area: WindowControlArea,
                    is_close: bool| {
        let hover_bg = if is_close {
            cx.theme().danger
        } else {
            tokens.ghost_hover
        };
        let hover_fg = if is_close {
            cx.theme().danger_foreground
        } else {
            tokens.icon
        };
        div()
            .id(id)
            .test_support()
            .role(Role::Button)
            .aria_label(label)
            .w(px(ctrl_w))
            .h_full()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .text_color(tokens.icon_muted)
            .hover(move |st| st.bg(hover_bg).text_color(hover_fg))
            .window_control_area(area)
            .on_mouse_down(MouseButton::Left, |_, window, _| {
                window.prevent_default();
            })
            .child(Icon::new(icon).size(px(icon_sz)))
    };

    div()
        .flex_shrink_0()
        .h_full()
        .flex()
        .items_stretch()
        .child(win_ctrl(
            "minimize",
            "Minimize",
            IconName::WindowMinimize,
            WindowControlArea::Min,
            false,
        ))
        .child(win_ctrl(
            "maximize",
            if is_max { "Restore" } else { "Maximize" },
            if is_max {
                IconName::WindowRestore
            } else {
                IconName::WindowMaximize
            },
            WindowControlArea::Max,
            false,
        ))
        .child(win_ctrl(
            "close",
            "Close",
            IconName::WindowClose,
            WindowControlArea::Close,
            true,
        ))
        .into_any_element()
}

impl Workspace {
    /// Thin, clean title bar modeled after Zed / VS Code:
    /// - Left: Z Pad logo dropdown button (all app/file/view/note/theme/quit actions)
    /// - Center: quiet centered note info text inside native OS drag region (`WindowControlArea::Drag`)
    /// - Right: Notes, Command Palette, and Trash Bin icon buttons (outside `Drag` so clicks always fire!)
    ///   plus native Windows Minimize / Maximize / Close controls.
    fn render_title_bar(
        &self,
        win_w: f32,
        s: f32,
        tokens: ZedTokens,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let bar_h = 34.0 * s;
        let btn_sz = 26.0 * s;
        let ic_sz = 15.0 * s;
        let ctrl_w = 40.0 * s;
        let is_max = window.is_maximized();
        let bin_count = self.bin_entries.len();
        let show_title = win_w >= 460.0;
        let entity_menu = cx.entity();

        let title_text = if let Some(tab) = self.active_tab() {
            let name = tab.display_title(cx);
            if let Some(folder) = tab
                .meta
                .file_path
                .as_ref()
                .and_then(|p| p.parent())
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
            {
                if win_w >= 720.0 {
                    format!("{name} - {folder} - Z Pad")
                } else {
                    name
                }
            } else if win_w >= 640.0 {
                format!("{name} - Z Pad")
            } else {
                name
            }
        } else {
            "Z Pad".to_string()
        };

        div()
            .id("zpad-title-bar")
            .w_full()
            .h(px(bar_h))
            .flex_shrink_0()
            .flex()
            .items_center()
            .bg(tokens.title_bar_bg)
            .border_b_1()
            .border_color(tokens.border_variant)
            .pl(px(6.0 * s))
            .child(
                // Left: Z logo menu (outside Drag area)
                div().flex_shrink_0().flex().items_center().child(
                    render_logo_menu_button(entity_menu, 28.0 * s, 26.0 * s, 15.0 * s, tokens),
                ),
            )
            .child(
                // Center: quiet note info text + native window drag/snap/double-click maximize
                div()
                    .id("tb-drag-title")
                    .flex_1()
                    .min_w(px(16.0))
                    .h_full()
                    .px(px(12.0 * s))
                    .window_control_area(WindowControlArea::Drag)
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(show_title, |el| {
                        el.child(
                            div()
                                .min_w(px(0.0))
                                .truncate()
                                .text_size(px(13.0 * s))
                                .text_color(tokens.text_muted)
                                .child(title_text),
                        )
                    }),
            )
            .child(
                // Right: Notes, Command Palette, Trash Bin (all outside Drag so clicks always work!)
                div()
                    .flex_shrink_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .gap(px(2.0 * s))
                    .pr(px(4.0 * s))
                    .child(
                        icon_btn(
                            "tb-notes",
                            icons::SIDEBAR_LIST,
                            ic_sz,
                            btn_sz,
                            false,
                            false,
                            tokens,
                            "Notes & Files (Ctrl+P)",
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_palette(PaletteKind::Notes, window, cx);
                        }))
                        .test_support(),
                    )
                    .child(
                        icon_btn(
                            "tb-cmd",
                            icons::COMMAND,
                            ic_sz,
                            btn_sz,
                            false,
                            false,
                            tokens,
                            "Command Palette (Ctrl+K)",
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_palette(PaletteKind::Commands, window, cx);
                        }))
                        .test_support(),
                    )
                    .child(
                        div()
                            .id("tb-bin")
                            .test_support()
                            .h(px(btn_sz))
                            .px(px(5.0 * s))
                            .rounded(px(5.0))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(3.0 * s))
                            .cursor_pointer()
                            .hover(move |st| st.bg(tokens.ghost_hover))
                            .tooltip(|window, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(
                                    "Trash Bin (Ctrl+Shift+D)",
                                )
                                .build(window, cx)
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_palette(PaletteKind::Bin, window, cx);
                            }))
                            .child(zed_icon(icons::TRASH, 14.5 * s, tokens.icon_muted))
                            .when(bin_count > 0, |el| {
                                el.child(
                                    div()
                                        .text_size(px(11.5 * s))
                                        .text_color(tokens.text_muted)
                                        .child(bin_count.to_string()),
                                )
                            }),
                    ),
            )
            .when(!cfg!(target_os = "macos"), |el| {
                el.child(render_window_controls(is_max, ctrl_w, 13.5 * s, tokens, cx))
            })
            .into_any_element()
    }

    /// Zed-inspired tab bar with single-pixel shared borders, fixed pinned tabs, horizontally
    /// scrollable unpinned tabs, two icons only (internal note / external file), italic external
    /// file names, hover-revealed close buttons, and separated right-side actions.
    /// When `as_title_bar` is true (title bar hidden), hosts the Z logo menu on the left,
    /// native window drag on the empty spacer, and window controls on the right.
    fn render_tab_bar(
        &self,
        _win_w: f32,
        s: f32,
        as_title_bar: bool,
        tokens: ZedTokens,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum TabPos {
            First,
            Middle(Ordering),
            Last,
        }

        struct TabRow {
            id: TabId,
            title: String,
            active: bool,
            pinned: bool,
            is_dirty: bool,
            conflict: bool,
            lossy: bool,
            is_file: bool,
        }

        let open_tabs: Vec<TabRow> = self
            .open_tabs()
            .into_iter()
            .map(|t| TabRow {
                id: t.meta.id,
                title: t.display_title(cx),
                active: Some(t.meta.id) == self.active_tab_id,
                pinned: t.meta.pinned,
                is_dirty: t.meta.is_dirty,
                conflict: t.conflict,
                lossy: t.meta.decoded_lossy,
                is_file: t.meta.is_file_backed(),
            })
            .collect();

        let tab_count = open_tabs.len();
        let active_ix = open_tabs.iter().position(|t| t.active).unwrap_or(0);
        let tab_max_w = 240.0 * s;
        let bar_h = if as_title_bar { 40.0 * s } else { 38.0 * s };
        let btn_sz = 28.0 * s;
        let entity = cx.entity();
        let entity_menu = entity.clone();
        let entity_overflow = entity.clone();
        let overflow_items: Vec<(TabId, String, bool, bool, bool, bool)> = open_tabs
            .iter()
            .map(|t| (t.id, t.title.clone(), t.active, t.is_file, t.pinned, t.is_dirty || t.conflict || t.lossy))
            .collect();

        let build_tab = |ix: usize, row: TabRow| -> gpui_kit::AnyElement {
            let id = row.id;
            let active = row.active;
            let pinned = row.pinned;
            let is_file = row.is_file;
            let title_for_drag = SharedString::from(row.title.clone());
            let icon_svg = icons::tab_icon(is_file);
            let icon_color = if active {
                tokens.icon
            } else {
                tokens.icon_muted
            };

            let dot_color = if row.conflict {
                Some(tokens.error)
            } else if row.lossy || row.is_dirty {
                Some(tokens.modified)
            } else {
                None
            };

            let pos = if ix == 0 {
                TabPos::First
            } else if ix == tab_count - 1 {
                TabPos::Last
            } else {
                TabPos::Middle(ix.cmp(&active_ix))
            };

            let entity_select = entity.clone();
            let entity_close = entity.clone();
            let entity_unpin = entity.clone();
            let entity_middle = entity.clone();
            let entity_drop = entity.clone();
            let entity_menu = entity.clone();

            let tab_bg = if active {
                tokens.editor_bg
            } else {
                tokens.tab_inactive_bg
            };
            let tab_fg = if active {
                tokens.text
            } else {
                tokens.text_muted
            };

            let end_btn_hover_bg: gpui_kit::Hsla = if tokens.is_dark {
                rgba(0xffffff18).into()
            } else {
                rgba(0x00000012).into()
            };

            let pinned_end_slot = pinned.then(|| {
                let pin_grp = SharedString::from(format!("tab-pin-{}", id.0.as_u128()));
                div()
                    .id(("tab-unpin", id.0.as_u128() as u64))
                    .group(pin_grp.clone())
                    .relative()
                    .w(px(18.0 * s))
                    .h(px(18.0 * s))
                    .flex_shrink_0()
                    .rounded(px(4.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .text_color(tokens.icon_muted)
                    .hover(move |st| st.bg(end_btn_hover_bg).text_color(tokens.icon))
                    .tooltip(|window, cx| {
                        gpui_kit::component::tooltip::Tooltip::new("Unpin Tab").build(window, cx)
                    })
                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                        cx.stop_propagation();
                        entity_unpin.update(cx, |ws, cx| {
                            ws.toggle_pin(id);
                            cx.notify();
                        });
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .group_hover(pin_grp.clone(), |st| st.opacity(0.0))
                            .child(zed_icon(icons::PIN, 13.0 * s, tokens.icon_muted)),
                    )
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .opacity(0.0)
                            .group_hover(pin_grp, |st| st.opacity(1.0))
                            .child(zed_icon(icons::UNPIN, 14.0 * s, tokens.icon)),
                    )
                    .into_any_element()
            });

            let hover_close_overlay = (!pinned && self.hovered_tab == Some(id)).then(|| {
                div()
                    .id(("tab-x", id.0.as_u128() as u64))
                    .absolute()
                    .right(px(3.0 * s))
                    .w(px(14.0 * s))
                    .h(px(14.0 * s))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .opacity(0.55)
                    .hover(|st| st.opacity(1.0))
                    .tooltip(|window, cx| {
                        gpui_kit::component::tooltip::Tooltip::new("Close Tab (Ctrl+W)")
                            .build(window, cx)
                    })
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        cx.stop_propagation();
                        entity_close.update(cx, |ws, cx| {
                            ws.close_tab(id, window, cx);
                        });
                    })
                    .child(zed_icon(icons::CLOSE, 14.0 * s, tokens.icon))
                    .into_any_element()
            });

            let entity_hover = entity.clone();

            div()
                .id(("tab-item", id.0.as_u128() as u64))
                .relative()
                .h_full()
                .flex_shrink(0.0)
                .max_w(px(tab_max_w))
                .overflow_hidden()
                .flex()
                .items_center()
                .cursor_pointer()
                .bg(tab_bg)
                .text_color(tab_fg)
                .border_color(tokens.border)
                // Exact Zed TabPosition border ownership — zero double borders between adjacent tabs.
                .map(|el| match pos {
                    TabPos::First => {
                        if active {
                            el.pl_px().border_r_1().pb_px()
                        } else {
                            el.pl_px().pr_px().border_b_1()
                        }
                    }
                    TabPos::Last => {
                        if active {
                            el.border_l_1().border_r_1().pb_px()
                        } else {
                            el.pl_px().border_b_1().border_r_1()
                        }
                    }
                    TabPos::Middle(Ordering::Equal) => el.border_l_1().border_r_1().pb_px(),
                    TabPos::Middle(Ordering::Less) => el.border_l_1().pr_px().border_b_1(),
                    TabPos::Middle(Ordering::Greater) => el.border_r_1().pl_px().border_b_1(),
                })
                .when(!active, |el| {
                    el.hover(move |st| st.bg(tokens.element_hover).text_color(tokens.text))
                })
                .on_hover(move |hovered, _, cx| {
                    entity_hover.update(cx, |ws, cx| {
                        if *hovered {
                            if ws.hovered_tab != Some(id) {
                                ws.hovered_tab = Some(id);
                                cx.notify();
                            }
                        } else if ws.hovered_tab == Some(id) {
                            ws.hovered_tab = None;
                            cx.notify();
                        }
                    });
                })
                .on_click(move |_, window, cx| {
                    entity_select.update(cx, |ws, cx| ws.select_tab(id, window, cx));
                })
                .on_mouse_down(MouseButton::Middle, move |_, window, cx| {
                    cx.stop_propagation();
                    if !pinned {
                        entity_middle.update(cx, |ws, cx| ws.close_tab(id, window, cx));
                    }
                })
                .on_drag(
                    TabDrag {
                        index: ix,
                        title: title_for_drag,
                        is_file,
                        preset: self.settings.theme_preset,
                    },
                    |drag, _, _, cx| {
                        let title = drag.title.clone();
                        let is_file = drag.is_file;
                        let preset = drag.preset;
                        cx.new(|_| TabDragPreview {
                            title,
                            is_file,
                            preset,
                        })
                    },
                )
                .drag_over::<TabDrag>(move |style, _, _, _| {
                    style.border_l_2().border_color(tokens.border_focused)
                })
                .on_drop::<TabDrag>(move |drag, _, cx| {
                    let from = drag.index;
                    entity_drop.update(cx, |ws, cx| {
                        ws.reorder_open_tab(from, ix);
                        cx.notify();
                    });
                })
                .child(
                    div()
                        .w_full()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .h_full()
                        // Both tab SVGs have ~3/16 built-in left margin, so 16*s left / 19*s right yields exact visual symmetry.
                        .pl(px(16.0 * s))
                        .pr(px(if pinned { 11.0 * s } else { 19.0 * s }))
                        .flex()
                        .items_center()
                        .gap(px(6.5 * s))
                        .when_some(dot_color, |el, c| {
                            el.child(
                                div()
                                    .flex_shrink_0()
                                    .size(px(6.5 * s))
                                    .rounded_full()
                                    .bg(c),
                            )
                        })
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .mt(px(1.0 * s))
                                .child(zed_icon(
                                    icon_svg,
                                    if is_file { 17.5 * s } else { 15.5 * s },
                                    icon_color,
                                )),
                        )
                        .child(
                            div()
                                .flex_initial()
                                .min_w(px(0.0))
                                .truncate()
                                .whitespace_nowrap()
                                .text_size(rems(1.0))
                                .line_height(px(22.0 * s))
                                .font_weight(FontWeight::NORMAL)
                                .child(row.title),
                        )
                        .when_some(pinned_end_slot, |el, end| el.child(end)),
                )
                .when_some(hover_close_overlay, |el, close_btn| el.child(close_btn))
                .context_menu(move |mut menu, _, _| {
                    let e1 = entity_menu.clone();
                    let e2 = entity_menu.clone();
                    let e3 = entity_menu.clone();
                    let e4 = entity_menu.clone();
                    let e5 = entity_menu.clone();
                    let e6 = entity_menu.clone();
                    let e7 = entity_menu.clone();
                    let e8 = entity_menu.clone();

                    menu = menu
                        .item(
                            PopupMenuItem::new(if pinned { "Unpin Tab" } else { "Pin Tab" })
                                .on_click(move |_, _, cx| {
                                    e1.update(cx, |ws, cx| {
                                        ws.toggle_pin(id);
                                        cx.notify();
                                    });
                                }),
                        )
                        .item(
                            PopupMenuItem::new("Rename & Tags…")
                                .on_click(move |_, window, cx| {
                                    e2.update(cx, |ws, cx| {
                                        ws.select_tab(id, window, cx);
                                        ws.open_palette(PaletteKind::RenameMeta, window, cx);
                                    });
                                }),
                        );

                    menu = menu
                        .separator()
                        .item(
                            PopupMenuItem::new("Copy Path")
                                .on_click(move |_, _, cx| {
                                    e3.update(cx, |ws, cx| {
                                        ws.copy_tab_path(id, cx);
                                        cx.notify();
                                    });
                                }),
                        )
                        .item(
                            PopupMenuItem::new("Reveal in Explorer")
                                .on_click(move |_, _, cx| {
                                    e4.update(cx, |ws, cx| {
                                        ws.reveal_tab_in_explorer(id, cx);
                                        cx.notify();
                                    });
                                }),
                        );

                    menu = menu
                        .separator()
                        .item(
                            PopupMenuItem::new("Close")
                                .on_click(move |_, window, cx| {
                                    e5.update(cx, |ws, cx| ws.close_tab(id, window, cx));
                                }),
                        )
                        .item(
                            PopupMenuItem::new("Close Others").on_click(move |_, window, cx| {
                                e6.update(cx, |ws, cx| {
                                    ws.close_other_tabs_except(id, window, cx);
                                });
                            }),
                        )
                        .item(
                            PopupMenuItem::new("Close to the Right").on_click(
                                move |_, window, cx| {
                                    e7.update(cx, |ws, cx| {
                                        ws.close_right_tabs(id, window, cx);
                                    });
                                },
                            ),
                        );

                    if !is_file {
                        menu = menu.separator().item(
                            PopupMenuItem::new("Move to Trash Bin")
                                .danger()
                                .on_click(move |_, window, cx| {
                                    e8.update(cx, |ws, cx| {
                                        ws.delete_to_bin(id, window, cx);
                                    });
                                }),
                        );
                    }
                    menu
                })
                .into_any_element()
        };

        let mut pinned_els = Vec::new();
        let mut unpinned_els = Vec::new();
        for (ix, row) in open_tabs.into_iter().enumerate() {
            let is_pinned = row.pinned;
            let el = build_tab(ix, row);
            if is_pinned {
                pinned_els.push(el);
            } else {
                unpinned_els.push(el);
            }
        }

        let is_scrolled = self.tab_bar_scroll.max_offset().x > px(2.0)
            && self.tab_bar_scroll.offset().x < px(0.0);
        let scroll_handle = self.tab_bar_scroll.clone();
        let scroll_handle_wheel = self.tab_bar_scroll.clone();
        let wheel_line_h = px(20.0 * s);

        let mut bar = div()
            .id("zpad-tab-bar")
            .test_support()
            .w_full()
            .h(px(bar_h))
            .flex_shrink_0()
            .flex()
            .items_stretch()
            .bg(tokens.tab_bar_bg)
            .overflow_hidden();

        if as_title_bar {
            bar = bar.child(
                div()
                    .flex_shrink_0()
                    .h_full()
                    .px(px(5.0 * s))
                    .flex()
                    .items_center()
                    .border_r_1()
                    .border_b_1()
                    .border_color(tokens.border)
                    .child(render_logo_menu_button(
                        entity_menu,
                        28.0 * s,
                        28.0 * s,
                        15.5 * s,
                        tokens,
                    )),
            );
        }

        // Fixed pinned tabs on the left (outside the horizontal scroll area, matching Zed)
        if !pinned_els.is_empty() {
            bar = bar.child(
                div()
                    .id("pinned-tab-strip")
                    .relative()
                    .flex_shrink_0()
                    .h_full()
                    .flex()
                    .items_stretch()
                    .children(pinned_els)
                    .when(is_scrolled, |el| {
                        el.child(
                            div()
                                .absolute()
                                .top_0()
                                .right_0()
                                .bottom_0()
                                .w(px(1.0))
                                .bg(tokens.border),
                        )
                    }),
            );
        }

        // Middle region: horizontally scrollable unpinned tabs over a full-width bottom hairline
        bar = bar.child(
            div()
                .relative()
                .flex_1()
                .min_w(px(0.0))
                .h_full()
                .overflow_x_hidden()
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .border_b_1()
                        .border_color(tokens.border),
                )
                .child(
                    div()
                        .id("tab-strip")
                        .relative()
                        .w_full()
                        .h_full()
                        .flex()
                        .items_stretch()
                        .overflow_x_scroll()
                        .track_scroll(&scroll_handle)
                        .on_scroll(move |ev, _, cx| {
                            let max_x = scroll_handle_wheel.max_offset().x;
                            if max_x <= px(0.0) {
                                return;
                            }
                            let delta = ev.delta.pixel_delta(wheel_line_h);
                            let dx = if delta.x.abs() >= delta.y.abs() {
                                delta.x
                            } else {
                                delta.y
                            };
                            let cur = scroll_handle_wheel.offset();
                            let next_x = (cur.x + dx).max(-max_x).min(px(0.0));
                            scroll_handle_wheel.set_offset(point(next_x, cur.y));
                            cx.stop_propagation();
                        })
                        .children(unpinned_els)
                        .child(
                            div()
                                .id("tab-drag-space")
                                .flex_1()
                                .min_w(px(if as_title_bar { 24.0 } else { 12.0 }))
                                .h_full()
                                .when(as_title_bar, |el| {
                                    el.window_control_area(WindowControlArea::Drag)
                                }),
                        ),
                ),
        );

        // Right-aligned tab bar actions (`+` and overflow list) with Zed's vertical divider
        bar = bar.child(
            div()
                .flex_shrink_0()
                .h_full()
                .px(px(5.0 * s))
                .flex()
                .items_center()
                .gap(px(2.0 * s))
                .border_b_1()
                .border_l_1()
                .border_color(tokens.border)
                .child(
                    icon_btn(
                        "tab-new",
                        icons::PLUS,
                        14.5 * s,
                        btn_sz,
                        false,
                        false,
                        tokens,
                        "New Note (Ctrl+N)",
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.new_note(window, cx);
                    }))
                    .test_support(),
                )
                .child(
                    Button::new("tab-overflow")
                        .ghost()
                        .small()
                        .w(px(btn_sz))
                        .h(px(btn_sz))
                        .icon(zed_icon(icons::CHEVRON_DOWN, 13.0 * s, tokens.icon_muted))
                        .tooltip("Open Tabs")
                        .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
                            menu = menu.min_w(px(230.0 * s)).check_side(Side::Right);
                            for (tid, title, is_active, is_file, is_pinned, is_dirty) in
                                &overflow_items
                            {
                                let tid = *tid;
                                let e = entity_overflow.clone();
                                let mut label = title.clone();
                                if *is_dirty {
                                    label = format!("• {label}");
                                }
                                if *is_pinned {
                                    label = format!("{label}  ·  Pinned");
                                }
                                let ic = zed_icon(
                                    icons::tab_icon(*is_file),
                                    15.0 * s,
                                    if *is_active {
                                        tokens.icon
                                    } else {
                                        tokens.icon_muted
                                    },
                                );
                                menu = menu.item(
                                    PopupMenuItem::new(label)
                                        .icon(ic)
                                        .checked(*is_active)
                                        .on_click(move |_, window, cx| {
                                            e.update(cx, |ws, cx| ws.select_tab(tid, window, cx));
                                        }),
                                );
                            }
                            menu
                        }),
                ),
        );

        if as_title_bar && !cfg!(target_os = "macos") {
            bar = bar.child(
                div()
                    .flex_shrink_0()
                    .h_full()
                    .flex()
                    .items_stretch()
                    .border_b_1()
                    .border_l_1()
                    .border_color(tokens.border)
                    .child(render_window_controls(
                        window.is_maximized(),
                        40.0 * s,
                        13.5 * s,
                        tokens,
                        cx,
                    )),
            );
        }

        bar.into_any_element()
    }

    /// Signature Zed pane toolbar / breadcrumb row sitting seamlessly beneath the active tab.
    fn render_toolbar(
        &self,
        win_w: f32,
        s: f32,
        tokens: ZedTokens,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let tab = self.active_tab()?;
        let compact = win_w < 600.0;
        let is_file = tab.meta.is_file_backed();
        let lang = tab.meta.effective_language();
        let can_preview = tab.meta.can_preview();
        let is_preview = tab.meta.view_mode == ViewMode::Preview;
        let is_lossy = tab.meta.decoded_lossy;
        let is_dirty = tab.meta.is_dirty;
        let conflict = tab.conflict;
        let title = tab.display_title(cx);
        let tags = tab.meta.tags.clone();

        let parent_dir = tab
            .meta
            .file_path
            .as_ref()
            .and_then(|p| p.parent())
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .map(str::to_string);

        let active_heading = if !compact && lang == LanguageId::Markdown {
            let state = tab.editor.read(cx);
            let cursor_line = state.cursor_position().line as usize;
            let text = state.value();
            current_markdown_heading(text.as_ref(), cursor_line)
        } else {
            None
        };
        let entity_menu = cx.entity();
        let tab_id = tab.meta.id;
        let is_pinned = tab.meta.pinned;
        let soft_wrap = self.settings.soft_wrap;
        let line_numbers = self.settings.line_numbers;
        let show_whitespace = self.settings.show_whitespace;
        let spell_check = self.settings.spell_check;
        let mono_font = SharedString::from(self.settings.mono_font_family.clone());

        // Larger toolbar icons (17px) inside 28px buttons without changing the 34px toolbar height.
        let tb_btn = 28.0 * s;
        let tb_ic = 17.0 * s;
        let tb_icon_btn = |id: &'static str,
                           svg: &'static [u8],
                           size_px: f32,
                           active: bool,
                           wash_when_active: bool,
                           tooltip: &'static str| {
            let icon_color = if active {
                tokens.icon_accent
            } else {
                tokens.icon
            };
            let hover_bg = tokens.ghost_hover;
            let active_bg = tokens.accent_wash;
            div()
                .id(id)
                .w(px(tb_btn))
                .h(px(tb_btn))
                .flex_shrink_0()
                .rounded(px(5.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(active && wash_when_active, |el| el.bg(active_bg))
                .hover(move |st| st.bg(hover_bg))
                .tooltip(move |window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(tooltip).build(window, cx)
                })
                .child(zed_icon(svg, size_px, icon_color))
        };
        let tb_divider = || {
            div()
                .flex_shrink_0()
                .w(px(1.0))
                .h(px(15.0 * s))
                .mx(px(4.0 * s))
                .bg(tokens.border)
        };

        Some(
            div()
                .id("zpad-toolbar")
                .w_full()
                .h(px(34.0 * s))
                .flex_shrink_0()
                .px(px(12.0 * s))
                .bg(tokens.toolbar_bg)
                .border_b_1()
                .border_color(tokens.border_variant)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0 * s))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .items_center()
                        .gap(px(4.0 * s))
                        .font_family(mono_font)
                        .when_some(
                            if compact {
                                None
                            } else {
                                Some(parent_dir.unwrap_or_else(|| "notes".to_string()))
                            },
                            |el, seg| {
                                el.child(
                                    div()
                                        .id("bc-scope")
                                        .px(px(4.0))
                                        .rounded(px(4.0))
                                        .cursor_pointer()
                                        .text_size(px(12.5 * s))
                                        .text_color(tokens.text_muted)
                                        .hover(move |st| {
                                            st.bg(tokens.ghost_hover).text_color(tokens.text)
                                        })
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.open_palette(PaletteKind::Notes, window, cx);
                                        }))
                                        .child(seg),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .text_size(px(12.5 * s))
                                        .text_color(tokens.text_placeholder)
                                        .child("›"),
                                )
                            },
                        )
                        .child(
                            div()
                                .id("bc-title")
                                .flex_shrink_0()
                                .max_w(px(280.0 * s))
                                .px(px(4.0))
                                .rounded(px(4.0))
                                .truncate()
                                .cursor_pointer()
                                .text_size(px(12.5 * s))
                                .text_color(tokens.text)
                                .hover(move |st| st.bg(tokens.ghost_hover))
                                .tooltip(|window, cx| {
                                    gpui_kit::component::tooltip::Tooltip::new(
                                        "Rename & Tags (F2)",
                                    )
                                    .build(window, cx)
                                })
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_palette(PaletteKind::RenameMeta, window, cx);
                                }))
                                .child(title),
                        )
                        .when_some(active_heading, |el, h| {
                            el.child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(px(12.5 * s))
                                    .text_color(tokens.text_placeholder)
                                    .child("›"),
                            )
                            .child(
                                div()
                                    .min_w(px(0.0))
                                    .truncate()
                                    .text_size(px(12.5 * s))
                                    .text_color(tokens.text_muted)
                                    .child(h),
                            )
                        })
                        .when(!compact && !tags.is_empty(), |el| {
                            el.child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .gap(px(5.0))
                                    .ml(px(6.0))
                                    .children(tags.into_iter().take(3).map(|tag| {
                                        div()
                                            .px(px(6.0))
                                            .py(px(1.5))
                                            .rounded(px(4.0))
                                            .bg(tokens.element_hover)
                                            .text_size(px(11.0 * s))
                                            .text_color(tokens.text_muted)
                                            .child(format!("#{tag}"))
                                    })),
                            )
                        })
                        .when(conflict, |el| {
                            el.child(
                                div()
                                    .flex_shrink_0()
                                    .ml(px(5.0))
                                    .text_size(px(12.0 * s))
                                    .text_color(tokens.error)
                                    .child("· conflict"),
                            )
                        })
                        .when(!conflict && is_lossy, |el| {
                            el.child(
                                div()
                                    .flex_shrink_0()
                                    .ml(px(5.0))
                                    .text_size(px(12.0 * s))
                                    .text_color(tokens.warning)
                                    .child("· read-only"),
                            )
                        })
                        .when(!conflict && !is_lossy && is_dirty, |el| {
                            el.child(
                                div()
                                    .flex_shrink_0()
                                    .ml(px(5.0))
                                    .text_size(px(12.0 * s))
                                    .text_color(tokens.modified)
                                    .child("· modified"),
                            )
                        }),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(2.0 * s))
                        .when(can_preview, |el| {
                            el.child(
                                tb_icon_btn(
                                    "vm-preview",
                                    if is_preview {
                                        icons::EYE_OFF
                                    } else {
                                        icons::EYE
                                    },
                                    tb_ic,
                                    is_preview,
                                    true,
                                    if is_preview {
                                        "Show Source (Ctrl+M)"
                                    } else {
                                        "Markdown Preview (Ctrl+M)"
                                    },
                                )
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.toggle_preview(window, cx);
                                }))
                                .test_support(),
                            )
                            .when(!compact, |el| el.child(tb_divider()))
                        })
                        .child(
                            tb_icon_btn(
                                "tb-find",
                                icons::SEARCH,
                                tb_ic,
                                self.find_open,
                                false,
                                "Find in File (Ctrl+F)",
                            )
                            .on_click(cx.listener(|this, _, window, cx| {
                                if this.find_open {
                                    this.close_find_bar(window, cx);
                                } else {
                                    this.open_find_bar(false, window, cx);
                                }
                            }))
                            .test_support(),
                        )
                        .when(!compact, |el| {
                            el.child(
                                tb_icon_btn(
                                    "tb-wrap",
                                    icons::WRAP_TEXT,
                                    tb_ic,
                                    soft_wrap,
                                    false,
                                    "Toggle Soft Wrap",
                                )
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.apply_editor_setting("wrap", window, cx);
                                }))
                                .test_support(),
                            )
                            .child(
                                tb_icon_btn(
                                    "tb-lines",
                                    icons::HASH,
                                    16.5 * s,
                                    line_numbers,
                                    false,
                                    "Toggle Line Numbers",
                                )
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.apply_editor_setting("numbers", window, cx);
                                }))
                                .test_support(),
                            )
                            .child(tb_divider())
                            .child(
                                tb_icon_btn(
                                    "tb-copy-path",
                                    icons::COPY,
                                    tb_ic,
                                    false,
                                    false,
                                    "Copy Path",
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.copy_tab_path(tab_id, cx);
                                    cx.notify();
                                }))
                                .test_support(),
                            )
                            .child(
                                tb_icon_btn(
                                    "tb-reveal",
                                    icons::FOLDER_OPEN,
                                    tb_ic,
                                    false,
                                    false,
                                    "Reveal in Explorer",
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.reveal_tab_in_explorer(tab_id, cx);
                                    cx.notify();
                                }))
                                .test_support(),
                            )
                        })
                        .child(
                            Button::new("tb-note-menu")
                                .ghost()
                                .small()
                                .w(px(tb_btn))
                                .h(px(tb_btn))
                                .icon(zed_icon(icons::FILTER, tb_ic, tokens.icon))
                                .tooltip("Editor Controls")
                                .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
                                    let e1 = entity_menu.clone();
                                    let e2 = entity_menu.clone();
                                    let e3 = entity_menu.clone();
                                    let e4 = entity_menu.clone();
                                    let e5 = entity_menu.clone();
                                    menu = menu
                                        .min_w(px(210.0 * s))
                                        .check_side(Side::Right)
                                        .item(
                                            PopupMenuItem::new("Soft Wrap")
                                                .checked(soft_wrap)
                                                .action(Box::new(ToggleSoftWrap)),
                                        )
                                        .item(
                                            PopupMenuItem::new("Line Numbers")
                                                .checked(line_numbers)
                                                .action(Box::new(ToggleLineNumbers)),
                                        )
                                        .item(
                                            PopupMenuItem::new("Show Invisibles")
                                                .checked(show_whitespace)
                                                .action(Box::new(ToggleWhitespace)),
                                        )
                                        .item(
                                            PopupMenuItem::new("Spell Check")
                                                .checked(spell_check)
                                                .action(Box::new(ToggleSpellCheck)),
                                        )
                                        .separator()
                                        .item(
                                            PopupMenuItem::new("Rename & Tags…")
                                                .on_click(move |_, window, cx| {
                                                    e1.update(cx, |ws, cx| {
                                                        ws.open_palette(
                                                            PaletteKind::RenameMeta,
                                                            window,
                                                            cx,
                                                        );
                                                    });
                                                }),
                                        );
                                    if compact {
                                        menu = menu
                                            .item(
                                                PopupMenuItem::new("Copy Path")
                                                    .on_click(move |_, _, cx| {
                                                        e3.update(cx, |ws, cx| {
                                                            ws.copy_tab_path(tab_id, cx);
                                                            cx.notify();
                                                        });
                                                    }),
                                            )
                                            .item(
                                                PopupMenuItem::new("Reveal in Explorer")
                                                    .on_click(move |_, _, cx| {
                                                        e4.update(cx, |ws, cx| {
                                                            ws.reveal_tab_in_explorer(tab_id, cx);
                                                            cx.notify();
                                                        });
                                                    }),
                                            );
                                    }
                                    menu = menu
                                        .item(
                                            PopupMenuItem::new(if is_pinned {
                                                "Unpin Tab"
                                            } else {
                                                "Pin Tab"
                                            })
                                            .on_click(move |_, _, cx| {
                                                e2.update(cx, |ws, cx| {
                                                    ws.toggle_pin(tab_id);
                                                    cx.notify();
                                                });
                                            }),
                                        )
                                        .separator()
                                        .item(
                                            PopupMenuItem::new("Save").action(Box::new(SaveFile)),
                                        )
                                        .item(
                                            PopupMenuItem::new("Save As…")
                                                .action(Box::new(SaveFileAs)),
                                        );
                                    if !is_file {
                                        menu = menu.separator().item(
                                            PopupMenuItem::new("Move to Trash Bin")
                                                .danger()
                                                .on_click(move |_, window, cx| {
                                                    e5.update(cx, |ws, cx| {
                                                        ws.delete_to_bin(tab_id, window, cx);
                                                    });
                                                }),
                                        );
                                    }
                                    menu
                                }),
                        ),
                )
                .into_any_element(),
        )
    }

    /// Custom 1:1 Zed Find & Replace Bar matching Zed's native buffer search layout:
    /// Row 1: bordered `Search...` input with inline `Aa` / `wd` / `.*` toggles, replace toggle, `<` `>`, `0/0`, and `×`.
    /// Row 2 (when open): matching bordered `Replace with...` input with icon-only Replace Next / Replace All buttons.
    fn render_find_bar(
        &self,
        s: f32,
        tokens: ZedTokens,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        if !self.find_open {
            return None;
        }
        let (current, total, invalid) = self.find_stats(cx);
        let has_query = !self.find_input.read(cx).value().is_empty();
        let count_text = if invalid {
            "!".to_string()
        } else {
            format!("{current}/{total}")
        };
        let count_color = if invalid || (has_query && total == 0) {
            tokens.error
        } else {
            tokens.text_muted
        };
        let mono_font = SharedString::from(self.settings.mono_font_family.clone());
        let search_border = if !self.find_focus_replace {
            if invalid {
                tokens.error
            } else {
                tokens.border_focused
            }
        } else {
            tokens.border
        };
        let replace_border = if self.find_focus_replace {
            tokens.border_focused
        } else {
            tokens.border
        };

        let f_btn = 28.0 * s;
        let f_ic = 15.5 * s;
        let inline_opt = |id: &'static str,
                          svg: &'static [u8],
                          size_px: f32,
                          active: bool,
                          tooltip: &'static str| {
            div()
                .id(id)
                .w(px(24.0 * s))
                .h(px(24.0 * s))
                .flex_shrink_0()
                .rounded(px(4.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(active, |el| el.bg(tokens.accent_wash))
                .hover(move |st| st.bg(tokens.ghost_hover))
                .tooltip(move |window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(tooltip).build(window, cx)
                })
                .child(zed_icon(
                    svg,
                    size_px,
                    if active {
                        tokens.icon_accent
                    } else {
                        tokens.icon_muted
                    },
                ))
        };

        Some(
            div()
                .id("zpad-find-bar")
                .test_support()
                .w_full()
                .flex_shrink_0()
                .px(px(12.0 * s))
                .py(px(8.0 * s))
                .bg(tokens.toolbar_bg)
                .border_b_1()
                .border_color(tokens.border_variant)
                .flex()
                .flex_col()
                .gap(px(6.0 * s))
                .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    match event.keystroke.key.as_str() {
                        "escape" => {
                            cx.stop_propagation();
                            this.close_find_bar(window, cx);
                        }
                        "tab" if this.find_replace_open => {
                            cx.stop_propagation();
                            this.toggle_find_field_focus(window, cx);
                        }
                        _ => {}
                    }
                }))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(180.0))
                                .max_w(px(620.0 * s))
                                .h(px(34.0 * s))
                                .px(px(10.0 * s))
                                .rounded(px(6.0))
                                .bg(tokens.editor_bg)
                                .border_1()
                                .border_color(search_border)
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, window, cx| {
                                        this.find_focus_replace = false;
                                        this.find_input
                                            .update(cx, |inp, cx| inp.focus(window, cx));
                                    }),
                                )
                                .child(
                                    div().flex_1().min_w(px(0.0)).child(
                                        Input::new(&self.find_input)
                                            .appearance(false)
                                            .bordered(false)
                                            .focus_bordered(false),
                                    ),
                                )
                                .child(
                                    inline_opt(
                                        "find-case",
                                        icons::CASE_SENSITIVE,
                                        15.5 * s,
                                        self.find_case_sensitive,
                                        "Match Case",
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.find_case_sensitive = !this.find_case_sensitive;
                                        this.sync_active_find_query(cx);
                                        cx.notify();
                                    }))
                                    .test_support(),
                                )
                                .child(
                                    inline_opt(
                                        "find-word",
                                        icons::WHOLE_WORD,
                                        15.5 * s,
                                        self.find_whole_word,
                                        "Whole Word",
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.find_whole_word = !this.find_whole_word;
                                        this.sync_active_find_query(cx);
                                        cx.notify();
                                    }))
                                    .test_support(),
                                )
                                .child(
                                    inline_opt(
                                        "find-regex",
                                        icons::REGEX,
                                        15.5 * s,
                                        self.find_regex,
                                        "Regular Expression",
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.find_regex = !this.find_regex;
                                        this.sync_active_find_query(cx);
                                        cx.notify();
                                    }))
                                    .test_support(),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap(px(3.0 * s))
                                .child(
                                    icon_btn(
                                        "find-replace-toggle",
                                        icons::REPLACE,
                                        f_ic,
                                        f_btn,
                                        self.find_replace_open,
                                        true,
                                        tokens,
                                        "Toggle Replace (Ctrl+H)",
                                    )
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.toggle_find_replace_row(window, cx);
                                    }))
                                    .test_support(),
                                )
                                .child(
                                    div()
                                        .w(px(1.0))
                                        .h(px(18.0 * s))
                                        .mx(px(4.0))
                                        .bg(tokens.border_variant),
                                )
                                .child(
                                    icon_btn(
                                        "find-prev",
                                        icons::CHEVRON_LEFT,
                                        f_ic,
                                        f_btn,
                                        false,
                                        false,
                                        tokens,
                                        "Previous Match (Shift+Enter)",
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.find_prev(cx);
                                    }))
                                    .test_support(),
                                )
                                .child(
                                    icon_btn(
                                        "find-next",
                                        icons::CHEVRON_RIGHT,
                                        f_ic,
                                        f_btn,
                                        false,
                                        false,
                                        tokens,
                                        "Next Match (Enter)",
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.find_next(cx);
                                    }))
                                    .test_support(),
                                )
                                .child(
                                    div()
                                        .min_w(px(42.0 * s))
                                        .pl(px(4.0))
                                        .font_family(mono_font)
                                        .text_size(px(12.5 * s))
                                        .text_color(count_color)
                                        .child(count_text),
                                ),
                        )
                        .child(div().flex_1())
                        .child(
                            icon_btn(
                                "find-close",
                                icons::CLOSE,
                                15.0 * s,
                                f_btn,
                                false,
                                false,
                                tokens,
                                "Close Find Bar (Esc)",
                            )
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_find_bar(window, cx);
                            }))
                            .test_support(),
                        ),
                )
                .when(self.find_replace_open, |el| {
                    el.child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .gap(px(8.0 * s))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(180.0))
                                    .max_w(px(620.0 * s))
                                    .h(px(34.0 * s))
                                    .px(px(10.0 * s))
                                    .rounded(px(6.0))
                                    .bg(tokens.editor_bg)
                                    .border_1()
                                    .border_color(replace_border)
                                    .flex()
                                    .items_center()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, window, cx| {
                                            this.find_focus_replace = true;
                                            this.replace_input
                                                .update(cx, |inp, cx| inp.focus(window, cx));
                                        }),
                                    )
                                    .child(
                                        div().flex_1().min_w(px(0.0)).child(
                                            Input::new(&self.replace_input)
                                                .appearance(false)
                                                .bordered(false)
                                                .focus_bordered(false),
                                        ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .gap(px(3.0 * s))
                                    .child(
                                        icon_btn(
                                            "find-replace-next",
                                            icons::REPLACE_NEXT,
                                            f_ic,
                                            f_btn,
                                            false,
                                            false,
                                            tokens,
                                            "Replace Next (Enter)",
                                        )
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.replace_current_match(window, cx);
                                        }))
                                        .test_support(),
                                    )
                                    .child(
                                        icon_btn(
                                            "find-replace-all",
                                            icons::REPLACE_ALL,
                                            f_ic,
                                            f_btn,
                                            false,
                                            false,
                                            tokens,
                                            "Replace All",
                                        )
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.replace_all_matches(window, cx);
                                        }))
                                        .test_support(),
                                    ),
                            )
                            .child(div().flex_1()),
                    )
                })
                .into_any_element(),
        )
    }

    fn render_update_banner(
        &self,
        s: f32,
        tokens: ZedTokens,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        if self.update_dismissed {
            return None;
        }
        let (message, show_notes, show_download, show_install, is_busy) = match &self.update_state {
            crate::workspace::UpdateState::Available(info) => (
                format!("Z Pad v{} is available.", info.version),
                !info.html_url.is_empty(),
                true,
                false,
                false,
            ),
            crate::workspace::UpdateState::Downloading(info) => (
                format!("Downloading and verifying Z Pad v{}…", info.version),
                false,
                false,
                false,
                true,
            ),
            crate::workspace::UpdateState::ReadyToInstall { info, .. } => (
                format!("Z Pad v{} is verified and ready to install.", info.version),
                false,
                false,
                true,
                false,
            ),
            _ => return None,
        };

        Some(
            div()
                .id("update-banner")
                .px(px(14.0 * s))
                .py(px(7.0 * s))
                .bg(tokens.accent_wash)
                .border_b_1()
                .border_color(tokens.border)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(7.0))
                        .min_w(px(0.0))
                        .child(zed_icon(icons::INFO, 13.5, tokens.text_accent))
                        .child(
                            div()
                                .min_w(px(0.0))
                                .truncate()
                                .text_size(px(12.0))
                                .text_color(tokens.text)
                                .child(message),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .when(show_notes, |el| {
                            el.child(
                                Button::new("upd-notes")
                                    .outline()
                                    .xsmall()
                                    .label("Release Notes")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open_update_release_notes(cx);
                                    })),
                            )
                        })
                        .when(!is_busy, |el| {
                            el.child(
                                Button::new("upd-later")
                                    .ghost()
                                    .xsmall()
                                    .label("Later")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.dismiss_update_banner(cx);
                                    })),
                            )
                        })
                        .when(show_download, |el| {
                            el.child(
                                Button::new("upd-download")
                                    .primary()
                                    .xsmall()
                                    .label("Download Update")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.download_update(cx);
                                    })),
                            )
                        })
                        .when(show_install, |el| {
                            el.child(
                                Button::new("upd-install")
                                    .primary()
                                    .xsmall()
                                    .label("Install & Restart")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.install_update_and_restart(window, cx);
                                    })),
                            )
                        }),
                )
                .into_any_element(),
        )
    }

    fn render_banners(
        &self,
        s: f32,
        tokens: ZedTokens,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let tab = self.active_tab()?;

        if tab.conflict {
            return Some(
                div()
                    .px(px(14.0 * s))
                    .py(px(8.0 * s))
                    .bg(tokens.error_bg)
                    .border_b_1()
                    .border_color(tokens.error_border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.0))
                            .min_w(px(0.0))
                            .child(zed_icon(icons::ALERT, 13.5, tokens.error))
                            .child(
                                div()
                                    .min_w(px(0.0))
                                    .truncate()
                                    .text_size(px(12.0))
                                    .text_color(tokens.text)
                                    .child("File modified on disk with unsaved local edits."),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                Button::new("bn-reload")
                                    .outline()
                                    .xsmall()
                                    .label("Reload")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.reload_active_from_disk(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("bn-save-as")
                                    .outline()
                                    .xsmall()
                                    .label("Save As")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.save_active_as(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("bn-keep")
                                    .primary()
                                    .xsmall()
                                    .label("Keep Mine")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        if let Some(t) = this.active_tab_mut() {
                                            t.conflict = false;
                                            t.stale = false;
                                            if let Some(p) = t.meta.file_path.clone() {
                                                t.meta.synced_mtime =
                                                    zpad_storage::file_mtime_ms(&p);
                                            }
                                        }
                                        this.save_active(window, cx);
                                    })),
                            ),
                    )
                    .into_any_element(),
            );
        }

        if tab.meta.decoded_lossy {
            return Some(
                div()
                    .px(px(12.0))
                    .py(px(6.0))
                    .bg(tokens.warning_bg)
                    .border_b_1()
                    .border_color(tokens.warning_border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.0))
                            .min_w(px(0.0))
                            .child(zed_icon(icons::INFO, 13.5, tokens.warning))
                            .child(
                                div()
                                    .min_w(px(0.0))
                                    .truncate()
                                    .text_size(px(12.0))
                                    .text_color(tokens.text)
                                    .child("Read-only: lossy byte decoding detected. Use Save As to re-encode."),
                            ),
                    )
                    .child(
                        div().flex_shrink_0().child(
                            Button::new("bn-lossy-save-as")
                                .primary()
                                .xsmall()
                                .label("Save As…")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.save_active_as(window, cx);
                                })),
                        ),
                    )
                    .into_any_element(),
            );
        }

        None
    }

    fn render_main_area(
        &self,
        win_w: f32,
        tokens: ZedTokens,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let Some(tab) = self.active_tab() else {
            return div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(10.0))
                .bg(tokens.editor_bg)
                .child(zed_icon(icons::ZPAD_MARK, 32.0, tokens.border))
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(tokens.text_muted)
                        .child("No open item"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(16.0))
                        .pt(px(4.0))
                        .child(
                            div()
                                .id("empty-new")
                                .px(px(8.0))
                                .py(px(4.0))
                                .rounded(px(4.0))
                                .cursor_pointer()
                                .text_size(px(12.0))
                                .text_color(tokens.text_accent)
                                .hover(move |s| s.bg(tokens.ghost_hover))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.new_note(window, cx);
                                }))
                                .child("New Note  Ctrl+N"),
                        )
                        .child(
                            div()
                                .id("empty-open")
                                .px(px(8.0))
                                .py(px(4.0))
                                .rounded(px(4.0))
                                .cursor_pointer()
                                .text_size(px(12.0))
                                .text_color(tokens.text_muted)
                                .hover(move |s| s.bg(tokens.ghost_hover).text_color(tokens.text))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_file_dialog(window, cx);
                                }))
                                .child("Open File  Ctrl+O"),
                        ),
                )
                .into_any_element();
        };

        if tab.meta.view_mode == ViewMode::Preview && tab.meta.can_preview() {
            let tab_id = tab.meta.id;
            let markdown = tab.editor.read(cx).value();
            let base_dir = tab
                .meta
                .file_path
                .as_deref()
                .and_then(|p| p.parent())
                .map(Path::to_path_buf);
            let entity = cx.entity();
            let copy_entity = entity.clone();

            let s = self.ui_scale();
            // Scale directly with `ui_scale` (`~1.158` at default 22px UI) so body prose and
            // code blocks read comfortably alongside the 18.5px editor font.
            let u = s;
            let rem_root = 16.0 * s;
            let body_size = 18.0 * u;
            let max_measure = 820.0 * u;
            let side_gutter = if win_w > 640.0 {
                36.0 * u
            } else {
                20.0 * u
            };
            let scroll_handle = window
                .use_keyed_state(
                    ("md-preview-scroll", tab_id.0.as_u128() as u64),
                    cx,
                    |_, _| ScrollHandle::new(),
                )
                .read(cx)
                .clone();

            let palette = PreviewPalette::for_theme(
                self.settings.theme_preset,
                tokens,
                cx.theme().selection,
            );
            let ui_font =
                SharedString::from(crate::normalize_ui_font(&self.settings.ui_font_family));
            let mono_font = SharedString::from(self.settings.mono_font_family.clone());

            // Symmetric padding — corner language/copy actions float without reserving a top row.
            let mut code_block = StyleRefinement::default()
                .bg(palette.code_bg)
                .border_1()
                .border_color(palette.border)
                .rounded(px(8.0))
                .px(px(16.0 * u))
                .py(px(14.0 * u))
                .font_family(mono_font.clone())
                .text_size(px(14.0 * u))
                .line_height(relative(1.6));
            code_block.overflow.x = Some(gpui_kit::Overflow::Scroll);
            code_block.text.white_space = Some(WhiteSpace::Nowrap);

            let inline_code_style = StyleRefinement::default()
                .bg(palette.inline_code_bg)
                .border_1()
                .border_color(palette.border)
                .rounded(px(6.0))
                .px(px(5.0 * u))
                .py(px(1.0 * u))
                .font_family(mono_font.clone())
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(14.5 * u))
                .text_color(palette.text);

            let list_style = StyleRefinement::default().text_color(palette.marker);

            let blockquote_style = StyleRefinement::default()
                .border_l_2()
                .border_color(palette.border)
                .pl(px(18.0 * u))
                .py(px(2.0 * u))
                .text_color(palette.muted);

            let mut table = StyleRefinement::default()
                .border_1()
                .border_color(palette.border)
                .rounded(px(8.0));
            table.overflow.x = Some(gpui_kit::Overflow::Scroll);

            let table_head = StyleRefinement::default()
                .bg(palette.table_head_bg)
                .text_color(palette.text)
                .font_weight(FontWeight::MEDIUM);

            let table_cell = StyleRefinement::default()
                .px(px(18.0 * u))
                .py(px(12.0 * u))
                .text_size(px(15.5 * u))
                .line_height(relative(1.45));

            let tv_style = TextViewStyle::default()
                .with_foreground(palette.text)
                .with_muted_foreground(palette.muted)
                .with_link(palette.link)
                .with_link_hover(palette.link_hover)
                .with_selection(palette.selection)
                .with_code_background(palette.code_bg)
                .with_border(palette.border)
                .with_paragraph_gap(rems((22.0 * u) / rem_root))
                .with_strong(HighlightStyle {
                    font_weight: Some(FontWeight::MEDIUM),
                    ..Default::default()
                })
                .with_heading(move |level| {
                    let (size, leading, weight, pb) = match level {
                        1 => (38.0 * u, 1.15, FontWeight::MEDIUM, 16.0 * u),
                        2 => (27.0 * u, 1.18, FontWeight::NORMAL, 12.0 * u),
                        3 => (22.5 * u, 1.22, FontWeight::NORMAL, 10.0 * u),
                        4 => (19.0 * u, 1.3, FontWeight::MEDIUM, 8.0 * u),
                        5 => (16.5 * u, 1.4, FontWeight::MEDIUM, 6.0 * u),
                        _ => (14.5 * u, 1.4, FontWeight::MEDIUM, 6.0 * u),
                    };
                    StyleRefinement::default()
                        .text_size(px(size))
                        .line_height(relative(leading))
                        .font_weight(weight)
                        .pb(px(pb))
                })
                .with_code_block(code_block)
                .with_inline_code(HighlightStyle {
                    background_color: Some(palette.inline_code_bg),
                    color: Some(palette.text),
                    ..Default::default()
                })
                .with_inline_code_style(inline_code_style)
                .with_list_style(list_style)
                .with_blockquote_style(blockquote_style)
                .with_table(table)
                .with_table_head(table_head)
                .with_table_cell(table_cell)
                .with_table_row_hover(palette.table_hover)
                .with_dark(palette.is_dark);

            let code_block_plugin = CodeBlockPlugin {
                palette,
                scale: u,
                ui_font: ui_font.clone(),
                mono_font: mono_font.clone(),
                highlight_theme: cx.theme().highlight_theme.clone(),
                workspace: copy_entity,
            };
            let frontmatter_plugin = FrontmatterTablePlugin {
                palette,
                scale: u,
                ui_font: ui_font.clone(),
            };
            return div()
                .id(("md-preview", tab_id.0.as_u128() as u64))
                .relative()
                .size_full()
                .bg(palette.canvas_bg)
                .child(
                    // Scroll viewport spans the full preview width so wheel events
                    // work over the blank side margins as well as the centered column.
                    div()
                        .id(("md-preview-viewport", tab_id.0.as_u128() as u64))
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&scroll_handle)
                        .flex()
                        .flex_col()
                        .items_center()
                        .child(
                            div()
                                .flex_none()
                                .w_full()
                                .max_w(px(max_measure))
                                .px(px(side_gutter))
                                .pt(px(36.0 * u))
                                .pb(px(64.0 * u))
                                .child(
                                    TextView::markdown(
                                        ("md-view", tab_id.0.as_u128() as u64),
                                        markdown,
                                    )
                                    .w_full()
                                    .font_family(ui_font)
                                    .text_size(px(body_size))
                                    .line_height(relative(1.58))
                                    .text_color(palette.text)
                                    .selectable(true)
                                    .scrollable(false)
                                    .style(tv_style)
                                    .markdown_extensions(MarkdownExtensions::default().frontmatter())
                                    .plugin(frontmatter_plugin)
                                    .plugin(code_block_plugin)
                                    .image_source(move |uri| {
                                        resolve_markdown_image(base_dir.as_deref(), uri)
                                    })
                                    .on_task_toggle(move |ev, window, cx| {
                                        let marker = ev.marker_range();
                                        let checked = ev.checked();
                                        entity.update(cx, |ws, cx| {
                                            ws.toggle_preview_task(
                                                tab_id, marker, checked, window, cx,
                                            );
                                        });
                                    }),
                                ),
                        ),
                )
                .child(
                    div().absolute().inset_0().child(
                        Scrollbar::vertical(&scroll_handle)
                            .id(("md-preview-scrollbar", tab_id.0.as_u128() as u64))
                            .viewport_from_layout(),
                    ),
                )
                .into_any_element();
        }

        let gutter = GutterStyle::default()
            .with_gap(px(16.0))
            .with_line_number_color(tokens.line_number)
            .with_active_line_number_color(tokens.active_line_number)
            .with_line_number_font_size(px((self.settings.font_size - 1.0).max(10.0)));

        let active_id = tab.meta.id;
        div()
            .size_full()
            .bg(tokens.editor_bg)
            .pt(px(4.0))
            .capture_action(cx.listener(move |_this, _: &LearnSpelling, window, cx| {
                let weak = cx.entity().downgrade();
                window.defer(cx, move |_, cx| {
                    let _ = weak.update(cx, |ws, cx| {
                        ws.refresh_tab_spell_check(active_id, cx);
                        cx.notify();
                    });
                });
            }))
            .child(
                Editor::new(&tab.editor)
                    .gutter_style(gutter)
                    .w_full()
                    .h_full()
                    .appearance(false)
                    .bordered(false)
                    .text_size(px(self.settings.font_size))
                    .font_family(SharedString::from(self.settings.mono_font_family.clone()))
                    .readonly(tab.meta.decoded_lossy),
            )
            .into_any_element()
    }

    /// Minimal VS Code / Zed hybrid StatusBar (`28px * s`).
    /// Left: optional warning/dirty text (`Conflict` / `Read-only` / `Modified`, no dot) and transient flash messages.
    /// Right: zoom badges (when off default), `Ln X, Col Y`, word count, and language picker.
    fn render_status_bar(
        &self,
        win_w: f32,
        s: f32,
        tokens: ZedTokens,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let compact = win_w < 700.0;
        let show_words = win_w >= 820.0;

        let (
            cursor_text,
            words_text,
            lang_id,
            lang_label,
            is_lossy,
            is_dirty,
            conflict,
        ) = if let Some(tab) = self.active_tab() {
            let state = tab.editor.read(cx);
            let pos = state.cursor_position();
            let val = state.value();
            let wc = val.split_whitespace().count();
            let words_text = if wc == 1 {
                "1 word".to_string()
            } else {
                format!("{} words", format_number_commas(wc))
            };
            let lang = tab.meta.effective_language();
            (
                format!("Ln {}, Col {}", pos.line + 1, pos.character + 1),
                words_text,
                lang,
                lang.display_name(),
                tab.meta.decoded_lossy,
                tab.meta.is_dirty,
                tab.conflict,
            )
        } else {
            (
                "Ln 1, Col 1".to_string(),
                "0 words".to_string(),
                LanguageId::PlainText,
                "Plain Text",
                false,
                false,
                false,
            )
        };

        let status_badge = if conflict {
            Some(("Conflict", tokens.error))
        } else if is_lossy {
            Some(("Read-only", tokens.warning))
        } else if is_dirty {
            Some(("Modified", tokens.modified))
        } else {
            None
        };

        let status_msg = self.status_flash.clone().unwrap_or_default();
        let default_font_size = zpad_core::Settings::default().font_size;
        let show_zoom = (self.settings.font_size - default_font_size).abs() > 0.1;
        let default_ui_size = zpad_core::Settings::default().ui_font_size;
        let show_ui_zoom = (self.settings.ui_font_size - default_ui_size).abs() > 0.1;
        let (lang_svg, _) = file_icon_spec(lang_id, true, tokens);
        let item_h = 22.0 * s;
        let text_sz = 12.5 * s;

        let sb_item = |id: &'static str, label: String, color: gpui_kit::Hsla| {
            div()
                .id(id)
                .h(px(item_h))
                .px(px(7.0 * s))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .gap(px(5.0 * s))
                .cursor_pointer()
                .text_size(px(text_sz))
                .line_height(px(16.0 * s))
                .text_color(color)
                .hover(move |st| st.bg(tokens.ghost_hover).text_color(tokens.text))
                .child(label)
        };

        let sep = || {
            div()
                .w(px(1.0))
                .h(px(14.0 * s))
                .mx(px(4.0 * s))
                .bg(tokens.border)
        };

        div()
            .id("zpad-status-bar")
            .h(px(28.0 * s))
            .w_full()
            .flex_shrink_0()
            .px(px(10.0 * s))
            .bg(tokens.status_bar_bg)
            .border_t_1()
            .border_color(tokens.border)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0 * s))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0 * s))
                    .when_some(status_badge, |el, (label, color)| {
                        el.child(
                            div()
                                .flex_shrink_0()
                                .px(px(2.0 * s))
                                .text_size(px(text_sz))
                                .line_height(px(16.0 * s))
                                .text_color(color)
                                .child(label),
                        )
                    })
                    .when(!status_msg.is_empty(), |el| {
                        el.child(
                            div()
                                .min_w(px(0.0))
                                .truncate()
                                .text_size(px(text_sz))
                                .line_height(px(16.0 * s))
                                .text_color(tokens.text)
                                .child(status_msg),
                        )
                    }),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(2.0 * s))
                    .when(show_ui_zoom && !compact, |el| {
                        el.child(
                            sb_item(
                                "sb-ui-zoom",
                                format!("UI {:.0}px", self.settings.ui_font_size),
                                tokens.text_accent,
                            )
                            .tooltip(|window, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(
                                    "Reset UI Size (Ctrl+Shift+0)",
                                )
                                .build(window, cx)
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.adjust_ui_zoom(0.0, true, cx);
                            }))
                            .test_support(),
                        )
                    })
                    .when(show_zoom && !compact, |el| {
                        el.child(
                            sb_item(
                                "sb-zoom",
                                format!("{:.1}px", self.settings.font_size),
                                tokens.text_accent,
                            )
                            .tooltip(|window, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(
                                    "Reset Editor Zoom (Ctrl+0)",
                                )
                                .build(window, cx)
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.adjust_zoom(0.0, true, cx);
                            })),
                        )
                    })
                    .child(
                        sb_item("sb-cursor", cursor_text, tokens.text_muted)
                            .tooltip(|window, cx| {
                                gpui_kit::component::tooltip::Tooltip::new("Go to Line (Ctrl+G)")
                                    .build(window, cx)
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_palette(PaletteKind::GoToLine, window, cx);
                            }))
                            .test_support(),
                    )
                    .when(show_words, |el| {
                        el.child(
                            div()
                                .px(px(6.0 * s))
                                .text_size(px(text_sz))
                                .line_height(px(16.0 * s))
                                .text_color(tokens.text_muted)
                                .child(words_text),
                        )
                    })
                    .when(!compact, |el| el.child(sep()))
                    .child(
                        div()
                            .id("sb-lang")
                            .test_support()
                            .h(px(item_h))
                            .px(px(7.0 * s))
                            .rounded(px(4.0))
                            .flex()
                            .items_center()
                            .gap(px(5.0 * s))
                            .cursor_pointer()
                            .text_size(px(text_sz))
                            .text_color(tokens.text_muted)
                            .hover(move |st| st.bg(tokens.ghost_hover).text_color(tokens.text))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_palette(PaletteKind::Languages, window, cx);
                            }))
                            .child(zed_icon(lang_svg, 13.0 * s, tokens.icon_muted))
                            .child(lang_label),
                    ),
            )
            .into_any_element()
    }

    fn render_close_confirm_overlay(
        &self,
        s: f32,
        tokens: ZedTokens,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let confirm = self.close_confirm.as_ref()?;
        let count = confirm.items.len();
        let is_quit = !matches!(
            confirm.action,
            crate::workspace::CloseConfirmAction::CloseTabs(_)
        );
        let any_saveable = confirm.items.iter().any(|i| i.can_save);
        let any_blocked = confirm.items.iter().any(|i| !i.can_save);
        let heading = match (is_quit, count) {
            (true, 1) => "Save changes before quitting?",
            (true, _) => "Save changes to files before quitting?",
            (false, 1) => "Save changes before closing?",
            (false, _) => "Save changes to files before closing?",
        };
        let subtitle = if any_blocked {
            "Conflicted or read-only files cannot be overwritten automatically. External files remain untouched if you discard."
        } else if is_quit {
            "Your changes will be lost if you quit without saving."
        } else {
            "Your changes will be lost if you close without saving."
        };
        let discard_label = if is_quit {
            "Don't Save & Quit"
        } else {
            "Don't Save"
        };
        let save_label = if count == 1 { "Save" } else { "Save All" };

        let mut list = div()
            .id("quit-confirm-list")
            .max_h(px(220.0 * s))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(6.0 * s));

        for (ix, item) in confirm.items.iter().enumerate() {
            let (bg, border, reason_color) = if item.can_save {
                (tokens.warning_bg, tokens.warning_border, tokens.warning)
            } else {
                (tokens.error_bg, tokens.error_border, tokens.error)
            };
            list = list.child(
                div()
                    .id(("quit-issue", ix))
                    .px(px(10.0 * s))
                    .py(px(7.0 * s))
                    .rounded(px(5.0))
                    .bg(bg)
                    .border_1()
                    .border_color(border)
                    .flex()
                    .flex_col()
                    .gap(px(2.0 * s))
                    .child(
                        div()
                            .text_size(px(13.0 * s))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(tokens.text)
                            .truncate()
                            .child(item.title.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(11.5 * s))
                            .text_color(reason_color)
                            .truncate()
                            .child(item.reason.clone()),
                    ),
            );
        }

        Some(
            div()
                .absolute()
                .inset_0()
                .bg(tokens.overlay_bg)
                .flex()
                .items_start()
                .justify_center()
                .pt(px(96.0))
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
                    this.cancel_close_confirm(window, cx);
                }))
                .child(
                    div()
                        .id("quit-confirm-modal")
                        .test_support()
                        .w(px(460.0 * s))
                        .max_w(relative(0.92))
                        .p(px(16.0 * s))
                        .rounded(px(8.0))
                        .bg(tokens.elevated_surface_bg)
                        .border_1()
                        .border_color(tokens.border)
                        .shadow_lg()
                        .flex()
                        .flex_col()
                        .gap(px(12.0 * s))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                            if event.keystroke.key.as_str() == "escape" {
                                cx.stop_propagation();
                                this.cancel_close_confirm(window, cx);
                            }
                        }))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.0 * s))
                                .child(
                                    div()
                                        .text_size(px(14.5 * s))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(tokens.text)
                                        .child(heading),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.5 * s))
                                        .text_color(tokens.text_muted)
                                        .child(subtitle),
                                ),
                        )
                        .child(list)
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap(px(8.0 * s))
                                .pt(px(4.0 * s))
                                .child(
                                    Button::new("qc-cancel")
                                        .ghost()
                                        .small()
                                        .label("Cancel")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.cancel_close_confirm(window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("qc-discard")
                                        .danger()
                                        .small()
                                        .label(discard_label)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.confirm_discard_and_proceed(window, cx);
                                        })),
                                )
                                .when(any_saveable, |el| {
                                    el.child(
                                        Button::new("qc-save")
                                            .primary()
                                            .small()
                                            .label(save_label)
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.confirm_save_and_proceed(window, cx);
                                            })),
                                    )
                                }),
                        ),
                )
                .into_any_element(),
        )
    }

    /// Authentic 1:1 Zed floating command palette / file finder / pickers:
    /// - Minimal dim backdrop so editor context stays visible
    /// - `elevated_surface_bg` + crisp 1px `border` + subtle elevation shadow
    /// - Tight single-line rows (`30px`) with flat `element_selected` highlight (no bordered cards)
    /// - Clean lowercase keybinding hints aligned right
    fn render_palette_overlay(
        &self,
        s: f32,
        tokens: ZedTokens,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let kind = self.palette?;
        let mono_font = SharedString::from(self.settings.mono_font_family.clone());

        if kind == PaletteKind::GoToLine {
            let line_count = self.active_line_count(cx);
            let raw = self.palette_input.read(cx).value().to_string();
            let hint = match zpad_core::parse_line_col(&raw, line_count) {
                Some((l, c)) => format!("Jump to line {l}, column {c} (1–{line_count})"),
                None if raw.trim().is_empty() => format!("Lines 1–{line_count} · type line or line:col"),
                None => "Invalid format · use line or line:col".to_string(),
            };
            let hint_color = if raw.trim().is_empty()
                || zpad_core::parse_line_col(&raw, line_count).is_some()
            {
                tokens.text_muted
            } else {
                tokens.error
            };
            return Some(
                div()
                    .absolute()
                    .inset_0()
                    .bg(tokens.overlay_bg)
                    .flex()
                    .items_start()
                    .justify_center()
                    .pt(px(84.0))
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
                        this.palette = None;
                        this.focus_active_editor(window, cx);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .id("goto-line-modal")
                            .test_support()
                            .w(px(420.0 * s))
                            .max_w(relative(0.92))
                            .rounded(px(8.0))
                            .bg(tokens.elevated_surface_bg)
                            .border_1()
                            .border_color(tokens.border)
                            .shadow_lg()
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .capture_key_down(cx.listener(
                                |this, event: &KeyDownEvent, window, cx| {
                                    if event.keystroke.key.as_str() == "escape" {
                                        cx.stop_propagation();
                                        this.palette = None;
                                        this.focus_active_editor(window, cx);
                                        cx.notify();
                                    }
                                },
                            ))
                            .child(
                                div()
                                    .h(px(44.0 * s))
                                    .px(px(14.0 * s))
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0 * s))
                                    .border_b_1()
                                    .border_color(tokens.border_variant)
                                    .child(zed_icon(icons::HASH, 15.0 * s, tokens.icon_muted))
                                    .child(
                                        div().flex_1().min_w(px(0.0)).child(
                                            Input::new(&self.palette_input)
                                                .appearance(false)
                                                .bordered(false)
                                                .focus_bordered(false)
                                                .text_size(px(14.0 * s)),
                                        ),
                                    ),
                            )
                            .child(
                                div()
                                    .h(px(30.0 * s))
                                    .px(px(14.0 * s))
                                    .bg(tokens.status_bar_bg)
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .text_size(px(11.5 * s))
                                    .child(div().text_color(hint_color).child(hint))
                                    .child(
                                        div()
                                            .font_family(mono_font)
                                            .text_color(tokens.text_placeholder)
                                            .child("enter jump · esc"),
                                    ),
                            ),
                    )
                    .into_any_element(),
            );
        }

        if kind == PaletteKind::RenameMeta {
            let live_tags: Vec<String> = self
                .rename_tags_input
                .read(cx)
                .value()
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
            let has_tags = !live_tags.is_empty();
            let note_kind = if self.active_tab().is_some_and(|t| t.meta.is_file_backed()) {
                "Display title and tags for file tab"
            } else {
                "Title and tags for internal note"
            };

            return Some(
                div()
                    .absolute()
                    .inset_0()
                    .bg(tokens.overlay_bg)
                    .flex()
                    .items_start()
                    .justify_center()
                    .pt(px(84.0))
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
                        this.palette = None;
                        this.focus_active_editor(window, cx);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .id("rename-modal")
                            .test_support()
                            .w(px(480.0 * s))
                            .max_w(relative(0.92))
                            .rounded(px(8.0))
                            .bg(tokens.elevated_surface_bg)
                            .border_1()
                            .border_color(tokens.border)
                            .shadow_lg()
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .capture_key_down(cx.listener(
                                |this, event: &KeyDownEvent, window, cx| {
                                    match event.keystroke.key.as_str() {
                                        "tab" => {
                                            cx.stop_propagation();
                                            this.toggle_rename_field_focus(window, cx);
                                        }
                                        "escape" => {
                                            cx.stop_propagation();
                                            this.palette = None;
                                            this.focus_active_editor(window, cx);
                                            cx.notify();
                                        }
                                        _ => {}
                                    }
                                },
                            ))
                            .child(
                                div()
                                    .px(px(14.0))
                                    .py(px(10.0))
                                    .border_b_1()
                                    .border_color(tokens.border_variant)
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(1.0))
                                            .child(
                                                div()
                                                    .text_size(px(13.0))
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(tokens.text)
                                                    .child("Rename & Tags"),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.5))
                                                    .text_color(tokens.text_muted)
                                                    .child(note_kind),
                                            ),
                                    )
                                    .child(
                                        icon_btn(
                                            "rm-close",
                                            icons::CLOSE,
                                            15.0 * s,
                                            26.0 * s,
                                            false,
                                            false,
                                            tokens,
                                            "Close (Esc)",
                                        )
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.palette = None;
                                            this.focus_active_editor(window, cx);
                                            cx.notify();
                                        })),
                                    ),
                            )
                            .child(
                                div()
                                    .p(px(14.0))
                                    .flex()
                                    .flex_col()
                                    .gap(px(12.0))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(5.0))
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .text_color(tokens.text_muted)
                                                    .child("Title"),
                                            )
                                            .child(Input::new(&self.rename_title_input)),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(5.0))
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .text_color(tokens.text_muted)
                                                    .child("Tags"),
                                            )
                                            .child(Input::new(&self.rename_tags_input))
                                            .when(has_tags, |el| {
                                                el.child(
                                                    div()
                                                        .flex()
                                                        .flex_wrap()
                                                        .gap(px(4.0))
                                                        .pt(px(2.0))
                                                        .children(live_tags.into_iter().map(
                                                            |tag| {
                                                                div()
                                                                    .px(px(6.0))
                                                                    .py(px(1.5))
                                                                    .rounded(px(3.0))
                                                                    .bg(tokens.element_hover)
                                                                    .text_size(px(11.0))
                                                                    .text_color(tokens.text_muted)
                                                                    .child(format!("#{tag}"))
                                                            },
                                                        )),
                                                )
                                            })
                                            .when(!has_tags, |el| {
                                                el.child(
                                                    div()
                                                        .text_size(px(11.0))
                                                        .text_color(tokens.text_placeholder)
                                                        .child("Comma-separated tags (e.g. work, notes)"),
                                                )
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .px(px(14.0))
                                    .py(px(9.0))
                                    .border_t_1()
                                    .border_color(tokens.border_variant)
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .font_family(mono_font)
                                            .text_size(px(11.0))
                                            .text_color(tokens.text_placeholder)
                                            .child("tab switch  ·  enter save"),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.0))
                                            .child(
                                                Button::new("rm-cancel")
                                                    .outline()
                                                    .small()
                                                    .border_1()
                                                    .border_color(tokens.border)
                                                    .label("Cancel")
                                                    .on_click(cx.listener(
                                                        |this, _, window, cx| {
                                                            this.palette = None;
                                                            this.focus_active_editor(window, cx);
                                                            cx.notify();
                                                        },
                                                    )),
                                            )
                                            .child(
                                                Button::new("rm-save")
                                                    .primary()
                                                    .small()
                                                    .label("Save")
                                                    .on_click(cx.listener(
                                                        |this, _, window, cx| {
                                                            this.apply_rename_meta(window, cx);
                                                        },
                                                    )),
                                            ),
                                    ),
                            ),
                    )
                    .into_any_element(),
            );
        }

        let items = self.filtered_palette_items(cx);
        let selected = self.palette_selected.min(items.len().saturating_sub(1));
        let (heading, prefix_glyph) = match kind {
            PaletteKind::Notes => ("Notes & Open Files", icons::FILE_NOTE),
            PaletteKind::Commands => ("Command Palette", icons::COMMAND),
            PaletteKind::Recent => ("Recent Files", icons::FOLDER),
            PaletteKind::Bin => ("Trash Bin · 3-day recovery", icons::TRASH),
            PaletteKind::Languages => ("Select Language", icons::FILE_CODE),
            PaletteKind::Encodings => ("Select Encoding", icons::INFO),
            PaletteKind::Eols => ("Select Line Ending", icons::REFRESH),
            PaletteKind::Themes => ("Theme Selector", icons::SETTINGS),
            PaletteKind::RenameMeta => ("Rename & Tags", icons::EDIT),
            PaletteKind::GoToLine => ("Go to Line", icons::HASH),
            PaletteKind::Outline => ("Go to Symbol", icons::SIDEBAR_LIST),
        };
        let count_label = if items.len() == 1 {
            "1 item".to_string()
        } else {
            format!("{} items", items.len())
        };

        let mut list = div()
            .id("palette-list")
            .test_support()
            .track_scroll(&self.palette_scroll)
            .max_h(px(400.0 * s))
            .overflow_y_scroll()
            .p(px(5.0 * s))
            .flex()
            .flex_col()
            .gap(px(1.0));

        if items.is_empty() {
            list = list.child(
                div()
                    .px(px(14.0))
                    .py(px(22.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.5))
                    .text_color(tokens.text_muted)
                    .child("No matches found"),
            );
        } else {
            for (idx, item) in items.into_iter().enumerate() {
                let is_sel = idx == selected;
                let item_id = item.id.clone();

                let (svg_bytes, svg_color) = if let Some(lang) = item.language
                    && matches!(kind, PaletteKind::Notes | PaletteKind::Recent)
                {
                    let is_file = matches!(item.icon, PaletteIcon::File);
                    let (s, tint) = file_icon_spec(lang, is_file, tokens);
                    (s, if is_sel || item.active { tint } else { tokens.icon_muted })
                } else {
                    (
                        palette_icon_svg(item.icon),
                        if item.active {
                            tokens.icon_accent
                        } else if is_sel {
                            tokens.icon
                        } else {
                            tokens.icon_muted
                        },
                    )
                };

                list = list.child(
                    div()
                        .id(("pal-item", idx))
                        .h(px(34.0 * s))
                        .px(px(10.0 * s))
                        .rounded(px(5.0))
                        .flex()
                        .items_center()
                        .gap(px(10.0 * s))
                        .cursor_pointer()
                        .bg(if is_sel {
                            tokens.element_selected
                        } else {
                            transparent_black()
                        })
                        .hover(move |st| {
                            if !is_sel {
                                st.bg(tokens.element_hover)
                            } else {
                                st
                            }
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.execute_palette_item(&item_id, window, cx);
                        }))
                        .child(
                            div()
                                .w(px(18.0 * s))
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(zed_icon(svg_bytes, 15.0 * s, svg_color)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .flex()
                                .items_center()
                                .gap(px(8.0 * s))
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .max_w(px(360.0 * s))
                                        .truncate()
                                        .text_size(px(13.5 * s))
                                        .font_weight(if is_sel {
                                            FontWeight::MEDIUM
                                        } else {
                                            FontWeight::NORMAL
                                        })
                                        .text_color(tokens.text)
                                        .child(item.label),
                                )
                                .when(!item.subtitle.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .truncate()
                                            .text_size(px(12.5 * s))
                                            .text_color(tokens.text_muted)
                                            .child(item.subtitle),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap(px(6.0 * s))
                                .when_some(item.badge, |el, b| {
                                    el.child(
                                        div()
                                            .text_size(px(11.5 * s))
                                            .text_color(if item.active {
                                                tokens.text_accent
                                            } else {
                                                tokens.text_placeholder
                                            })
                                            .child(b),
                                    )
                                })
                                .when_some(item.shortcut, |el, sc| {
                                    el.child(
                                        div()
                                            .font_family(mono_font.clone())
                                            .text_size(px(11.5 * s))
                                            .text_color(if is_sel {
                                                tokens.text
                                            } else {
                                                tokens.text_muted
                                            })
                                            .child(sc),
                                    )
                                }),
                        ),
                );
            }
        }

        Some(
            div()
                .absolute()
                .inset_0()
                .bg(tokens.overlay_bg)
                .flex()
                .items_start()
                .justify_center()
                .pt(px(52.0))
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
                    this.palette = None;
                    this.focus_active_editor(window, cx);
                    cx.notify();
                }))
                .child(
                    div()
                        .id("palette-card")
                        .w(px(620.0 * s))
                        .max_w(relative(0.92))
                        .rounded(px(8.0))
                        .bg(tokens.elevated_surface_bg)
                        .border_1()
                        .border_color(tokens.border)
                        .shadow_lg()
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .capture_key_down(cx.listener(
                            |this, event: &KeyDownEvent, window, cx| {
                                match event.keystroke.key.as_str() {
                                    "up" => {
                                        cx.stop_propagation();
                                        this.palette_selected =
                                            this.palette_selected.saturating_sub(1);
                                        this.palette_scroll.scroll_to_item(this.palette_selected);
                                        cx.notify();
                                    }
                                    "down" => {
                                        cx.stop_propagation();
                                        let len = this.filtered_palette_items(cx).len();
                                        if len > 0 {
                                            this.palette_selected =
                                                (this.palette_selected + 1).min(len - 1);
                                            this.palette_scroll
                                                .scroll_to_item(this.palette_selected);
                                        }
                                        cx.notify();
                                    }
                                    "delete"
                                        if this.palette == Some(PaletteKind::Bin)
                                            && !event.is_held
                                            && !event.keystroke.modifiers.control
                                            && !event.keystroke.modifiers.shift
                                            && !event.keystroke.modifiers.alt =>
                                    {
                                        cx.stop_propagation();
                                        this.delete_selected_bin_entry(cx);
                                    }
                                    "escape" => {
                                        cx.stop_propagation();
                                        this.palette = None;
                                        this.focus_active_editor(window, cx);
                                        cx.notify();
                                    }
                                    _ => {}
                                }
                            },
                        ))
                        .child(
                            div()
                                .h(px(44.0 * s))
                                .px(px(14.0 * s))
                                .border_b_1()
                                .border_color(tokens.border_variant)
                                .flex()
                                .items_center()
                                .gap(px(10.0 * s))
                                .child(zed_icon(prefix_glyph, 15.5 * s, tokens.icon_muted))
                                .child(
                                    div().flex_1().min_w(px(0.0)).child(
                                        Input::new(&self.palette_input)
                                            .appearance(false)
                                            .bordered(false)
                                            .focus_bordered(false),
                                    ),
                                ),
                        )
                        .child(list)
                        .child(
                            div()
                                .px(px(12.0 * s))
                                .py(px(7.0 * s))
                                .border_t_1()
                                .border_color(tokens.border_variant)
                                .flex()
                                .items_center()
                                .justify_between()
                                .text_size(px(12.0 * s))
                                .text_color(tokens.text_placeholder)
                                .child(format!("{heading}  ·  {count_label}"))
                                .child(
                                    div()
                                        .font_family(mono_font)
                                        .child(if kind == PaletteKind::Bin {
                                            "↑↓ move  ·  enter restore  ·  del delete  ·  esc"
                                        } else {
                                            "↑↓ move  ·  enter select  ·  esc"
                                        }),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_skill_frontmatter_table() {
        let yaml = "name: grill-with-docs\ndescription: A relentless interview to sharpen a plan or design, which also creates docs (ADR's and glossary) as we go.\ndisable-model-invocation: true";
        let table = parse_frontmatter_entries(yaml).expect("skill frontmatter");
        assert_eq!(table.entries.len(), 3);
        assert_eq!(table.entries[0].key.as_ref(), "name");
        assert_eq!(table.entries[0].value.as_ref(), "grill-with-docs");
        assert_eq!(
            table.entries[1].value.as_ref(),
            "A relentless interview to sharpen a plan or design, which also creates docs (ADR's and glossary) as we go."
        );
        assert_eq!(table.entries[2].key.as_ref(), "disable-model-invocation");
        assert_eq!(table.entries[2].value.as_ref(), "true");
    }

    #[test]
    fn parses_quoted_arrays_and_block_scalars() {
        let yaml = "title: \"Hello: world\"\nnote: 'It''s fine'\ntags: [\"alpha\", beta]\ndescription: >-\n  First line\n  second line.\nliteral: |-\n  line 1\n  line 2";
        let table = parse_frontmatter_entries(yaml).expect("extended frontmatter");
        assert_eq!(table.entries[0].value.as_ref(), "Hello: world");
        assert_eq!(table.entries[1].value.as_ref(), "It's fine");
        assert_eq!(table.entries[2].value.as_ref(), "alpha, beta");
        assert_eq!(table.entries[3].value.as_ref(), "First line second line.");
        assert_eq!(table.entries[4].value.as_ref(), "line 1\nline 2");
    }

    #[test]
    fn rejects_nested_and_unsupported_yaml_for_code_fallback() {
        for yaml in [
            "config:\n  theme: dark",
            "- name: list-item",
            "title: value # trailing comment",
            "ref: *anchor",
            "nested: [[a, b]]",
            "empty_only_comment:\n  # nope",
        ] {
            assert!(parse_frontmatter_entries(yaml).is_none(), "{yaml:?}");
        }
    }

    #[test]
    fn wrap_in_fence_handles_embedded_backticks() {
        assert_eq!(wrap_in_fence("let x = 1;"), "```\nlet x = 1;\n```");
        assert_eq!(wrap_in_fence("a\n"), "```\na\n```");
        assert_eq!(wrap_in_fence("```\ninner\n```"), "````\n```\ninner\n```\n````");
    }

    #[test]
    fn shared_highlighter_reuses_arc_per_lang_and_theme() {
        let rust = SharedString::from("rust");
        let ts = SharedString::from("typescript");
        let theme_a = Arc::new(HighlightTheme::default_dark().as_ref().clone());
        let theme_b = Arc::new(HighlightTheme::default_light().as_ref().clone());

        let h1 = shared_code_block_highlighter(&rust, &theme_a);
        let h2 = shared_code_block_highlighter(&rust, &theme_a);
        let h_ts = shared_code_block_highlighter(&ts, &theme_a);
        let h_other_theme = shared_code_block_highlighter(&rust, &theme_b);

        assert!(Arc::ptr_eq(&h1, &h2));
        assert!(!Arc::ptr_eq(&h1, &h_ts));
        assert!(!Arc::ptr_eq(&h1, &h_other_theme));

        // Dropping the theme must drop the only strong theme ref (no retain cycle).
        let weak_a = Arc::downgrade(&theme_a);
        drop(theme_a);
        assert!(weak_a.upgrade().is_none());
    }
}
