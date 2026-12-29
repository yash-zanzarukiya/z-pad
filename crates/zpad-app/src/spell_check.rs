use crate::zed_theme::ZedTokens;
use gpui_kit::{
    App, HighlightStyle, SharedString, UnderlineStyle,
    component::input::{SpellChecker, TextDecoration},
    px,
};
use std::ops::Range;
use std::rc::Rc;
use zpad_platform::spell_check::NativeSpellChecker;

/// Adapter bridging the native OS spell checker to GPUI Kit's `SpellChecker` trait.
#[derive(Clone)]
pub struct ZpadSpellChecker {
    inner: Rc<NativeSpellChecker>,
}

impl ZpadSpellChecker {
    pub fn new() -> Self {
        Self {
            inner: Rc::new(NativeSpellChecker::new()),
        }
    }

    pub fn check_ranges(&self, text: &str) -> Vec<Range<usize>> {
        self.inner.check(text)
    }
}

impl Default for ZpadSpellChecker {
    fn default() -> Self {
        Self::new()
    }
}

impl SpellChecker for ZpadSpellChecker {
    fn misspelled_words(&self, text: &str, _cx: &App) -> Vec<Range<usize>> {
        self.inner.check(text)
    }

    fn guesses(&self, word: &str, _cx: &App) -> Vec<SharedString> {
        self.inner
            .suggest(word)
            .into_iter()
            .map(SharedString::from)
            .collect()
    }

    fn learn(&self, word: &str, _cx: &mut App) {
        self.inner.learn(word);
    }
}

/// Builds wavy underline decorations for `EditorState` (which in `gpui-base 1.2.0`
/// only renders `misspellings_shown` automatically for `Input`/`Textarea`, not `Editor`).
/// Skips a word whose end equals `cursor` when there is no selection so words do not
/// flash red while still being typed.
pub fn build_spell_decorations(
    ranges: Vec<Range<usize>>,
    cursor: usize,
    has_selection: bool,
    tokens: ZedTokens,
) -> Vec<TextDecoration> {
    let style = HighlightStyle {
        underline: Some(UnderlineStyle {
            thickness: px(1.2),
            color: Some(tokens.error),
            wavy: true,
        }),
        ..Default::default()
    };
    ranges
        .into_iter()
        .filter(|r| has_selection || r.end != cursor)
        .map(|r| TextDecoration::new(r, style))
        .collect()
}
