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

/// The elements that describe one person.
const PERSON_ELEMENTS: [&str; 2] = ["author", "contact"];

/// A person whose `<author>` or `<contact>` element contains Han characters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HanPerson {
    /// The person's name in Latin letters, e.g. `Kazuho Oku`.
    pub name: String,
    /// Han characters in the element: the name, and any organization or address under it.
    pub han: u64,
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
                    person.han += han_in_attributes(&start);
                    *depth += 1;
                }
                None if is_person(&start) => current = Some((Person::from_element(&start), 0)),
                None => {}
            },
            Event::Empty(start) => match &mut current {
                Some((person, _)) => person.han += han_in_attributes(&start),
                None if is_person(&start) => {
                    people.extend(Person::from_element(&start).finish());
                }
                None => {}
            },
            Event::End(_) => match &mut current {
                Some((_, depth)) if *depth > 0 => *depth -= 1,
                Some(_) => people.extend(current.take().and_then(|(person, _)| person.finish())),
                None => {}
            },
            Event::Text(text) => {
                if let Some((person, _)) = &mut current {
                    person.han += han_count(&text);
                }
            }
            Event::CData(text) => {
                if let Some((person, _)) = &mut current {
                    person.han += han_count(&text);
                }
            }
            // A character reference in text, such as `&#x5965;`.
            Event::GeneralRef(reference) => {
                if let (Some((person, _)), Ok(Some(c))) =
                    (&mut current, reference.resolve_char_ref())
                {
                    person.han += u64::from(is_han(c));
                }
            }
            Event::Comment(_) | Event::Decl(_) | Event::PI(_) | Event::DocType(_) => {}
        }
    }
    people
}

/// A person while their element is being read.
struct Person {
    name: Option<String>,
    han: u64,
}

impl Person {
    fn from_element(start: &BytesStart) -> Person {
        Person {
            name: latin_name(start),
            han: han_in_attributes(start),
        }
    }

    fn finish(self) -> Option<HanPerson> {
        let name = self.name?;
        (self.han > 0).then_some(HanPerson {
            name,
            han: self.han,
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

fn han_in_attributes(start: &BytesStart) -> u64 {
    attributes(start)
        .iter()
        .map(|(_, value)| han_count(value))
        .sum()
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

fn is_han(c: char) -> bool {
    c.script() == Script::Han
}

fn han_count(text: &str) -> u64 {
    text.chars().filter(|&c| is_han(c)).count() as u64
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
