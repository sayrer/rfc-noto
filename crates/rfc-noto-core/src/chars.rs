//! Counting the non-ASCII characters of a document, including those written as XML/HTML
//! character references.

use crate::record::CharCounts;

/// Longest character reference looked for, in bytes after the `&`. The longest HTML named
/// reference is `&CounterClockwiseContourIntegral;` (32 bytes after the `&`).
const MAX_REFERENCE_LEN: usize = 40;

/// Add every character above U+007F in `text` to `counts`.
///
/// With `markup` set, the text is XML or HTML:
///
/// - numeric and named character references (`&#233;`, `&#xE9;`, `&eacute;`) are decoded
///   and counted as the characters they stand for;
/// - comments (`<!-- ... -->`) are skipped, since nothing in them is ever displayed.
///
/// The text is not otherwise parsed, so malformed markup cannot hide a character: a
/// `<!--` that is never closed is not a comment, and what follows it is counted. Attribute
/// values and entity declarations are counted too.
pub fn count_non_ascii(text: &str, markup: bool, counts: &mut CharCounts) {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let byte = bytes[i];
        if byte == b'<' && markup {
            // A comment ends with an ASCII `>`, so the index after it is a char boundary.
            i = comment_end(bytes, i).unwrap_or(i + 1);
        } else if byte == b'&' && markup {
            if let Some(end) = reference_end(bytes, i) {
                // `i` is an ASCII `&` and `end` an ASCII `;`, so both are char boundaries.
                let reference = &text[i..=end];
                let decoded = html_escape::decode_html_entities(reference);
                if decoded != reference {
                    for c in decoded.chars().filter(|c| !c.is_ascii()) {
                        *counts.entry(u32::from(c)).or_insert(0) += 1;
                    }
                    i = end + 1;
                    continue;
                }
            }
            i += 1;
        } else if byte.is_ascii() {
            i += 1;
        } else {
            // A non-ASCII lead byte: `i` is a char boundary because every earlier step
            // advanced by a whole character.
            let Some(c) = text[i..].chars().next() else {
                break;
            };
            *counts.entry(u32::from(c)).or_insert(0) += 1;
            i += c.len_utf8();
        }
    }
}

/// Index just past the `-->` closing a comment that starts at `start`, if `start` opens
/// one and it is closed.
pub(crate) fn comment_end(bytes: &[u8], start: usize) -> Option<usize> {
    const OPEN: &[u8] = b"<!--";
    const CLOSE: &[u8] = b"-->";
    let body = bytes[start..].strip_prefix(OPEN)?;
    let close = body.windows(CLOSE.len()).position(|w| w == CLOSE)?;
    Some(start + OPEN.len() + close + CLOSE.len())
}

/// Index of the `;` closing a reference that starts at `start`, if one is close enough
/// and nothing that cannot be part of a reference comes first.
pub(crate) fn reference_end(bytes: &[u8], start: usize) -> Option<usize> {
    let limit = bytes.len().min(start + 1 + MAX_REFERENCE_LEN);
    for (offset, &b) in bytes[start + 1..limit].iter().enumerate() {
        match b {
            b';' => return Some(start + 1 + offset),
            b'#' | b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' => {}
            _ => return None,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counts(text: &str, markup: bool) -> Vec<(u32, u64)> {
        let mut counts = CharCounts::new();
        count_non_ascii(text, markup, &mut counts);
        counts.into_iter().collect()
    }

    #[test]
    fn ascii_contributes_nothing() {
        assert!(counts("plain text & more; <a href=\"x\">", true).is_empty());
        assert!(counts("&amp; &lt; &gt; &quot;", true).is_empty());
    }

    #[test]
    fn literal_characters_are_counted() {
        assert_eq!(
            counts("caf\u{e9} na\u{ef}ve caf\u{e9}", false),
            [(0xE9, 2), (0xEF, 1)]
        );
        assert_eq!(counts("\u{5B57}", true), [(0x5B57, 1)]);
    }

    #[test]
    fn character_references_are_decoded_in_markup() {
        assert_eq!(counts("&#233;", true), [(0xE9, 1)]);
        assert_eq!(counts("&#xE9;&#xe9;", true), [(0xE9, 2)]);
        assert_eq!(counts("&eacute;", true), [(0xE9, 1)]);
        assert_eq!(counts("a&#x5B57;b&nbsp;c", true), [(0xA0, 1), (0x5B57, 1)]);
    }

    #[test]
    fn character_references_are_not_decoded_in_text() {
        assert!(counts("&#233; &eacute;", false).is_empty());
    }

    #[test]
    fn malformed_references_are_skipped_not_fatal() {
        assert!(counts("&#xZZ; &; &#; &nosuchentity; & #233;", true).is_empty());
        // An unterminated reference does not swallow the real one after it.
        assert_eq!(counts("AT&T said &#233;", true), [(0xE9, 1)]);
        // A literal after a stray ampersand is still counted.
        assert_eq!(counts("&\u{e9};", true), [(0xE9, 1)]);
    }

    #[test]
    fn comments_are_skipped_in_markup() {
        assert!(counts("<!-- \u{5B57} &#233; &eacute; -->", true).is_empty());
        assert_eq!(
            counts("\u{e9}<!-- \u{5B57} -->\u{ef}<!---->\u{e9}", true),
            [(0xE9, 2), (0xEF, 1)]
        );
        // A comment ends at the first `-->`, over any number of lines.
        assert_eq!(
            counts("<!--\n<t>\u{5B57}</t>\n-- > -->\u{e9}-->", true),
            [(0xE9, 1)]
        );
        // The shortest comments: `<!-->` is not one, since its `-->` would overlap `<!--`.
        assert_eq!(counts("<!-->\u{5B57}-->\u{e9}", true), [(0xE9, 1)]);
    }

    #[test]
    fn comments_are_not_skipped_in_text() {
        assert_eq!(counts("<!-- \u{5B57} -->", false), [(0x5B57, 1)]);
    }

    #[test]
    fn unterminated_comment_hides_nothing() {
        assert_eq!(
            counts("<!-- \u{5B57} &#233;", true),
            [(0xE9, 1), (0x5B57, 1)]
        );
        assert_eq!(counts("<!- \u{5B57} -->", true), [(0x5B57, 1)]);
    }

    #[test]
    fn reference_at_end_of_input() {
        assert_eq!(counts("x&#233;", true), [(0xE9, 1)]);
        assert!(counts("x&#233", true).is_empty());
        assert!(counts("&", true).is_empty());
    }
}
