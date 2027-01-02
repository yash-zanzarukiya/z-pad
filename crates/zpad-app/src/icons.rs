//! Official Zed SVG icons copied from `zed-industries/zed/main/assets/icons/`.
//! Minimal matching stroke SVGs cover the few icons not shipped in Zed's icon pack.

use crate::zed_theme::ZedTokens;
use gpui_kit::{Hsla, Styled as _, component::Icon, px};
use zpad_core::LanguageId;

pub fn zed_icon(svg: &'static [u8], size_px: f32, color: Hsla) -> Icon {
    Icon::default().data(svg).size(px(size_px)).text_color(color)
}

// Official Zed icons (embedded from assets/icons/zed/)
pub const SEARCH: &[u8] = include_bytes!("../../../assets/icons/zed/magnifying_glass.svg");
pub const REPLACE: &[u8] = include_bytes!("../../../assets/icons/zed/replace.svg");
pub const REPLACE_NEXT: &[u8] = include_bytes!("../../../assets/icons/zed/replace_next.svg");
pub const REPLACE_ALL: &[u8] = include_bytes!("../../../assets/icons/zed/replace_all.svg");
pub const CASE_SENSITIVE: &[u8] = include_bytes!("../../../assets/icons/zed/case_sensitive.svg");
pub const WHOLE_WORD: &[u8] = include_bytes!("../../../assets/icons/zed/whole_word.svg");
pub const REGEX: &[u8] = include_bytes!("../../../assets/icons/zed/regex.svg");
pub const CHEVRON_LEFT: &[u8] = include_bytes!("../../../assets/icons/zed/chevron_left.svg");
pub const CHEVRON_RIGHT: &[u8] = include_bytes!("../../../assets/icons/zed/chevron_right.svg");
pub const CHEVRON_DOWN: &[u8] = include_bytes!("../../../assets/icons/zed/chevron_down.svg");
pub const CLOSE: &[u8] = include_bytes!("../../../assets/icons/zed/close.svg");
pub const PLUS: &[u8] = include_bytes!("../../../assets/icons/zed/plus.svg");
pub const EYE: &[u8] = include_bytes!("../../../assets/icons/zed/eye.svg");
pub const EYE_OFF: &[u8] = include_bytes!("../../../assets/icons/zed/eye_off.svg");
pub const FILE_GENERIC: &[u8] = include_bytes!("../../../assets/icons/zed/file_generic.svg");
pub const FILE_CODE: &[u8] = include_bytes!("../../../assets/icons/zed/file_code.svg");
pub const FILE_NOTE: &[u8] = include_bytes!("../../../assets/icons/zed/file_doc.svg");
pub const ESCAPE: &[u8] = include_bytes!("../../../assets/icons/zed/escape.svg");
pub const FILE_CONFIG: &[u8] = include_bytes!("../../../assets/icons/zed/file_toml.svg");
pub const FILE_MARKDOWN: &[u8] = include_bytes!("../../../assets/icons/zed/file_markdown.svg");
pub const FILE_RUST: &[u8] = include_bytes!("../../../assets/icons/zed/file_rust.svg");
pub const FOLDER: &[u8] = include_bytes!("../../../assets/icons/zed/folder.svg");
pub const FOLDER_OPEN: &[u8] = include_bytes!("../../../assets/icons/zed/folder_open.svg");
pub const PIN: &[u8] = include_bytes!("../../../assets/icons/zed/pin.svg");
pub const UNPIN: &[u8] = include_bytes!("../../../assets/icons/zed/unpin.svg");
pub const TRASH: &[u8] = include_bytes!("../../../assets/icons/zed/trash.svg");
pub const COPY: &[u8] = include_bytes!("../../../assets/icons/zed/copy.svg");
pub const CHECK: &[u8] = include_bytes!("../../../assets/icons/zed/check.svg");
pub const ALERT: &[u8] = include_bytes!("../../../assets/icons/zed/warning.svg");
pub const INFO: &[u8] = include_bytes!("../../../assets/icons/zed/info.svg");
pub const REFRESH: &[u8] = include_bytes!("../../../assets/icons/zed/rotate_cw.svg");
pub const EDIT: &[u8] = include_bytes!("../../../assets/icons/zed/pencil.svg");
pub const FILTER: &[u8] = include_bytes!("../../../assets/icons/zed/filter.svg");
pub const WRAP_TEXT: &[u8] = include_bytes!("../../../assets/icons/zed/text_wrap.svg");
pub const COMMAND: &[u8] = include_bytes!("../../../assets/icons/zed/terminal.svg");
pub const HASH: &[u8] = include_bytes!("../../../assets/icons/zed/hash.svg");
pub const SETTINGS: &[u8] = include_bytes!("../../../assets/icons/zed/settings.svg");
pub const QUIT: &[u8] = include_bytes!("../../../assets/icons/zed/exit.svg");
pub const SIDEBAR_LIST: &[u8] = include_bytes!("../../../assets/icons/zed/list_tree.svg");

// Minimal Zed-weight SVGs for items not shipped in Zed's `assets/icons/`
pub const ZPAD_MARK: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none">
  <path d="M1.65 15.05V0.95H13.15L11.85 3.85H10.55L11.4 2.1H2.8V13.9H13.2V5.95H11.85L12.35 4.85H14.35V15.05H1.65Z" fill="currentColor"/>
  <path d="M5.45 4.7H10.85L10.35 5.9L7.1 9.95H10.05L9.55 11.15H4.25L4.75 9.95L8.05 5.9H4.95L5.45 4.7Z" fill="currentColor"/>
</svg>"#;

pub const MINUS: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none">
  <path d="M3.5 8H12.5" stroke="currentColor" stroke-width="1.25" stroke-linecap="round"/>
</svg>"#;

pub const SAVE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none">
  <path d="M3 2.5H11L13.5 5V13C13.5 13.28 13.28 13.5 13 13.5H3C2.72 13.5 2.5 13.28 2.5 13V3C2.5 2.72 2.72 2.5 3 2.5Z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/>
  <path d="M5.25 2.5V5.75H10.25V2.5M5 13.5V9.25H11V13.5" stroke="currentColor" stroke-width="1.15" stroke-linejoin="round"/>
</svg>"#;

pub const SUN: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none">
  <circle cx="8" cy="8" r="2.75" stroke="currentColor" stroke-width="1.2"/>
  <path d="M8 1.75V3.1M8 12.9V14.25M1.75 8H3.1M12.9 8H14.25M3.58 3.58L4.54 4.54M11.46 11.46L12.42 12.42M12.42 3.58L11.46 4.54M4.54 11.46L3.58 12.42" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/>
</svg>"#;

pub const WHITESPACE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none">
  <path d="M6.5 13V3.25H12.25M9.5 3.25V13" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round"/>
  <path d="M6.5 3.25C4.5 3.25 3.25 4.5 3.25 6.1C3.25 7.7 4.5 8.9 6.5 8.9" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/>
</svg>"#;

pub const SPELL_CHECK: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none">
  <path d="M4.2 10.5L8 2.75L11.8 10.5M5.6 7.8H10.4" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round"/>
  <path d="M2.5 13.1C3.25 12.4 4.0 13.8 4.75 13.1C5.5 12.4 6.25 13.8 7.0 13.1C7.75 12.4 8.5 13.8 9.25 13.1C10.0 12.4 10.75 13.8 11.5 13.1C12.25 12.4 13.0 13.8 13.5 13.1" stroke="currentColor" stroke-width="1.15" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"#;

/// Two-icon tab scheme: `file_doc.svg` for internal notes, `escape.svg` for external files.
pub fn tab_icon(is_file: bool) -> &'static [u8] {
    if is_file {
        ESCAPE
    } else {
        FILE_NOTE
    }
}

pub fn file_icon_spec(lang: LanguageId, is_file: bool, tokens: ZedTokens) -> (&'static [u8], Hsla) {
    if !is_file {
        return (FILE_NOTE, tokens.icon_muted);
    }
    match lang {
        LanguageId::Markdown => (FILE_MARKDOWN, tokens.icon_markdown),
        LanguageId::Rust => (FILE_RUST, tokens.icon_rust),
        LanguageId::Json | LanguageId::Toml | LanguageId::Yaml => (FILE_CONFIG, tokens.icon_json),
        LanguageId::JavaScript
        | LanguageId::TypeScript
        | LanguageId::Tsx
        | LanguageId::Html
        | LanguageId::Css
        | LanguageId::Astro
        | LanguageId::Svelte
        | LanguageId::Python
        | LanguageId::Go
        | LanguageId::C
        | LanguageId::Cpp
        | LanguageId::CSharp
        | LanguageId::Java
        | LanguageId::Kotlin
        | LanguageId::Swift
        | LanguageId::Zig
        | LanguageId::Lua
        | LanguageId::Php
        | LanguageId::Ruby
        | LanguageId::Shell
        | LanguageId::PowerShell
        | LanguageId::Sql
        | LanguageId::GraphQL
        | LanguageId::Proto
        | LanguageId::CMake
        | LanguageId::Make
        | LanguageId::Diff => (FILE_CODE, tokens.icon_code),
        LanguageId::PlainText => (FILE_GENERIC, tokens.icon_muted),
    }
}
