//! Unicode range lists: reading the base font's coverage and writing CSS `unicode-range`.

use std::fmt::Write as _;

use crate::Error;

/// A CSS `unicode-range` value for sorted, distinct codepoints: `U+25B2, U+2500-2502`.
pub fn unicode_range(codepoints: &[u32]) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < codepoints.len() {
        let start = codepoints[i];
        let mut end = start;
        while i + 1 < codepoints.len() && codepoints[i + 1] == end + 1 {
            end += 1;
            i += 1;
        }
        if !out.is_empty() {
            out.push_str(", ");
        }
        // Writing to a String cannot fail.
        let _ = if start == end {
            write!(out, "U+{start:04X}")
        } else {
            write!(out, "U+{start:04X}-{end:04X}")
        };
        i += 1;
    }
    out
}

/// Parse a ranges file such as `base-ranges.txt`: one `U+XXXX` or `U+XXXX-YYYY` per line,
/// blank lines and `#` comments ignored. Returns inclusive `(start, end)` pairs.
pub fn parse_ranges(text: &str) -> Result<Vec<(u32, u32)>, Error> {
    let mut ranges = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let range = line
            .strip_prefix("U+")
            .and_then(|body| {
                let (start, end) = body.split_once('-').unwrap_or((body, body));
                let start = u32::from_str_radix(start, 16).ok()?;
                let end = u32::from_str_radix(end, 16).ok()?;
                (start <= end).then_some((start, end))
            })
            .ok_or_else(|| Error::BadRange(line.to_string()))?;
        ranges.push(range);
    }
    Ok(ranges)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unicode_ranges_are_collapsed() {
        assert_eq!(unicode_range(&[0x25B2]), "U+25B2");
        assert_eq!(
            unicode_range(&[0x2500, 0x2501, 0x2502, 0x2514, 0x1F600, 0x1F601]),
            "U+2500-2502, U+2514, U+1F600-1F601"
        );
        assert_eq!(unicode_range(&[]), "");
    }

    #[test]
    fn ranges_file_is_parsed() {
        let ranges = parse_ranges("# comment\nU+0000-00FF\n\nU+0131\n");
        assert!(matches!(ranges.as_deref(), Ok([(0, 0xFF), (0x131, 0x131)])));
        assert!(matches!(
            parse_ranges("U+00FF-0000"),
            Err(Error::BadRange(_))
        ));
        assert!(matches!(parse_ranges("nonsense"), Err(Error::BadRange(_))));
    }
}
