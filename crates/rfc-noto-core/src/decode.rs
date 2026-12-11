//! Bytes to text. Most of the mirror is UTF-8 or ASCII, but older drafts are in legacy
//! single-byte encodings with nothing declaring which one.

use std::borrow::Cow;

use encoding_rs::{Encoding, UTF_8, WINDOWS_1252};

/// Label recorded when a file was not valid UTF-8, declared no usable encoding, and was
/// decoded as Windows-1252 on a guess.
pub const FALLBACK_LABEL: &str = "windows-1252-fallback";

/// Decoded text and the name of the encoding it was read as.
#[derive(Debug)]
pub struct Decoded<'a> {
    pub text: Cow<'a, str>,
    pub encoding: &'static str,
}

/// How far into a file to look for an `encoding="..."` / `charset=...` declaration.
const SNIFF_LEN: usize = 1024;

/// Decode a file's bytes:
/// 1. a byte-order mark decides;
/// 2. otherwise valid UTF-8 is UTF-8;
/// 3. otherwise an encoding declared in the first kilobyte (XML declaration or HTML
///    `<meta charset>`) is used, unless it claims UTF-8, which step 2 already disproved;
/// 4. otherwise Windows-1252, labelled [`FALLBACK_LABEL`] so guessed decodes stay visible.
pub fn decode(bytes: &[u8]) -> Decoded<'_> {
    if let Some((encoding, bom_len)) = Encoding::for_bom(bytes) {
        let (text, _) = encoding.decode_without_bom_handling(&bytes[bom_len..]);
        return Decoded {
            text,
            encoding: encoding.name(),
        };
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Decoded {
            text: Cow::Borrowed(text),
            encoding: UTF_8.name(),
        };
    }
    if let Some(encoding) = declared_encoding(bytes)
        && encoding != UTF_8
    {
        let (text, _) = encoding.decode_without_bom_handling(bytes);
        return Decoded {
            text,
            encoding: encoding.name(),
        };
    }
    let (text, _) = WINDOWS_1252.decode_without_bom_handling(bytes);
    Decoded {
        text,
        encoding: FALLBACK_LABEL,
    }
}

/// The encoding named by `encoding="..."` or `charset=...` near the start of the file.
fn declared_encoding(bytes: &[u8]) -> Option<&'static Encoding> {
    let head = &bytes[..bytes.len().min(SNIFF_LEN)];
    for key in [&b"encoding="[..], &b"charset="[..]] {
        let Some(at) = find_ignore_ascii_case(head, key) else {
            continue;
        };
        let rest = &head[at + key.len()..];
        let rest = match rest.first() {
            Some(b'"' | b'\'') => &rest[1..],
            _ => rest,
        };
        let len = rest
            .iter()
            .position(|b| !(b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':')))
            .unwrap_or(rest.len());
        if let Some(encoding) = Encoding::for_label(&rest[..len]) {
            return Some(encoding);
        }
    }
    None
}

fn find_ignore_ascii_case(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window.eq_ignore_ascii_case(needle))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_is_borrowed() {
        let decoded = decode("caf\u{e9}".as_bytes());
        assert_eq!(decoded.text, "caf\u{e9}");
        assert_eq!(decoded.encoding, "UTF-8");
        assert!(matches!(decoded.text, Cow::Borrowed(_)));
    }

    #[test]
    fn utf8_bom_is_stripped() {
        let decoded = decode(b"\xEF\xBB\xBFabc");
        assert_eq!(decoded.text, "abc");
        assert_eq!(decoded.encoding, "UTF-8");
    }

    #[test]
    fn utf16_bom_decides() {
        let decoded = decode(b"\xFF\xFEa\x00\xe9\x00");
        assert_eq!(decoded.text, "a\u{e9}");
        assert_eq!(decoded.encoding, "UTF-16LE");
    }

    #[test]
    fn invalid_utf8_falls_back_to_windows_1252() {
        // 0xE9 alone is not UTF-8; in Windows-1252 it is e-acute, 0x93/0x94 are curly quotes.
        let decoded = decode(b"caf\xE9 \x93x\x94");
        assert_eq!(decoded.text, "caf\u{e9} \u{201c}x\u{201d}");
        assert_eq!(decoded.encoding, FALLBACK_LABEL);
    }

    #[test]
    fn declared_encoding_is_honoured() {
        // 0xA4 is the euro sign in ISO-8859-15 but the currency sign in Windows-1252.
        let decoded = decode(b"<?xml version=\"1.0\" encoding=\"ISO-8859-15\"?><a>\xA4</a>");
        assert!(decoded.text.ends_with("<a>\u{20ac}</a>"));
        assert_eq!(decoded.encoding, "ISO-8859-15");

        let decoded = decode(b"<meta charset=koi8-r><p>\xC1</p>");
        assert!(decoded.text.contains('\u{430}'));
        assert_eq!(decoded.encoding, "KOI8-R");
    }

    #[test]
    fn a_false_utf8_declaration_is_not_trusted() {
        let decoded = decode(b"<?xml version=\"1.0\" encoding=\"UTF-8\"?><a>\xE9</a>");
        assert!(decoded.text.ends_with("<a>\u{e9}</a>"));
        assert_eq!(decoded.encoding, FALLBACK_LABEL);
    }
}
