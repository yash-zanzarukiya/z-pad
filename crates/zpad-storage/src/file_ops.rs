use crate::atomic::atomic_write;
use encoding_rs::{UTF_16BE, UTF_16LE, WINDOWS_1252};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use zpad_core::{FileEncoding, FileEol, FileIoError};

/// Maximum file size Z Pad will read into memory (20 MB).
pub const MAX_OPEN_FILE_BYTES: u64 = 20 * 1024 * 1024;
const BINARY_SNIFF_BYTES: usize = 8 * 1024;

/// Returns `true` when `bytes` looks like a binary payload (contains a NUL byte
/// within the leading sniff window and does not start with a UTF-16 BOM).
pub fn is_probably_binary(bytes: &[u8]) -> bool {
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        return false;
    }
    let sample_len = bytes.len().min(BINARY_SNIFF_BYTES);
    bytes[..sample_len].contains(&0)
}

#[derive(Debug, Clone)]
pub struct FileOpenResult {
    pub path: PathBuf,
    pub filename: String,
    pub text: String,
    pub encoding: FileEncoding,
    pub eol: FileEol,
    /// True when decoding inserted U+FFFD replacements or saw undefined Windows-1252 bytes.
    pub lossy: bool,
    /// mtime sampled *before* reading bytes so concurrent writes appear stale rather than clean.
    pub mtime: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct FileWriteResult {
    /// True when re-encoding substituted characters (e.g. non-Windows-1252 written as ANSI).
    pub lossy: bool,
    /// mtime sampled *after* writing bytes — becomes the tab's new sync stamp.
    pub mtime: Option<u64>,
}

pub fn decode_bytes(bytes: &[u8]) -> (String, FileEncoding, bool) {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return match std::str::from_utf8(rest) {
            Ok(s) => (s.to_owned(), FileEncoding::Utf8Bom, false),
            Err(_) => (
                String::from_utf8_lossy(rest).into_owned(),
                FileEncoding::Utf8Bom,
                true,
            ),
        };
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let (cow, _, had_errors) = UTF_16LE.decode(rest);
        return (cow.into_owned(), FileEncoding::Utf16Le, had_errors);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let (cow, _, had_errors) = UTF_16BE.decode(rest);
        return (cow.into_owned(), FileEncoding::Utf16Be, had_errors);
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return (s.to_owned(), FileEncoding::Utf8, false);
    }
    let (cow, _, had_errors) = WINDOWS_1252.decode(bytes);
    (cow.into_owned(), FileEncoding::Windows1252, had_errors)
}

pub fn detect_eol(text: &str) -> FileEol {
    let crlf = text.matches("\r\n").count();
    let lf = text.matches('\n').count().saturating_sub(crlf);
    let cr = text.matches('\r').count().saturating_sub(crlf);
    if crlf == 0 && lf == 0 && cr == 0 {
        FileEol::Lf
    } else if crlf >= lf && crlf >= cr {
        FileEol::Crlf
    } else if lf >= cr {
        FileEol::Lf
    } else {
        FileEol::Cr
    }
}

pub fn normalize_to_lf(text: &str) -> String {
    if !text.contains('\r') {
        return text.to_owned();
    }
    text.replace("\r\n", "\n").replace('\r', "\n")
}

pub fn apply_eol(text: &str, eol: FileEol) -> String {
    let normalized = normalize_to_lf(text);
    match eol {
        FileEol::Lf => normalized,
        FileEol::Crlf => normalized.replace('\n', "\r\n"),
        FileEol::Cr => normalized.replace('\n', "\r"),
    }
}

/// Encodes text strictly according to `encoding`.
/// UTF-16 is encoded manually because `encoding_rs::Encoding::encode` maps UTF-16 back to UTF-8.
pub fn encode_body(body: &str, encoding: FileEncoding) -> (Vec<u8>, bool) {
    match encoding {
        FileEncoding::Utf8 => (body.as_bytes().to_vec(), false),
        FileEncoding::Utf8Bom => {
            let mut v = Vec::with_capacity(body.len() + 3);
            v.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
            v.extend_from_slice(body.as_bytes());
            (v, false)
        }
        FileEncoding::Utf16Le => {
            let mut v = Vec::with_capacity(2 + body.len() * 2);
            v.extend_from_slice(&[0xFF, 0xFE]);
            for unit in body.encode_utf16() {
                v.extend_from_slice(&unit.to_le_bytes());
            }
            (v, false)
        }
        FileEncoding::Utf16Be => {
            let mut v = Vec::with_capacity(2 + body.len() * 2);
            v.extend_from_slice(&[0xFE, 0xFF]);
            for unit in body.encode_utf16() {
                v.extend_from_slice(&unit.to_be_bytes());
            }
            (v, false)
        }
        FileEncoding::Windows1252 => {
            let (encoded, _, had_errors) = WINDOWS_1252.encode(body);
            (encoded.into_owned(), had_errors)
        }
    }
}

/// Returns the file's modification timestamp in Unix milliseconds.
pub fn file_mtime_ms(path: &Path) -> Option<u64> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    modified
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_millis() as u64)
}

/// Reads a file from disk with size/binary guards, encoding, and line-ending detection.
/// Text returned is normalized to `\n`.
pub fn read_file_encoded(path: &Path) -> Result<FileOpenResult, FileIoError> {
    let meta = std::fs::metadata(path).map_err(|e| FileIoError::ReadFailed {
        path: path.to_path_buf(),
        reason: e.to_string(),
    })?;
    if meta.len() > MAX_OPEN_FILE_BYTES {
        return Err(FileIoError::FileTooLarge {
            path: path.to_path_buf(),
            size_bytes: meta.len(),
            max_bytes: MAX_OPEN_FILE_BYTES,
        });
    }
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64);
    let bytes = std::fs::read(path).map_err(|e| FileIoError::ReadFailed {
        path: path.to_path_buf(),
        reason: e.to_string(),
    })?;
    if is_probably_binary(&bytes) {
        return Err(FileIoError::BinaryFile {
            path: path.to_path_buf(),
        });
    }
    let (decoded, encoding, lossy) = decode_bytes(&bytes);
    let eol = detect_eol(&decoded);
    let text = normalize_to_lf(&decoded);
    let filename = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();

    Ok(FileOpenResult {
        path: path.to_path_buf(),
        filename,
        text,
        encoding,
        eol,
        lossy,
        mtime,
    })
}

/// Atomically writes text to disk, restoring EOL and encoding.
pub fn write_file_encoded(
    path: &Path,
    text: &str,
    encoding: FileEncoding,
    eol: FileEol,
) -> Result<FileWriteResult, FileIoError> {
    let body = apply_eol(text, eol);
    let (bytes, lossy) = encode_body(&body, encoding);
    atomic_write(path, &bytes).map_err(|e| FileIoError::WriteFailed {
        path: path.to_path_buf(),
        reason: e.to_string(),
    })?;
    let mtime = file_mtime_ms(path);
    Ok(FileWriteResult { lossy, mtime })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_and_bom_round_trip() {
        assert_eq!(encode_body("hi", FileEncoding::Utf8), (b"hi".to_vec(), false));
        assert_eq!(
            encode_body("hi", FileEncoding::Utf8Bom),
            (b"\xEF\xBB\xBFhi".to_vec(), false)
        );
        let (txt, enc, lossy) = decode_bytes(b"\xEF\xBB\xBFhi");
        assert_eq!(txt, "hi");
        assert_eq!(enc, FileEncoding::Utf8Bom);
        assert!(!lossy);
    }

    #[test]
    fn utf16_byte_orders_and_astral_surrogates() {
        assert_eq!(
            encode_body("A", FileEncoding::Utf16Le).0,
            vec![0xFF, 0xFE, 0x41, 0x00]
        );
        assert_eq!(
            encode_body("A", FileEncoding::Utf16Be).0,
            vec![0xFE, 0xFF, 0x00, 0x41]
        );
        let (bytes, lossy) = encode_body("\u{1F600}", FileEncoding::Utf16Le);
        assert!(!lossy);
        assert_eq!(bytes, vec![0xFF, 0xFE, 0x3D, 0xD8, 0x00, 0xDE]);
        let (decoded, enc, dec_lossy) = decode_bytes(&bytes);
        assert_eq!(decoded, "\u{1F600}");
        assert_eq!(enc, FileEncoding::Utf16Le);
        assert!(!dec_lossy);
    }

    #[test]
    fn windows_1252_flags_lossy_encode() {
        let (_, lossy) = encode_body("\u{1F600}", FileEncoding::Windows1252);
        assert!(lossy);
        let (bytes, lossy) = encode_body("caf\u{E9}", FileEncoding::Windows1252);
        assert!(!lossy);
        assert_eq!(bytes, vec![b'c', b'a', b'f', 0xE9]);
    }

    #[test]
    fn eol_detection_and_round_trip() {
        assert_eq!(detect_eol(""), FileEol::Lf);
        assert_eq!(detect_eol("single line"), FileEol::Lf);
        assert_eq!(detect_eol("a\r\nb\r\n"), FileEol::Crlf);
        assert_eq!(detect_eol("a\rb\r"), FileEol::Cr);
        assert_eq!(apply_eol("a\nb", FileEol::Crlf), "a\r\nb");
        assert_eq!(apply_eol("a\r\nb\rc\nd", FileEol::Lf), "a\nb\nc\nd");
    }

    #[test]
    fn atomic_read_write_round_trip_with_mtime() {
        let dir = std::env::temp_dir().join(format!("zpad-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("sample.txt");
        let write = write_file_encoded(&file, "line1\nline2", FileEncoding::Utf8, FileEol::Crlf)
            .unwrap();
        assert!(!write.lossy);
        assert!(write.mtime.is_some());

        let opened = read_file_encoded(&file).unwrap();
        assert_eq!(opened.text, "line1\nline2");
        assert_eq!(opened.encoding, FileEncoding::Utf8);
        assert_eq!(opened.eol, FileEol::Crlf);
        assert!(!opened.lossy);
        assert_eq!(opened.mtime, write.mtime);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn binary_detection_skips_utf16_bom_and_flags_nul_bytes() {
        assert!(!is_probably_binary(b"hello\nworld\n"));
        assert!(!is_probably_binary(&[0xFF, 0xFE, b'A', 0x00, b'B', 0x00]));
        assert!(!is_probably_binary(&[0xFE, 0xFF, 0x00, b'A', 0x00, b'B']));
        assert!(is_probably_binary(b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR"));
        assert!(is_probably_binary(b"abc\x00def"));
    }

    #[test]
    fn read_file_encoded_rejects_binary_files() {
        let dir = std::env::temp_dir().join(format!("zpad-bin-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("blob.bin");
        std::fs::write(&file, b"MZ\x90\x00\x03\x00").unwrap();
        match read_file_encoded(&file) {
            Err(FileIoError::BinaryFile { .. }) => {}
            other => panic!("expected BinaryFile error, got {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
