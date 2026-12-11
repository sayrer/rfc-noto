//! Finding the people in an RFC XML document whose entries are written in Han characters.
//!
//! Han characters are shared by Chinese, Japanese and Korean, and each language draws
//! them differently, so the font builder has to know whose they are. RFC XML names people
//! in `<author>` and `<contact>` elements, giving a name in its own script and in ASCII:
//!
//! ```xml
//! <author fullname="奥 一穂" asciiFullname="Kazuho Oku">
//! ```
//!
//! The ASCII name is what can say whether the Han beside it is Japanese or Chinese.

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use serde::{Deserialize, Serialize};
use unicode_script::{Script, UnicodeScript};

use crate::runs::RunCollector;

/// The elements that describe one person.
const PERSON_ELEMENTS: [&str; 2] = ["author", "contact"];

/// A person whose `<author>` or `<contact>` element contains Han characters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HanPerson {
    /// The person's name in Latin letters, e.g. `Kazuho Oku`.
    pub name: String,
    /// Han characters in the element: the name, and any organization or address under it.
    pub han: u64,
    /// The CJK runs in the element (see [`crate::runs`]), each once, in order: the text
    /// that is this person's.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub runs: Vec<String>,
}

/// The people in `xml` whose elements contain Han characters and who have a name in Latin
/// letters, in document order. A person named more than once is listed each time.
///
/// The document does not have to be well-formed: reading stops at the first thing the
/// parser cannot get past, and the people found up to there are returned.
pub fn han_people(xml: &str) -> Vec<HanPerson> {
    let mut reader = Reader::from_str(xml);
    let config = reader.config_mut();
    // Drafts are often not quite XML. None of these checks matter for finding names.
    config.check_end_names = false;
    config.allow_unmatched_ends = true;
    config.allow_dangling_amp = true;

    let mut people = Vec::new();
    // The person being read, and how many elements are open inside theirs.
    let mut current: Option<(Person, usize)> = None;
    // Reading stops at the first error.
    while let Ok(event) = reader.read_event() {
        match event {
            Event::Eof => break,
            Event::Start(start) => match &mut current {
                Some((person, depth)) => {
                    person.attributes(&start);
                    *depth += 1;
                }
                None if is_person(&start) => current = Some((Person::from_element(&start), 0)),
                None => {}
            },
            Event::Empty(start) => match &mut current {
                Some((person, _)) => person.attributes(&start),
                None if is_person(&start) => {
                    people.extend(Person::from_element(&start).finish());
                }
                None => {}
            },
            Event::End(_) => match &mut current {
                Some((person, depth)) if *depth > 0 => {
                    person.runs.end_run();
                    *depth -= 1;
                }
                Some(_) => people.extend(current.take().and_then(|(person, _)| person.finish())),
                None => {}
            },
            Event::Text(text) => {
                if let Some((person, _)) = &mut current {
                    person.text(&text);
                }
            }
            Event::CData(text) => {
                if let Some((person, _)) = &mut current {
                    person.text(&text);
                }
            }
            // A character reference in text, such as `&#x5965;`. It continues the text
            // around it.
            Event::GeneralRef(reference) => {
                if let (Some((person, _)), Ok(Some(c))) =
                    (&mut current, reference.resolve_char_ref())
                {
                    person.text(c.encode_utf8(&mut [0; 4]));
                }
            }
            Event::Comment(_) | Event::Decl(_) | Event::PI(_) | Event::DocType(_) => {}
        }
    }
    people
}

/// A person while their element is being read.
#[derive(Default)]
struct Person {
    name: Option<String>,
    han: u64,
    runs: RunCollector,
}

impl Person {
    fn from_element(start: &BytesStart) -> Person {
        let mut person = Person {
            name: latin_name(start),
            ..Person::default()
        };
        person.attributes(start);
        person
    }

    /// The attribute values of the person's element or of one under it. Each is a text
    /// of its own.
    fn attributes(&mut self, start: &BytesStart) {
        self.runs.end_run();
        for (_, value) in attributes(start) {
            self.text(&value);
            self.runs.end_run();
        }
    }

    /// Text that continues what came before it.
    fn text(&mut self, text: &str) {
        self.han += han_count(text);
        self.runs.push_str(text);
    }

    fn finish(self) -> Option<HanPerson> {
        let name = self.name?;
        let mut runs = Vec::new();
        for run in self.runs.finish() {
            if !runs.contains(&run) {
                runs.push(run);
            }
        }
        (self.han > 0).then_some(HanPerson {
            name,
            han: self.han,
            runs,
        })
    }
}

fn is_person(start: &BytesStart) -> bool {
    PERSON_ELEMENTS.contains(&start.local_name().as_ref())
}

/// The name and value of each attribute, with character references decoded. An
/// attribute the parser cannot read is skipped.
fn attributes(start: &BytesStart) -> Vec<(String, String)> {
    let mut attributes = start.attributes();
    // A repeated attribute is not worth losing the others for.
    attributes.with_checks(false);
    attributes
        .filter_map(Result::ok)
        .map(|attribute| {
            let value = html_escape::decode_html_entities(attribute.value.as_ref()).into_owned();
            (attribute.key.0.to_string(), value)
        })
        .collect()
}

/// The person's name in Latin letters: the ASCII form of the full name if the element
/// gives one, else the full name or the initials and surname, whichever is first to be
/// written in Latin letters.
fn latin_name(start: &BytesStart) -> Option<String> {
    let attributes = attributes(start);
    let get = |key: &str| {
        attributes
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    };
    let joined = |first: &str, second: &str| match (get(first), get(second)) {
        (Some(first), Some(second)) => Some(format!("{first} {second}")),
        (None, Some(second)) => Some(second.to_string()),
        _ => None,
    };
    [
        get("asciiFullname").map(str::to_string),
        get("fullname").map(str::to_string),
        joined("asciiInitials", "asciiSurname"),
        joined("initials", "surname"),
    ]
    .into_iter()
    .flatten()
    .map(|name| name.split_whitespace().collect::<Vec<_>>().join(" "))
    .find(|name| is_latin_name(name))
}

/// Has a letter, and none from the scripts a Latin name would stand in for.
fn is_latin_name(name: &str) -> bool {
    name.chars().any(|c| c.is_ascii_alphabetic())
        && !name.chars().any(|c| {
            matches!(
                c.script(),
                Script::Han | Script::Hiragana | Script::Katakana | Script::Hangul
            )
        })
}

fn han_count(text: &str) -> u64 {
    text.chars().filter(|c| c.script() == Script::Han).count() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn people(xml: &str) -> Vec<(String, u64)> {
        han_people(xml)
            .into_iter()
            .map(|person| (person.name, person.han))
            .collect()
    }

    fn person(name: &str, han: u64) -> (String, u64) {
        (name.to_string(), han)
    }

    #[test]
    fn an_author_with_a_han_name_and_an_ascii_name() {
        let xml = r#"<rfc><front>
            <author fullname="奥 一穂" asciiFullname="Kazuho Oku"><organization>Fastly</organization></author>
        </front></rfc>"#;
        assert_eq!(people(xml), [person("Kazuho Oku", 3)]);
    }

    #[test]
    fn the_runs_under_a_person_are_listed_once_each() {
        let xml = r#"<author fullname="郑好棉" asciiFullname="Haomian Zheng">
            <organization ascii="Huawei Technologies">华为技术有限公司</organization>
            <address><postal><city ascii="Dongguan">东莞</city><country>中国</country></postal>
            <email>x@example.com</email></address>
            <organization>华为技术有限公司</organization>
        </author>"#;
        assert_eq!(
            han_people(xml)[0].runs,
            ["郑好棉", "华为技术有限公司", "东莞", "中国"]
        );
        // A character reference continues the run it is in; an element ends it.
        let xml = r#"<author fullname="Kazuho Oku"><organization>奥&#x3000;一&#x7A42;<br/>東京</organization></author>"#;
        assert_eq!(han_people(xml)[0].runs, ["奥　一穂", "東京"]);
    }

    #[test]
    fn a_contact_counts_like_an_author() {
        let xml = r#"<t><contact asciiFullname="Kazuho Oku" fullname="奥 一穂"/></t>"#;
        assert_eq!(people(xml), [person("Kazuho Oku", 3)]);
    }

    #[test]
    fn han_under_the_person_is_theirs() {
        let xml = r#"<author fullname="郑好棉" asciiFullname="Haomian Zheng">
            <organization ascii="Huawei Technologies">华为技术有限公司</organization>
            <address><postal><city ascii="Dongguan">东莞</city></postal></address>
        </author>"#;
        assert_eq!(people(xml), [person("Haomian Zheng", 3 + 8 + 2)]);
    }

    #[test]
    fn a_latin_full_name_serves_when_there_is_no_ascii_one() {
        let xml = r#"<author fullname="Martin J. Dürst" initials="M.J." surname="Dürst">
            <organization>Aoyama Gakuin University (青山学院大学)</organization>
        </author>"#;
        assert_eq!(people(xml), [person("Martin J. Dürst", 6)]);
    }

    #[test]
    fn initials_and_surname_serve_when_the_full_name_is_han() {
        let xml = r#"<author fullname="刘彦梅" initials="Y." surname="Liu"/>"#;
        assert_eq!(people(xml), [person("Y. Liu", 3)]);
        let xml =
            r#"<author fullname="刘彦梅" surname="刘" asciiSurname="Liu" asciiInitials="Y."/>"#;
        assert_eq!(people(xml), [person("Y. Liu", 4)]);
    }

    #[test]
    fn people_without_han_or_without_a_latin_name_are_left_out() {
        let xml = r#"<front>
            <author fullname="Jennifer Richards"><organization>Example</organization></author>
            <author fullname="刘彦梅"/>
            <organization>华为</organization>
        </front>"#;
        assert!(people(xml).is_empty());
    }

    #[test]
    fn every_mention_is_listed_in_order() {
        let xml = r#"<rfc>
            <front><author fullname="刘彦梅" asciiFullname="Yanmei Liu"/></front>
            <back><reference><front><author fullname="大久保　智史" asciiFullname="Tomofumi Okubo"/></front></reference>
            <section><author fullname="刘彦梅" asciiFullname="Yanmei Liu"/></section></back>
        </rfc>"#;
        assert_eq!(
            people(xml),
            [
                person("Yanmei Liu", 3),
                person("Tomofumi Okubo", 5),
                person("Yanmei Liu", 3)
            ]
        );
    }

    #[test]
    fn character_references_are_decoded() {
        let xml = r#"<author fullname="&#x5965; &#19968;&#x7A42;" asciiFullname="Kazuho Oku">
            <organization>&#x5B57;</organization>
        </author>"#;
        assert_eq!(people(xml), [person("Kazuho Oku", 4)]);
    }

    #[test]
    fn comments_and_other_elements_are_not_people() {
        let xml = r#"<rfc>
            <!-- <author fullname="奥 一穂" asciiFullname="Kazuho Oku"/> -->
            <t>奥 一穂</t>
            <author fullname="Kazuho Oku"><!-- 奥 一穂 --></author>
        </rfc>"#;
        assert!(people(xml).is_empty());
    }

    #[test]
    fn a_doctype_with_entities_and_undeclared_entities_are_tolerated() {
        let xml = r#"<?xml version="1.0"?>
            <!DOCTYPE rfc [ <!ENTITY nbsp "&#160;"> <!ENTITY rfc2119 SYSTEM "reference.RFC.2119.xml"> ]>
            <rfc><front><author fullname="奥 一穂" asciiFullname="Kazuho&nbsp;Oku">
                <organization>A &amp; B &nosuch; AT&T</organization>
            </author></front>&rfc2119;</rfc>"#;
        assert_eq!(people(xml), [person("Kazuho Oku", 3)]);
    }

    #[test]
    fn broken_markup_keeps_what_was_found_before_it() {
        let xml = r#"<rfc><author fullname="刘彦梅" asciiFullname="Yanmei Liu"></author>
            <t>unclosed <author fullname="奥 一穂" asciiFullname="Kazuho Oku"> <b></rfc"#;
        assert_eq!(people(xml), [person("Yanmei Liu", 3)]);
        assert!(people("not xml at all < > &").is_empty());
        assert!(people("").is_empty());
    }
}
