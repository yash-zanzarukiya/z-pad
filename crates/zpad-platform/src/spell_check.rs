use std::ops::Range;

/// Converts a UTF-16 code unit range `[start, start + len)` into a UTF-8 byte
/// range within `text`, clamping cleanly to char boundaries.
pub fn utf16_range_to_utf8_range(text: &str, start_u16: usize, len_u16: usize) -> Option<Range<usize>> {
    if len_u16 == 0 {
        return None;
    }
    let end_u16 = start_u16.saturating_add(len_u16);
    let mut cur_u16 = 0usize;
    let mut start_byte = None;
    let mut end_byte = None;

    for (byte_idx, ch) in text.char_indices() {
        if cur_u16 == start_u16 && start_byte.is_none() {
            start_byte = Some(byte_idx);
        }
        let next_u16 = cur_u16 + ch.len_utf16();
        if start_byte.is_none() && next_u16 > start_u16 {
            start_byte = Some(byte_idx);
        }
        if cur_u16 == end_u16 {
            end_byte = Some(byte_idx);
            break;
        }
        if next_u16 > end_u16 {
            end_byte = Some(byte_idx + ch.len_utf8());
            break;
        }
        cur_u16 = next_u16;
    }

    let s = start_byte?;
    let e = end_byte.unwrap_or(text.len());
    (s < e && e <= text.len() && text.is_char_boundary(s) && text.is_char_boundary(e))
        .then_some(s..e)
}

#[cfg(target_os = "windows")]
mod imp {
    use super::utf16_range_to_utf8_range;
    use std::cell::RefCell;
    use std::ops::Range;
    use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
    use windows::Win32::Globalization::{
        GetUserDefaultLocaleName, ISpellChecker, ISpellCheckerFactory, SpellCheckerFactory,
    };
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoTaskMemFree, IEnumString,
    };
    use windows::core::{HSTRING, PWSTR, w};

    const MAX_CHECK_BYTES: usize = 200_000;
    const MAX_SUGGESTIONS: usize = 8;

    /// Thread-local wrapper around the native Windows 8+ Spell Checking API.
    pub struct NativeSpellChecker {
        checker: RefCell<Option<ISpellChecker>>,
        init_attempted: RefCell<bool>,
    }

    impl NativeSpellChecker {
        pub fn new() -> Self {
            Self {
                checker: RefCell::new(None),
                init_attempted: RefCell::new(false),
            }
        }

        fn ensure_checker(&self) -> Option<ISpellChecker> {
            if *self.init_attempted.borrow() {
                return self.checker.borrow().clone();
            }
            *self.init_attempted.borrow_mut() = true;

            let checker = unsafe { Self::create_platform_checker() };
            *self.checker.borrow_mut() = checker.clone();
            checker
        }

        unsafe fn create_platform_checker() -> Option<ISpellChecker> {
            let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            // Ignore RPC_E_CHANGED_MODE (thread already initialized with a different apartment).
            let _com_ok = hr.is_ok() || hr == RPC_E_CHANGED_MODE;

            let factory: ISpellCheckerFactory =
                unsafe { CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER) }.ok()?;

            // 1. Prefer user's default OS locale (e.g. en-IN, en-GB, en-US).
            let mut locale_buf = [0u16; 85];
            let written = unsafe { GetUserDefaultLocaleName(&mut locale_buf) };
            if written > 1 {
                let tag = String::from_utf16_lossy(&locale_buf[..(written as usize - 1)]);
                let htag = HSTRING::from(tag);
                if unsafe { factory.IsSupported(&htag) }.is_ok_and(|b| b.as_bool())
                    && let Ok(c) = unsafe { factory.CreateSpellChecker(&htag) }
                {
                    return Some(c);
                }
            }

            // 2. Fallback to en-US if installed.
            let en_us = w!("en-US");
            if unsafe { factory.IsSupported(en_us) }.is_ok_and(|b| b.as_bool())
                && let Ok(c) = unsafe { factory.CreateSpellChecker(en_us) }
            {
                return Some(c);
            }

            // 3. Fallback to first supported language exposed by Windows.
            if let Ok(langs) = unsafe { factory.SupportedLanguages() } {
                for tag in unsafe { drain_enum_string(&langs, 1) } {
                    let htag = HSTRING::from(tag);
                    if let Ok(c) = unsafe { factory.CreateSpellChecker(&htag) } {
                        return Some(c);
                    }
                }
            }

            None
        }

        pub fn check(&self, text: &str) -> Vec<Range<usize>> {
            if text.is_empty() || text.len() > MAX_CHECK_BYTES {
                return Vec::new();
            }
            let Some(checker) = self.ensure_checker() else {
                return Vec::new();
            };

            let wide = HSTRING::from(text);
            let Ok(errors) = (unsafe { checker.Check(&wide) }) else {
                return Vec::new();
            };

            let mut ranges = Vec::new();
            loop {
                let mut err = None;
                let hr = unsafe { errors.Next(&mut err) };
                if hr.0 != 0 {
                    break;
                }
                let Some(err) = err else {
                    break;
                };
                let (Ok(start), Ok(len)) = (unsafe { err.StartIndex() }, unsafe { err.Length() })
                else {
                    continue;
                };
                if let Some(range) = utf16_range_to_utf8_range(text, start as usize, len as usize) {
                    ranges.push(range);
                }
            }
            ranges
        }

        pub fn suggest(&self, word: &str) -> Vec<String> {
            if word.trim().is_empty() {
                return Vec::new();
            }
            let Some(checker) = self.ensure_checker() else {
                return Vec::new();
            };
            let wide = HSTRING::from(word);
            let Ok(list) = (unsafe { checker.Suggest(&wide) }) else {
                return Vec::new();
            };
            unsafe { drain_enum_string(&list, MAX_SUGGESTIONS) }
        }

        pub fn learn(&self, word: &str) {
            if word.trim().is_empty() {
                return;
            }
            let Some(checker) = self.ensure_checker() else {
                return;
            };
            let wide = HSTRING::from(word);
            let _ = unsafe { checker.Add(&wide) };
        }
    }

    impl Default for NativeSpellChecker {
        fn default() -> Self {
            Self::new()
        }
    }

    impl Drop for NativeSpellChecker {
        fn drop(&mut self) {
            self.checker.borrow_mut().take();
        }
    }

    unsafe fn drain_enum_string(enum_str: &IEnumString, limit: usize) -> Vec<String> {
        let mut out = Vec::new();
        while out.len() < limit {
            let mut ptr = PWSTR::null();
            let mut fetched = 0u32;
            let hr = unsafe { enum_str.Next(std::slice::from_mut(&mut ptr), Some(&mut fetched)) };
            if hr.0 != 0 || fetched == 0 || ptr.is_null() {
                break;
            }
            if let Ok(s) = unsafe { ptr.to_string() } {
                out.push(s);
            }
            unsafe { CoTaskMemFree(Some(ptr.0 as _)) };
        }
        out
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use std::ops::Range;

    pub struct NativeSpellChecker;

    impl NativeSpellChecker {
        pub fn new() -> Self {
            Self
        }

        pub fn check(&self, _text: &str) -> Vec<Range<usize>> {
            Vec::new()
        }

        pub fn suggest(&self, _word: &str) -> Vec<String> {
            Vec::new()
        }

        pub fn learn(&self, _word: &str) {}
    }

    impl Default for NativeSpellChecker {
        fn default() -> Self {
            Self::new()
        }
    }
}

pub use imp::NativeSpellChecker;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_to_utf8_handles_ascii_and_multibyte() {
        let text = "hi 😀 wurld café";
        // "hi " = 3 UTF-16 units, 3 bytes
        // "😀" = 2 UTF-16 units, 4 bytes (bytes 3..7)
        // " " = 1 UTF-16 unit, 1 byte (byte 7)
        // "wurld" = 5 UTF-16 units at UTF-16 index 6..11, bytes 8..13
        assert_eq!(utf16_range_to_utf8_range(text, 6, 5), Some(8..13));
        assert_eq!(
            text.get(utf16_range_to_utf8_range(text, 6, 5).unwrap()),
            Some("wurld")
        );
        // "café" starts at UTF-16 index 12, len 4 -> bytes 14..19
        let cafe_range = utf16_range_to_utf8_range(text, 12, 4).unwrap();
        assert_eq!(text.get(cafe_range), Some("café"));
    }

    #[test]
    fn utf16_to_utf8_clamps_and_rejects_empty() {
        let text = "abc";
        assert_eq!(utf16_range_to_utf8_range(text, 0, 0), None);
        assert_eq!(utf16_range_to_utf8_range(text, 10, 2), None);
        assert_eq!(utf16_range_to_utf8_range(text, 1, 99), Some(1..3));
    }
}
