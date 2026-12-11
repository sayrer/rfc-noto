//! The runs of CJK text in a document.
//!
//! A run is a stretch of Chinese, Japanese or Korean writing with nothing else in it: a
//! name, a phrase, a sentence. The font builder decides the language of each run by
//! itself, where it can: a run with Kana in it is Japanese, whatever else the document
//! holds.
//!
//! A run is made of Han, Kana, Hangul and Bopomofo, the punctuation written with them
//! (`、。「」`, the ideographic space, fullwidth forms), and single spaces between two such
//! characters, as in `奥 一穂`. Only runs with a letter in them are kept.

use std::collections::BTreeMap;

use unicode_script::{Script, UnicodeScript};

use crate::chars::{comment_end, reference_end};

/// Each distinct run and how many times it occurs, ordered by text.
pub type RunCounts = BTreeMap<String, u64>;

/// Whether `c` is a letter of a CJK script.
pub fn is_cjk_letter(c: char) -> bool {
    matches!(
        c.script(),
        Script::Han | Script::Hiragana | Script::Katakana | Script::Hangul | Script::Bopomofo
    )
}

/// Whether `c` can be part of a run: a CJK letter, or punctuation written with them.
fn is_cjk(c: char) -> bool {
    is_cjk_letter(c)
        || matches!(u32::from(c),
            0x3000..=0x303F   // CJK symbols and punctuation, with the ideographic space
            | 0x3099..=0x309C // Kana voicing marks
            | 0x30A0 | 0x30FB | 0x30FC // Katakana hyphen, middle dot, long vowel mark
            | 0xFF00..=0xFFEF // fullwidth and halfwidth forms
        )
}

/// Collects runs from characters fed to it one at a time.
#[derive(Default)]
pub struct RunCollector {
    run: String,
    /// A space seen after the run so far, kept only if a CJK character follows it.
    space: bool,
    has_letter: bool,
    runs: Vec<String>,
}

impl RunCollector {
    /// The next character of the text.
    pub fn push(&mut self, c: char) {
        if is_cjk(c) {
            if self.space {
                self.run.push(' ');
                self.space = false;
            }
            self.run.push(c);
            self.has_letter |= is_cjk_letter(c);
        } else if c == ' ' && !self.run.is_empty() && !self.space {
            self.space = true;
        } else {
            self.end_run();
        }
    }

    /// Every character of `text`, in order.
    pub fn push_str(&mut self, text: &str) {
        text.chars().for_each(|c| self.push(c));
    }

    /// Something that separates text: the end of an element or an attribute.
    pub fn end_run(&mut self) {
        let run = std::mem::take(&mut self.run);
        if self.has_letter {
            self.runs.push(run);
        }
        self.space = false;
        self.has_letter = false;
    }

    /// The runs collected, in the order they ended.
    pub fn finish(mut self) -> Vec<String> {
        self.end_run();
        self.runs
    }
}

/// The CJK runs of `text`.
///
/// With `markup` set, the text is XML or HTML, read as [`crate::count_non_ascii`] reads
/// it: character references are decoded, comments are skipped, and the markup is not
/// otherwise parsed. Tags and attribute syntax are ASCII, so they end a run like any other
/// text does, and a name in an attribute value is a run of its own.
pub fn cjk_runs(text: &str, markup: bool) -> RunCounts {
    let mut collector = RunCollector::default();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let byte = bytes[i];
        if byte == b'<' && markup {
            collector.end_run();
            i = comment_end(bytes, i).unwrap_or(i + 1);
        } else if byte == b'&' && markup {
            if let Some(end) = reference_end(bytes, i) {
                let reference = &text[i..=end];
                let decoded = html_escape::decode_html_entities(reference);
                if decoded != reference {
                    collector.push_str(&decoded);
                    i = end + 1;
                    continue;
                }
            }
            collector.push('&');
            i += 1;
        } else if byte.is_ascii() {
            collector.push(char::from(byte));
            i += 1;
        } else {
            let Some(c) = text[i..].chars().next() else {
                break;
            };
            collector.push(c);
            i += c.len_utf8();
        }
    }
    let mut counts = RunCounts::new();
    for run in collector.finish() {
        *counts.entry(run).or_insert(0) += 1;
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runs(text: &str, markup: bool) -> Vec<(String, u64)> {
        cjk_runs(text, markup).into_iter().collect()
    }

    fn run(text: &str, count: u64) -> (String, u64) {
        (text.to_string(), count)
    }

    #[test]
    fn text_without_cjk_has_no_runs() {
        assert!(
            runs(
                "plain caf\u{e9} \u{2192} \u{5e9}\u{5dc}\u{5d5}\u{5dd}",
                true
            )
            .is_empty()
        );
        assert!(runs("", true).is_empty());
    }

    #[test]
    fn a_run_is_unbroken_cjk_text() {
        assert_eq!(
            runs("see 納豆 and 고양, 納豆", false),
            [run("納豆", 2), run("고양", 1)]
        );
    }

    #[test]
    fn a_single_space_between_cjk_characters_stays_in_the_run() {
        assert_eq!(runs("by 奥 一穂 (Kazuho Oku)", false), [run("奥 一穂", 1)]);
        // Not a space at either end, and not two.
        assert_eq!(runs(" 奥  一穂 ", false), [run("一穂", 1), run("奥", 1)]);
    }

    #[test]
    fn punctuation_written_with_cjk_belongs_to_the_run() {
        assert_eq!(
            runs("x 東京タワー、大阪。「はい」 y", false),
            [run("東京タワー、大阪。「はい」", 1)]
        );
        assert_eq!(runs("大久保　智史", false), [run("大久保　智史", 1)]);
        assert_eq!(runs("源地址，它存有", false), [run("源地址，它存有", 1)]);
    }

    #[test]
    fn punctuation_alone_is_not_a_run() {
        assert!(runs("Furthermore，there are （prefix-1 and 5）", false).is_empty());
    }

    #[test]
    fn markup_ends_a_run_and_attribute_values_are_runs() {
        assert_eq!(
            runs(
                r#"<author fullname="奥 一穂" asciiFullname="Kazuho Oku"><organization>青山学院大学</organization>"#,
                true
            ),
            [run("奥 一穂", 1), run("青山学院大学", 1)]
        );
        assert_eq!(runs("東<b>京</b>", true), [run("京", 1), run("東", 1)]);
    }

    #[test]
    fn references_are_decoded_and_comments_skipped_in_markup() {
        assert_eq!(
            runs("&#x5965;&#x3000;&#19968;&#x7A42;", true),
            [run("奥　一穂", 1)]
        );
        assert_eq!(runs("東<!-- 京 -->都", true), [run("東", 1), run("都", 1)]);
        assert_eq!(runs("AT&T 東&amp;京", true), [run("京", 1), run("東", 1)]);
        // Plain text has neither.
        assert_eq!(runs("&#x5965;<!-- 京 -->", false), [run("京", 1)]);
    }

    #[test]
    fn the_collector_keeps_order_and_separate_texts_apart() {
        let mut collector = RunCollector::default();
        collector.push_str("奥 一穂");
        collector.end_run();
        collector.push_str("Fastly 東京");
        collector.push_str("都");
        assert_eq!(collector.finish(), ["奥 一穂", "東京都"]);
    }
}
