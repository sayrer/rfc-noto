//! Which Noto Sans CJK face each of a document's CJK characters is cut from.
//!
//! Han characters are shared by Chinese, Japanese and Korean, and each language draws
//! them differently, so one family comes as a face per region. A document can hold more
//! than one language: a Japanese name among Chinese ones, a Korean example beside a
//! Japanese university. So the face is chosen for each run of CJK text, and a character
//! goes to the face of the runs it is found in.
//!
//! Kana is always Japanese, Hangul Korean, and Bopomofo Traditional Chinese. For Han, a
//! run decides for itself when it can:
//!
//! 1. its author marked it with a language, with `xml:lang`;
//! 2. it has Kana, Hangul or Bopomofo in it;
//! 3. it is the text of a person whose name is recognised (see [`crate::names`]);
//! 4. its Han fits only one national character set (see [`crate::hanset`]).
//!
//! The first is the only one that is not a guess, and no document in the archive uses it
//! yet. It is there so that an author can correct a face the others get wrong.
//!
//! A run that cannot decide takes the document's face, which is found the same way from
//! everything in the document: Kana anywhere, then the people, then the one character set
//! all the Han fits, then Hangul anywhere, then the set that holds the most.
//!
//! One font serves each character, so a character found in runs of two languages goes to
//! the one it is found in most.

use std::collections::{BTreeMap, HashMap};

use rfc_noto_core::{HanPerson, RunCounts, RunLangs, is_cjk_letter};
use unicode_script::{Script, UnicodeScript};

use crate::HanRegion;
use crate::hanset::{han_face, sole_face};
use crate::names::{han_region, name_region};

/// What a document's text says about its CJK, beyond which characters it has: the scan's
/// `cjk_runs` and `han_people`, merged over the document's files.
#[derive(Debug, Clone, Default)]
pub struct CjkText {
    /// Each distinct run of CJK text and how often it occurs.
    pub runs: RunCounts,
    /// The people whose entries contain Han characters.
    pub people: Vec<HanPerson>,
    /// The runs their author marked with a CJK language, and the language tag of each.
    pub langs: RunLangs,
}

/// Preference among faces a character is found in equally often, after the document's.
const FACE_ORDER: [&str; 5] = ["sc", "tc", "jp", "kr", "hk"];

/// The face of each CJK character of a document.
#[derive(Debug, Default)]
pub(crate) struct CjkFaces {
    /// The document's face, for characters no run places. `None` when the document has
    /// no CJK letters.
    document: Option<&'static str>,
    /// Characters whose runs place them.
    by_character: HashMap<u32, &'static str>,
}

impl CjkFaces {
    /// From the document's characters alone, and what its people say, if anything.
    pub(crate) fn of_document(codepoints: &[u32], people: Option<HanRegion>) -> CjkFaces {
        CjkFaces {
            document: document_face(codepoints, people),
            by_character: HashMap::new(),
        }
    }

    /// From the document's characters and its text.
    pub(crate) fn of_text(codepoints: &[u32], text: &CjkText) -> CjkFaces {
        let Some(document) = document_face(codepoints, han_region(&text.people)) else {
            return CjkFaces::default();
        };
        // Whose each run is, for the runs that are someone's. The first person to claim
        // a run keeps it.
        let mut owners: HashMap<&str, HanRegion> = HashMap::new();
        for person in &text.people {
            if let Some(region) = name_region(&person.name) {
                for run in &person.runs {
                    owners.entry(run.as_str()).or_insert(region);
                }
            }
        }

        // For each character, how often it is found in runs of each face.
        let mut found: BTreeMap<u32, BTreeMap<&'static str, u64>> = BTreeMap::new();
        for (run, &count) in &text.runs {
            let language = text.langs.get(run).map(String::as_str);
            let owner = owners.get(run.as_str()).copied();
            let face = run_face(run, language, owner).unwrap_or(document);
            for c in run.chars().filter(|&c| c != ' ') {
                *found
                    .entry(u32::from(c))
                    .or_default()
                    .entry(face)
                    .or_insert(0) += count;
            }
        }
        let by_character = found
            .into_iter()
            .map(|(codepoint, faces)| {
                let most = faces.values().copied().max().unwrap_or(0);
                let face = std::iter::once(document)
                    .chain(FACE_ORDER)
                    .find(|face| faces.get(face) == Some(&most))
                    .unwrap_or(document);
                (codepoint, face)
            })
            .collect();
        CjkFaces {
            document: Some(document),
            by_character,
        }
    }

    /// The suffix of the face for this character, by its script. `None` when the document
    /// gives a character that is not a CJK letter no face to go with.
    pub(crate) fn face(&self, codepoint: u32, script: Script) -> Option<&'static str> {
        match script {
            Script::Hiragana | Script::Katakana => Some("jp"),
            Script::Hangul => Some("kr"),
            Script::Bopomofo => Some("tc"),
            _ => self.by_character.get(&codepoint).copied().or(self.document),
        }
    }
}

/// The face for text in a language, by its tag in lower case. `None` for a tag that is
/// not Chinese, Japanese or Korean.
///
/// Chinese is told apart by the tag's script or region: `zh-Hant` and `zh-TW` are
/// Traditional, `zh-Hans`, `zh-CN` and `zh-SG` Simplified, and `zh-HK`, `zh-MO` and
/// Cantonese (`yue`) Hong Kong's. A tag that says only "Chinese" leaves Simplified or
/// Traditional to the characters.
fn language_face(tag: &str, han: impl IntoIterator<Item = char>) -> Option<&'static str> {
    let mut subtags = tag.split('-');
    let primary = subtags.next().unwrap_or_default();
    let rest: Vec<&str> = subtags.collect();
    let any = |wanted: &[&str]| rest.iter().any(|subtag| wanted.contains(subtag));
    match primary {
        "ja" => Some("jp"),
        "ko" => Some("kr"),
        "zh" | "cmn" | "yue" | "wuu" | "hak" | "nan" | "lzh" => Some(if any(&["hk", "mo"]) {
            "hk"
        } else if any(&["hant", "tw"]) {
            "tc"
        } else if any(&["hans", "cn", "sg"]) {
            "sc"
        } else if primary == "yue" {
            "hk"
        } else {
            han_face(han, Some(HanRegion::Chinese))
        }),
        _ => None,
    }
}

/// The face a run decides for itself, if it can. `language` is the tag its author marked
/// it with, and `owner` the region of the person whose text it is, if it has either.
fn run_face(run: &str, language: Option<&str>, owner: Option<HanRegion>) -> Option<&'static str> {
    let han = || run.chars().filter(|c| c.script() == Script::Han);
    if let Some(face) = language.and_then(|tag| language_face(tag, han())) {
        return Some(face);
    }
    let has = |scripts: &[Script]| run.chars().any(|c| scripts.contains(&c.script()));
    if has(&[Script::Hiragana, Script::Katakana]) {
        return Some("jp");
    }
    if has(&[Script::Hangul]) {
        return Some("kr");
    }
    if has(&[Script::Bopomofo]) {
        return Some("tc");
    }
    match owner {
        // Their name settles the language; for Chinese, the characters say which.
        Some(region) => Some(han_face(han(), Some(region))),
        None => sole_face(han(), None),
    }
}

/// The face of the document as a whole. `None` when it has no CJK letters.
fn document_face(codepoints: &[u32], people: Option<HanRegion>) -> Option<&'static str> {
    let letters = || {
        codepoints
            .iter()
            .filter_map(|&codepoint| char::from_u32(codepoint))
            .filter(|&c| is_cjk_letter(c))
    };
    let has = |scripts: &[Script]| letters().any(|c| scripts.contains(&c.script()));
    letters().next()?;
    if has(&[Script::Hiragana, Script::Katakana]) {
        return Some("jp");
    }
    if has(&[Script::Bopomofo]) {
        return Some("tc");
    }
    let han = || letters().filter(|c| c.script() == Script::Han);
    if let Some(face) = sole_face(han(), people) {
        return Some(face);
    }
    // Hangul beside Han that could be anyone's: Korean. Han that fits one character set
    // only, or belongs to recognised people, is not made Korean by an example elsewhere.
    if people.is_none() && has(&[Script::Hangul]) {
        return Some("kr");
    }
    Some(han_face(han(), people))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codepoints(text: &str) -> Vec<u32> {
        text.chars().map(u32::from).collect()
    }

    fn document(text: &str, people: Option<HanRegion>) -> Option<&'static str> {
        document_face(&codepoints(text), people)
    }

    /// A document made of these runs, each once, and these people.
    fn text(runs: &[&str], people: &[(&str, &[&str])]) -> (Vec<u32>, CjkText) {
        let mut counts = RunCounts::new();
        for run in runs {
            *counts.entry(run.to_string()).or_insert(0) += 1;
        }
        let people = people
            .iter()
            .map(|(name, runs)| HanPerson {
                name: name.to_string(),
                han: runs.iter().map(|run| run.chars().count() as u64).sum(),
                runs: runs.iter().map(|run| run.to_string()).collect(),
            })
            .collect();
        (
            codepoints(&runs.concat()),
            CjkText {
                runs: counts,
                people,
                langs: RunLangs::new(),
            },
        )
    }

    /// The face of each character of `characters` in that document.
    fn faces(runs: &[&str], people: &[(&str, &[&str])], characters: &str) -> Vec<&'static str> {
        let (codepoints, text) = text(runs, people);
        let faces = CjkFaces::of_text(&codepoints, &text);
        characters
            .chars()
            .map(|c| faces.face(u32::from(c), c.script()).unwrap_or("none"))
            .collect()
    }

    #[test]
    fn the_document_face_follows_its_scripts_people_and_character_sets() {
        assert_eq!(document("plain \u{2192}", None), None);
        assert_eq!(document("，", None), None);
        assert_eq!(document("字", None), Some("sc"));
        assert_eq!(document("字カ", None), Some("jp"));
        assert_eq!(document("字한", None), Some("kr"));
        assert_eq!(document("한", None), Some("kr"));
        assert_eq!(document("字ㄅ", None), Some("tc"));
        assert_eq!(document("字カ한", None), Some("jp"));
        assert_eq!(document("奥一穂", None), Some("jp"));
        assert_eq!(document("陳志華", None), Some("tc"));
        assert_eq!(document("字", Some(HanRegion::Japanese)), Some("jp"));
        assert_eq!(document("陳", Some(HanRegion::Chinese)), Some("tc"));
    }

    #[test]
    fn hangul_elsewhere_does_not_make_placed_han_korean() {
        // A Japanese university's name, with a Korean example in the same document.
        assert_eq!(document("青山学院大学納豆고양", None), Some("jp"));
        assert_eq!(document("刘고양", None), Some("sc"));
        assert_eq!(document("字고양", Some(HanRegion::Chinese)), Some("sc"));
        // Han that could be anyone's is Korean beside Hangul.
        assert_eq!(document("山本고양", None), Some("kr"));
    }

    #[test]
    fn a_run_with_kana_or_hangul_decides_for_its_han() {
        // 東京 could be Traditional Chinese alone; beside Kana it is Japanese. 字 has no
        // such run and takes the document's face, which Kana anywhere makes Japanese.
        assert_eq!(
            faces(&["東京タワー", "字"], &[], "東京タ字"),
            ["jp", "jp", "jp", "jp"]
        );
        assert_eq!(
            faces(&["洪吉童 홍길동", "刘"], &[], "洪吉童홍刘"),
            ["kr", "kr", "kr", "kr", "sc"]
        );
    }

    #[test]
    fn a_run_that_fits_one_character_set_decides() {
        // A Chinese name in a Japanese document, and a Japanese one in a Chinese document.
        assert_eq!(
            faces(&["東京タワー", "刘云飞"], &[], "東刘云飞"),
            ["jp", "sc", "sc", "sc"]
        );
        assert_eq!(
            faces(&["华为技术有限公司", "奥 一穂"], &[], "华为奥一穂"),
            ["sc", "sc", "jp", "jp", "jp"]
        );
    }

    #[test]
    fn a_persons_run_follows_their_name() {
        // 山本 桃歌 fits every set; her name says Japanese. 李江涛's says Chinese.
        let people: &[(&str, &[&str])] = &[
            ("Momoka Yamamoto", &["山本 桃歌"]),
            ("Jiangtao Li", &["李江涛"]),
        ];
        assert_eq!(
            faces(&["山本 桃歌", "李江涛", "水"], people, "山本桃歌李江涛"),
            ["jp", "jp", "jp", "jp", "sc", "sc", "sc"]
        );
        // A Chinese name leaves Simplified or Traditional to the characters.
        let people: &[(&str, &[&str])] = &[("Zhihua Chen", &["陳志華"])];
        assert_eq!(faces(&["陳志華"], people, "陳志華"), ["tc", "tc", "tc"]);
        // A name that is not recognised decides nothing.
        let people: &[(&str, &[&str])] = &[("Martin J. Dürst", &["山本"])];
        assert_eq!(faces(&["山本"], people, "山本"), ["sc", "sc"]);
    }

    #[test]
    fn a_language_tag_names_its_face() {
        let face = |tag: &str, han: &str| language_face(tag, han.chars());
        assert_eq!(face("ja", "東京"), Some("jp"));
        assert_eq!(face("ja-jp", "東京"), Some("jp"));
        assert_eq!(face("ko", "洪吉童"), Some("kr"));
        assert_eq!(face("zh-hant", "水"), Some("tc"));
        assert_eq!(face("zh-tw", "水"), Some("tc"));
        assert_eq!(face("zh-hans", "水"), Some("sc"));
        assert_eq!(face("zh-cn", "陳"), Some("sc"));
        assert_eq!(face("zh-hk", "水"), Some("hk"));
        assert_eq!(face("zh-hant-hk", "水"), Some("hk"));
        assert_eq!(face("yue", "水"), Some("hk"));
        assert_eq!(face("yue-hans", "水"), Some("sc"));
        // Only "Chinese": the characters say which.
        assert_eq!(face("zh", "刘"), Some("sc"));
        assert_eq!(face("zh", "陳志華"), Some("tc"));
        assert_eq!(face("cmn", "水"), Some("sc"));
        // Not a CJK language.
        assert_eq!(face("en", "水"), None);
        assert_eq!(face("", "水"), None);
    }

    #[test]
    fn a_run_its_author_marked_follows_the_mark_before_anything_else() {
        // 宮崎駿 alone goes to Traditional Chinese, and 山本 to Simplified. Marked as
        // Japanese they are Japanese, whatever the names and characters say.
        let people: &[(&str, &[&str])] = &[("Jiangtao Li", &["山本"])];
        let (codepoints, mut text) = text(&["宮崎駿", "山本", "東京タワー", "水"], people);
        let of = |text: &CjkText, characters: &str| -> Vec<&'static str> {
            let faces = CjkFaces::of_text(&codepoints, text);
            characters
                .chars()
                .map(|c| faces.face(u32::from(c), c.script()).unwrap_or("none"))
                .collect()
        };
        text.langs.insert("宮崎駿".to_string(), "ja".to_string());
        text.langs.insert("山本".to_string(), "ja".to_string());
        // Even a run with Kana in it, marked as Chinese by its author.
        text.langs
            .insert("東京タワー".to_string(), "zh-hant".to_string());
        assert_eq!(
            of(&text, "宮崎駿山本東京"),
            ["jp", "jp", "jp", "jp", "jp", "tc", "tc"]
        );
        // Kana is Japanese all the same, and the unmarked run takes the document's face.
        assert_eq!(of(&text, "タ水"), ["jp", "jp"]);
        // A tag that is not a CJK language is no mark at all.
        text.langs.insert("宮崎駿".to_string(), "en".to_string());
        assert_eq!(of(&text, "宮"), ["jp"]);
    }

    #[test]
    fn an_undecided_run_takes_the_documents_face() {
        // 水 fits every set. Alone it is Simplified Chinese; in a document whose people
        // are Japanese, it is Japanese.
        assert_eq!(faces(&["水"], &[], "水"), ["sc"]);
        let people: &[(&str, &[&str])] = &[("Kazuho Oku", &["奥 一穂"])];
        assert_eq!(faces(&["奥 一穂", "水"], people, "水"), ["jp"]);
    }

    #[test]
    fn a_character_goes_to_the_face_it_is_found_in_most() {
        // 山 is in a Japanese run twice and a Chinese run once.
        let (codepoints, mut text) = text(&["山のタワー", "刘山"], &[]);
        text.runs.insert("山のタワー".to_string(), 2);
        let faces = CjkFaces::of_text(&codepoints, &text);
        assert_eq!(faces.face(0x5C71, Script::Han), Some("jp"));
        assert_eq!(faces.face(0x5218, Script::Han), Some("sc"));
        // Found equally often: the document's face, here Japanese for its Kana.
        text.runs.insert("山のタワー".to_string(), 1);
        let faces = CjkFaces::of_text(&codepoints, &text);
        assert_eq!(faces.face(0x5C71, Script::Han), Some("jp"));
    }

    #[test]
    fn punctuation_follows_the_runs_it_is_in() {
        assert_eq!(
            faces(&["東京、大阪のタワー", "刘云，飞"], &[], "、，"),
            ["jp", "sc"]
        );
        // In no run: the document's face.
        assert_eq!(faces(&["刘云"], &[], "，"), ["sc"]);
    }

    #[test]
    fn kana_hangul_and_bopomofo_have_their_own_faces() {
        let faces = CjkFaces::of_document(&codepoints("字"), None);
        assert_eq!(faces.face(0x30AB, Script::Katakana), Some("jp"));
        assert_eq!(faces.face(0xD55C, Script::Hangul), Some("kr"));
        assert_eq!(faces.face(0x3105, Script::Bopomofo), Some("tc"));
        // A document with no CJK letters gives other characters no face.
        let faces = CjkFaces::of_document(&codepoints("，"), None);
        assert_eq!(faces.face(0xFF0C, Script::Common), None);
    }
}
