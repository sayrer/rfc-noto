//! The CJK text of an XML document that its author has marked with a language.
//!
//! `xml:lang` says what language an element is written in, and RFC XML allows it on any
//! element. Han characters are drawn differently for Chinese, Japanese and Korean, and
//! nothing else in a document says outright which a name or a phrase is:
//!
//! ```xml
//! <organization xml:lang="ja">青山学院大学</organization>
//! ```
//!
//! Only Chinese, Japanese and Korean language tags are recorded: the `xml:lang="en"` that
//! nearly every document carries on its root says nothing about the CJK text in it.

use std::collections::BTreeMap;

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::runs::RunCollector;

/// The language tag of each marked run of CJK text (see [`crate::runs`]), as written but
/// in lower case: `ja`, `zh-hant`, `ko`.
pub type RunLangs = BTreeMap<String, String>;

/// The primary language subtags that are Chinese, Japanese or Korean: the languages
/// themselves, and the Chinese languages that have their own tags.
const CJK_LANGUAGES: [&str; 9] = ["ja", "ko", "zh", "cmn", "yue", "wuu", "hak", "nan", "lzh"];

/// Whether a language tag, in lower case, is Chinese, Japanese or Korean.
pub fn is_cjk_language(tag: &str) -> bool {
    let primary = tag.split('-').next().unwrap_or_default();
    CJK_LANGUAGES.contains(&primary)
}

/// The runs of CJK text in `xml` that are in an element marked as Chinese, Japanese or
/// Korean with `xml:lang`, or under one, with the language of each. The nearest
/// `xml:lang` counts, as XML defines it. A run marked with two languages keeps the first.
///
/// The document does not have to be well-formed: reading stops at the first thing the
/// parser cannot get past, and what was found up to there is returned.
pub fn lang_runs(xml: &str) -> RunLangs {
    let mut reader = Reader::from_str(xml);
    let config = reader.config_mut();
    config.check_end_names = false;
    config.allow_unmatched_ends = true;
    config.allow_dangling_amp = true;

    let mut found = RunLangs::new();
    // The CJK language in effect in each open element, innermost last.
    let mut open: Vec<Option<String>> = Vec::new();
    // The text being read in the innermost element.
    let mut text = RunCollector::default();
    while let Ok(event) = reader.read_event() {
        match event {
            Event::Eof => break,
            Event::Start(start) => {
                record(&mut found, &mut text, open.last());
                let language = language(&start, open.last());
                attributes(&mut found, &start, language.as_ref());
                open.push(language);
            }
            Event::Empty(start) => {
                record(&mut found, &mut text, open.last());
                let language = language(&start, open.last());
                attributes(&mut found, &start, language.as_ref());
            }
            Event::End(_) => {
                record(&mut found, &mut text, open.last());
                open.pop();
            }
            Event::Text(content) => text.push_str(&content),
            Event::CData(content) => text.push_str(&content),
            // A character reference continues the text around it.
            Event::GeneralRef(reference) => {
                if let Ok(Some(c)) = reference.resolve_char_ref() {
                    text.push(c);
                }
            }
            Event::Comment(_) | Event::Decl(_) | Event::PI(_) | Event::DocType(_) => {}
        }
    }
    found
}

/// The CJK language in effect in an element: its own `xml:lang` if it has one, else its
/// parent's. An `xml:lang` that is not Chinese, Japanese or Korean, or is empty, means
/// none is.
fn language(start: &BytesStart, parent: Option<&Option<String>>) -> Option<String> {
    let mut attributes = start.attributes();
    attributes.with_checks(false);
    let own = attributes
        .filter_map(Result::ok)
        .find(|attribute| attribute.key.0 == "xml:lang")
        .map(|attribute| attribute.value.trim().to_ascii_lowercase());
    match own {
        Some(tag) => is_cjk_language(&tag).then_some(tag),
        None => parent.cloned().flatten(),
    }
}

/// End the text read so far, and record its runs if a CJK language is in effect.
fn record(found: &mut RunLangs, text: &mut RunCollector, language: Option<&Option<String>>) {
    let runs = std::mem::take(text).finish();
    if let Some(Some(language)) = language {
        for run in runs {
            found.entry(run).or_insert_with(|| language.clone());
        }
    }
}

/// Record the runs in an element's attribute values, each a text of its own.
fn attributes(found: &mut RunLangs, start: &BytesStart, language: Option<&String>) {
    let Some(language) = language else {
        return;
    };
    let mut attributes = start.attributes();
    attributes.with_checks(false);
    for attribute in attributes.filter_map(Result::ok) {
        let mut text = RunCollector::default();
        text.push_str(&html_escape::decode_html_entities(attribute.value.as_ref()));
        for run in text.finish() {
            found.entry(run).or_insert_with(|| language.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn langs(xml: &str) -> Vec<(String, String)> {
        lang_runs(xml).into_iter().collect()
    }

    fn lang(run: &str, tag: &str) -> (String, String) {
        (run.to_string(), tag.to_string())
    }

    #[test]
    fn a_marked_element_gives_its_text_a_language() {
        let xml = r#"<rfc xml:lang="en"><organization xml:lang="ja">Aoyama Gakuin (青山学院大学)</organization><t>水</t></rfc>"#;
        assert_eq!(langs(xml), [lang("青山学院大学", "ja")]);
    }

    #[test]
    fn the_language_is_inherited_and_the_nearest_one_counts() {
        let xml = r#"<section xml:lang="zh-Hant">
            <t>陳志華 <em>林邦曄</em> <span xml:lang="ja">宮崎駿</span> <span xml:lang="en">東京</span>
               <span xml:lang="">大阪</span> 孫逸仙</t>
        </section>"#;
        assert_eq!(
            langs(xml),
            [
                lang("孫逸仙", "zh-hant"),
                lang("宮崎駿", "ja"),
                lang("林邦曄", "zh-hant"),
                lang("陳志華", "zh-hant")
            ]
        );
    }

    #[test]
    fn attribute_values_of_a_marked_element_are_its_text_too() {
        let xml = r#"<front><author xml:lang="ja" fullname="山本 桃歌" asciiFullname="Momoka Yamamoto"/>
            <author fullname="李江涛"/></front>"#;
        assert_eq!(langs(xml), [lang("山本 桃歌", "ja")]);
    }

    #[test]
    fn only_chinese_japanese_and_korean_tags_are_recorded() {
        let xml = r#"<rfc xml:lang="en"><t>水</t><t xml:lang="fr">東京</t><t xml:lang="KO">洪吉童</t>
            <t xml:lang="yue-HK">麥克風</t><t xml:lang="x-default">字</t></rfc>"#;
        assert_eq!(langs(xml), [lang("洪吉童", "ko"), lang("麥克風", "yue-hk")]);
        assert!(is_cjk_language("zh-hans-cn"));
        assert!(!is_cjk_language("en"));
        assert!(!is_cjk_language("jam"));
        assert!(!is_cjk_language(""));
    }

    #[test]
    fn a_run_marked_twice_keeps_the_first_language() {
        let xml = r#"<t><span xml:lang="ja">東京</span> <span xml:lang="zh">東京</span></t>"#;
        assert_eq!(langs(xml), [lang("東京", "ja")]);
    }

    #[test]
    fn references_continue_a_run_and_comments_are_not_text() {
        let xml = r#"<t xml:lang="ja">奥&#x3000;一&#x7A42;<!-- 東京 --></t>"#;
        assert_eq!(langs(xml), [lang("奥　一穂", "ja")]);
    }

    #[test]
    fn unmarked_and_broken_documents_give_what_there_is() {
        assert!(langs(r#"<rfc xml:lang="en"><t>東京</t></rfc>"#).is_empty());
        assert!(langs("not xml < > &").is_empty());
        // Everything read before the parser stops, at the unfinished last tag.
        let xml = r#"<rfc><t xml:lang="ja">東京</t><t xml:lang="ja">大阪 <b>京都</rfc"#;
        assert_eq!(langs(xml), [lang("大阪", "ja"), lang("東京", "ja")]);
    }
}
