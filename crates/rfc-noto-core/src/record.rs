//! The records `scan-chars` writes (one JSON object per line) and `inline-fonts` reads.

use std::collections::BTreeMap;

use serde::de::Error as _;
use serde::ser::SerializeSeq;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::doc::{Format, Source};
use crate::lang::RunLangs;
use crate::people::HanPerson;
use crate::runs::RunCounts;

/// Codepoint to number of occurrences, ordered by codepoint.
pub type CharCounts = BTreeMap<u32, u64>;

/// One scanned file that contains at least one non-ASCII character.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileRecord {
    pub doc: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub rev: Option<String>,
    pub source: Source,
    pub file: String,
    pub format: Format,
    /// Encoding the file was decoded as; see [`crate::decode::FALLBACK_LABEL`].
    pub encoding: String,
    /// `[["U+00E9", 12], ...]`, ordered by codepoint.
    #[serde(
        serialize_with = "serialize_counts",
        deserialize_with = "deserialize_counts"
    )]
    pub chars: CharCounts,
    /// XML only: the authors and contacts whose entries contain Han characters, which
    /// tell the font builder whose language the Han is. Left out when there are none.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub han_people: Vec<HanPerson>,
    /// XML and HTML only: each distinct run of CJK text and how often it occurs, as
    /// `{"奥 一穂": 2}`. Left out when there are none.
    #[serde(skip_serializing_if = "RunCounts::is_empty", default)]
    pub cjk_runs: RunCounts,
    /// XML only: the runs its author marked as Chinese, Japanese or Korean with
    /// `xml:lang`, and the language tag of each, as `{"青山学院大学": "ja"}`. Left out when
    /// there are none.
    #[serde(skip_serializing_if = "RunLangs::is_empty", default)]
    pub lang_runs: RunLangs,
}

/// Every non-ASCII character of a document, over all its revisions and formats.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocRecord {
    pub doc: String,
    pub source: Source,
    /// Number of files of this document that had non-ASCII characters.
    pub files: u64,
    #[serde(
        serialize_with = "serialize_counts",
        deserialize_with = "deserialize_counts"
    )]
    pub chars: CharCounts,
}

/// `U+00E9` for 0xE9: at least four hex digits, as Unicode writes codepoints.
pub fn format_codepoint(codepoint: u32) -> String {
    format!("U+{codepoint:04X}")
}

/// The inverse of [`format_codepoint`].
pub fn parse_codepoint(text: &str) -> Option<u32> {
    let hex = text.strip_prefix("U+")?;
    let codepoint = u32::from_str_radix(hex, 16).ok()?;
    char::from_u32(codepoint).map(u32::from)
}

fn serialize_counts<S: Serializer>(counts: &CharCounts, serializer: S) -> Result<S::Ok, S::Error> {
    let mut seq = serializer.serialize_seq(Some(counts.len()))?;
    for (&codepoint, &count) in counts {
        seq.serialize_element(&(format_codepoint(codepoint), count))?;
    }
    seq.end()
}

fn deserialize_counts<'de, D: Deserializer<'de>>(deserializer: D) -> Result<CharCounts, D::Error> {
    let pairs = Vec::<(String, u64)>::deserialize(deserializer)?;
    let mut counts = CharCounts::new();
    for (text, count) in pairs {
        let codepoint = parse_codepoint(&text)
            .ok_or_else(|| D::Error::custom(format!("bad codepoint {text:?}")))?;
        counts.insert(codepoint, count);
    }
    Ok(counts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codepoint_text_round_trips() {
        assert_eq!(format_codepoint(0xE9), "U+00E9");
        assert_eq!(format_codepoint(0x1F600), "U+1F600");
        assert_eq!(parse_codepoint("U+00E9"), Some(0xE9));
        assert_eq!(parse_codepoint("U+1F600"), Some(0x1F600));
        assert_eq!(parse_codepoint("00E9"), None);
        assert_eq!(parse_codepoint("U+D800"), None); // a surrogate is not a character
        assert_eq!(parse_codepoint("U+XYZ"), None);
    }
}
