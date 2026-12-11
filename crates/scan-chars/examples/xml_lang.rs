//! Survey: who uses `xml:lang` in the XML of the downloaded RFCs and Internet-Drafts?
//!
//!     cargo run --release -p scan-chars --example xml_lang -- [data]
//!
//! Prints one tab-separated line per use: file, element, language, whether the root
//! element, and the start of the element's own text.

use std::path::Path;

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use rayon::prelude::*;
use rfc_noto_core::decode;

struct Use {
    element: String,
    lang: String,
    root: bool,
    text: String,
}

impl Use {
    fn new(start: &BytesStart, lang: String, root: bool) -> Use {
        Use {
            element: start.local_name().as_ref().to_string(),
            lang,
            root,
            text: String::new(),
        }
    }
}

fn lang_of(start: &BytesStart) -> Option<String> {
    let mut attributes = start.attributes();
    attributes.with_checks(false);
    attributes
        .filter_map(Result::ok)
        .find(|attribute| attribute.key.0 == "xml:lang")
        .map(|attribute| attribute.value.trim().to_string())
}

fn uses(xml: &str) -> Vec<Use> {
    let mut reader = Reader::from_str(xml);
    let config = reader.config_mut();
    config.check_end_names = false;
    config.allow_unmatched_ends = true;
    config.allow_dangling_amp = true;

    let mut found: Vec<Use> = Vec::new();
    // Open elements: the index in `found` of each that has xml:lang.
    let mut open: Vec<Option<usize>> = Vec::new();
    let mut seen_root = false;
    while let Ok(event) = reader.read_event() {
        match event {
            Event::Eof => break,
            Event::Start(start) => {
                open.push(lang_of(&start).map(|lang| {
                    found.push(Use::new(&start, lang, !seen_root));
                    found.len() - 1
                }));
                seen_root = true;
            }
            // An empty element has no text and no end.
            Event::Empty(start) => {
                if let Some(lang) = lang_of(&start) {
                    found.push(Use::new(&start, lang, !seen_root));
                }
                seen_root = true;
            }
            Event::End(_) => {
                open.pop();
            }
            Event::Text(text) => {
                if let Some(Some(index)) = open.last() {
                    let own = &mut found[*index].text;
                    if own.chars().count() < 40 {
                        own.push_str(text.trim());
                    }
                }
            }
            _ => {}
        }
    }
    found
}

fn main() {
    let data = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "data".to_string());
    let mut files = Vec::new();
    for dir in ["rfc-archive", "id-archive"] {
        let Ok(entries) = std::fs::read_dir(Path::new(&data).join(dir)) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|ext| ext == "xml") {
                files.push(path);
            }
        }
    }
    files.sort();
    let lines: Vec<String> = files
        .par_iter()
        .flat_map_iter(|path| {
            let bytes = std::fs::read(path).unwrap_or_default();
            // Most files never mention it; skip parsing those.
            let mentions = bytes.windows(8).any(|window| window == b"xml:lang");
            let found = if mentions {
                uses(&decode(&bytes).text)
            } else {
                Vec::new()
            };
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            found.into_iter().map(move |u| {
                let text: String = u.text.chars().take(40).collect();
                format!(
                    "{name}\t{}\t{}\t{}\t{}",
                    u.element,
                    u.lang,
                    u.root,
                    text.replace(['\t', '\n'], " ")
                )
            })
        })
        .collect();
    println!("{} XML files", files.len());
    for line in lines {
        println!("{line}");
    }
}
