use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GlobalHotkeyAction {
    ToggleWindow,
}

impl GlobalHotkeyAction {
    pub const fn display_label(self) -> &'static str {
        match self {
            Self::ToggleWindow => "Toggle window",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GlobalHotkeyChord {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub meta: bool,
    /// Canonical key token: "A".."Z", "0".."9", "F1".."F24", "Space", "Enter",
    /// "Tab", "Escape", "Backspace", "Delete", "Insert", "Home", "End", "PageUp",
    /// "PageDown", "Up", "Down", "Left", "Right", "Backquote", "Minus", "Equal",
    /// "BracketLeft", "BracketRight", "Backslash", "Semicolon", "Quote", "Comma",
    /// "Period", "Slash".
    pub key: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyParseError {
    Empty,
    MissingKey,
    MissingModifier,
    DuplicateKey(String),
    UnknownToken(String),
    ReservedChord(String),
}

impl fmt::Display for HotkeyParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "hotkey cannot be empty"),
            Self::MissingKey => write!(f, "hotkey must include a non-modifier key"),
            Self::MissingModifier => {
                write!(f, "hotkey must include at least one modifier (Ctrl, Alt, Shift, Win)")
            }
            Self::DuplicateKey(k) => write!(f, "hotkey has more than one key ('{k}')"),
            Self::UnknownToken(tok) => write!(f, "unknown hotkey token '{tok}'"),
            Self::ReservedChord(c) => write!(f, "'{c}' is reserved by Windows"),
        }
    }
}

impl std::error::Error for HotkeyParseError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyError {
    AlreadyRegistered(GlobalHotkeyChord),
    InvalidChord(String),
    PlatformUnsupported,
    OsError { code: u32, message: String },
}

impl fmt::Display for HotkeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyRegistered(chord) => {
                write!(f, "hotkey '{chord}' is already in use by another app or Windows")
            }
            Self::InvalidChord(msg) => write!(f, "invalid hotkey: {msg}"),
            Self::PlatformUnsupported => write!(f, "global hotkeys are unsupported on this OS"),
            Self::OsError { code, message } => {
                write!(f, "global hotkey OS error ({code}): {message}")
            }
        }
    }
}

impl std::error::Error for HotkeyError {}

impl GlobalHotkeyChord {
    pub const fn default_toggle() -> &'static str {
        "Alt+L"
    }

    pub const fn has_modifier(&self) -> bool {
        self.ctrl || self.alt || self.shift || self.meta
    }

    /// True for chords like `Ctrl+Alt+<letter>` that can collide with AltGr on
    /// international keyboard layouts.
    pub fn is_altgr_risk(&self) -> bool {
        self.ctrl && self.alt && !self.shift && self.key.len() == 1
    }

    pub fn is_function_key(&self) -> bool {
        let Some(rest) = self.key.strip_prefix('F') else {
            return false;
        };
        rest.parse::<u8>().is_ok_and(|n| (1..=24).contains(&n))
    }

    pub fn format_display(&self) -> String {
        let mut parts: Vec<&str> = Vec::with_capacity(5);
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.meta {
            parts.push("Win");
        }
        parts.push(&self.key);
        parts.join("+")
    }

    pub fn parse(input: &str) -> Result<Self, HotkeyParseError> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Err(HotkeyParseError::Empty);
        }

        let mut ctrl = false;
        let mut alt = false;
        let mut shift = false;
        let mut meta = false;
        let mut key: Option<String> = None;

        let sep = if trimmed.contains('+') { '+' } else { '-' };
        for raw_part in trimmed.split(sep) {
            let token = raw_part.trim();
            if token.is_empty() {
                continue;
            }
            match token.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => ctrl = true,
                "alt" | "option" => alt = true,
                "shift" => shift = true,
                "win" | "windows" | "super" | "meta" | "cmd" => meta = true,
                other => {
                    let canonical = normalize_key_token(other)
                        .ok_or_else(|| HotkeyParseError::UnknownToken(token.to_string()))?;
                    if key.is_some() {
                        return Err(HotkeyParseError::DuplicateKey(token.to_string()));
                    }
                    key = Some(canonical);
                }
            }
        }

        let Some(key) = key else {
            return Err(HotkeyParseError::MissingKey);
        };

        let chord = Self {
            ctrl,
            alt,
            shift,
            meta,
            key,
        };

        if !chord.has_modifier() && !chord.is_function_key() {
            return Err(HotkeyParseError::MissingModifier);
        }

        if (chord.ctrl && chord.alt && !chord.shift && !chord.meta && chord.key == "Delete")
            || (!chord.ctrl && !chord.alt && !chord.shift && chord.meta && chord.key == "L")
        {
            return Err(HotkeyParseError::ReservedChord(chord.format_display()));
        }

        Ok(chord)
    }
}

impl fmt::Display for GlobalHotkeyChord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.format_display())
    }
}

fn normalize_key_token(lower: &str) -> Option<String> {
    if lower.len() == 1 {
        let ch = lower.as_bytes()[0];
        if ch.is_ascii_lowercase() {
            return Some((ch.to_ascii_uppercase() as char).to_string());
        }
        if ch.is_ascii_digit() {
            return Some((ch as char).to_string());
        }
        return match ch {
            b'`' | b'~' => Some("Backquote".to_string()),
            b'_' => Some("Minus".to_string()),
            b'=' => Some("Equal".to_string()),
            b'[' => Some("BracketLeft".to_string()),
            b']' => Some("BracketRight".to_string()),
            b'\\' => Some("Backslash".to_string()),
            b';' => Some("Semicolon".to_string()),
            b'\'' => Some("Quote".to_string()),
            b',' => Some("Comma".to_string()),
            b'.' => Some("Period".to_string()),
            b'/' => Some("Slash".to_string()),
            _ => None,
        };
    }

    if let Some(num) = lower.strip_prefix('f')
        && let Ok(n) = num.parse::<u8>()
        && (1..=24).contains(&n)
    {
        return Some(format!("F{n}"));
    }

    let name = match lower {
        "space" | "spacebar" => "Space",
        "enter" | "return" => "Enter",
        "tab" => "Tab",
        "esc" | "escape" => "Escape",
        "backspace" | "bksp" => "Backspace",
        "del" | "delete" => "Delete",
        "ins" | "insert" => "Insert",
        "home" => "Home",
        "end" => "End",
        "pageup" | "pgup" => "PageUp",
        "pagedown" | "pgdn" => "PageDown",
        "up" | "arrowup" => "Up",
        "down" | "arrowdown" => "Down",
        "left" | "arrowleft" => "Left",
        "right" | "arrowright" => "Right",
        "backquote" | "grave" | "tilde" => "Backquote",
        "minus" | "dash" => "Minus",
        "equal" | "equals" | "plus" => "Equal",
        "bracketleft" | "lbracket" => "BracketLeft",
        "bracketright" | "rbracket" => "BracketRight",
        "backslash" => "Backslash",
        "semicolon" => "Semicolon",
        "quote" | "apostrophe" => "Quote",
        "comma" => "Comma",
        "period" | "dot" => "Period",
        "slash" => "Slash",
        _ => return None,
    };
    Some(name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_alt_l_and_common_chords() {
        let alt_l = GlobalHotkeyChord::parse("alt+l").unwrap();
        assert!(alt_l.alt && !alt_l.ctrl && !alt_l.shift && !alt_l.meta);
        assert_eq!(alt_l.key, "L");
        assert_eq!(alt_l.format_display(), "Alt+L");

        let css = GlobalHotkeyChord::parse("CTRL + Shift + space").unwrap();
        assert_eq!(css.format_display(), "Ctrl+Shift+Space");

        let dash = GlobalHotkeyChord::parse("ctrl-shift-k").unwrap();
        assert_eq!(dash.format_display(), "Ctrl+Shift+K");

        let fn_key = GlobalHotkeyChord::parse("F9").unwrap();
        assert_eq!(fn_key.format_display(), "F9");
    }

    #[test]
    fn rejects_invalid_and_reserved_chords() {
        assert_eq!(GlobalHotkeyChord::parse(""), Err(HotkeyParseError::Empty));
        assert_eq!(
            GlobalHotkeyChord::parse("Ctrl+Alt"),
            Err(HotkeyParseError::MissingKey)
        );
        assert_eq!(
            GlobalHotkeyChord::parse("L"),
            Err(HotkeyParseError::MissingModifier)
        );
        assert!(matches!(
            GlobalHotkeyChord::parse("Ctrl+Alt+Delete"),
            Err(HotkeyParseError::ReservedChord(_))
        ));
        assert!(matches!(
            GlobalHotkeyChord::parse("Win+L"),
            Err(HotkeyParseError::ReservedChord(_))
        ));
        assert!(matches!(
            GlobalHotkeyChord::parse("Alt+NopeKey"),
            Err(HotkeyParseError::UnknownToken(_))
        ));
    }
}
