//! Telling whose a document's Han characters are from the characters themselves.
//!
//! Each language uses its own selection of Han characters, and before Unicode each had a
//! national character set holding its selection: GB 2312 for Simplified Chinese, JIS X 0208
//! for Japanese, Big5 for Traditional Chinese. A character in only one of them gives its
//! document away: 穂 is only in the Japanese set, 刘 only in the Simplified Chinese one.
//! Two together can too: 東 is not Simplified and 学 is not Traditional, so 東京大学 is
//! Japanese.
//!
//! Membership is read off the legacy encoders `encoding_rs` already carries, held to the
//! byte ranges of the original standards: the encoders also accept later vendor additions,
//! and GBK accepts nearly every Han character.

use encoding_rs::{BIG5, Encoding, GBK, SHIFT_JIS};

use crate::HanRegion;

/// The Noto Sans CJK faces Han can be drawn from when nothing but Han is there to decide.
/// In order of preference when the characters fit more than one equally: characters found
/// in all three sets are most often Chinese in these documents, and of the documents
/// whose characters are Japanese or Traditional Chinese but not Simplified, more are
/// Chinese.
const FACES: [&str; 3] = ["sc", "tc", "jp"];

/// Which of [`FACES`] have the character in their national set, in the same order.
///
/// Only ideographs count. The sets also hold kana, radicals and symbols such as 〇, which
/// say nothing of a language, and the encoders reach past the original standards into
/// later additions (Hong Kong's, in Big5), which are held out by their byte ranges.
fn membership(c: char) -> [bool; 3] {
    if !matches!(u32::from(c), 0x3400..=0x4DBF | 0x4E00..=0x9FFF) {
        return [false; 3];
    }
    let mut buffer = [0u8; 4];
    let text: &str = c.encode_utf8(&mut buffer);
    let bytes = |encoding: &'static Encoding| {
        let (bytes, _, unmappable) = encoding.encode(text);
        (!unmappable && bytes.len() == 2).then(|| [bytes[0], bytes[1]])
    };
    [
        // GB 2312's Han: rows 16 to 87.
        bytes(GBK).is_some_and(|[lead, trail]| (0xB0..=0xF7).contains(&lead) && trail >= 0xA1),
        // Big5's Han: the frequently used characters, A440 to C67E, and the less
        // frequently used ones, C940 to F9D5.
        bytes(BIG5).is_some_and(|[lead, trail]| {
            let code = u16::from_be_bytes([lead, trail]);
            (0xA440..=0xC67E).contains(&code) || (0xC940..=0xF9D5).contains(&code)
        }),
        // JIS X 0208's Han: rows 16 to 84, without the NEC and IBM extensions.
        bytes(SHIFT_JIS).is_some_and(|[lead, _]| {
            (0x88..=0x9F).contains(&lead) || (0xE0..=0xEA).contains(&lead)
        }),
    ]
}

/// The faces `people` allows, as indexes into [`FACES`], or the face itself when the
/// people settle it.
///
/// `people` is what the names of the people the Han belongs to say, if anything (see
/// [`crate::names`]). A Japanese or Korean name settles it. A Chinese name leaves the
/// characters to say whether that is Simplified or Traditional.
fn allowed(people: Option<HanRegion>) -> Result<&'static [usize], &'static str> {
    match people {
        Some(HanRegion::Japanese) => Err("jp"),
        Some(HanRegion::Korean) => Err("kr"),
        Some(HanRegion::Chinese) => Ok(&[0, 1]),
        None => Ok(&[0, 1, 2]),
    }
}

/// How many of the Han characters each of [`FACES`] holds, and how many are in any of
/// them. A character in none says nothing, and is not counted.
fn held(han: impl IntoIterator<Item = char>) -> ([u32; 3], u32) {
    let mut held = [0u32; 3];
    let mut total = 0;
    for c in han {
        let membership = membership(c);
        total += u32::from(membership.contains(&true));
        for (count, member) in held.iter_mut().zip(membership) {
            *count += u32::from(member);
        }
    }
    (held, total)
}

/// The suffix of the Noto Sans CJK face for these Han characters: the face whose
/// national set holds the most of them, among those `people` allows.
pub(crate) fn han_face(
    han: impl IntoIterator<Item = char>,
    people: Option<HanRegion>,
) -> &'static str {
    let allowed = match allowed(people) {
        Ok(allowed) => allowed,
        Err(face) => return face,
    };
    let (held, _) = held(han);
    let mut best = allowed[0];
    for &face in allowed {
        // Strictly more: an equal count leaves the earlier, preferred face.
        if held[face] > held[best] {
            best = face;
        }
    }
    FACES[best]
}

/// The face these Han characters can only be: the one face, among those `people` allows,
/// whose national set holds every one of them. `None` when several do, when none does,
/// and when there are no characters.
pub(crate) fn sole_face(
    han: impl IntoIterator<Item = char>,
    people: Option<HanRegion>,
) -> Option<&'static str> {
    let allowed = match allowed(people) {
        Ok(allowed) => allowed,
        Err(face) => return Some(face),
    };
    let (held, total) = held(han);
    let mut whole = allowed
        .iter()
        .filter(|&&face| total > 0 && held[face] == total);
    match (whole.next(), whole.next()) {
        (Some(&face), None) => Some(FACES[face]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(text: &str, people: Option<HanRegion>) -> &'static str {
        han_face(text.chars(), people)
    }

    #[test]
    fn membership_follows_the_national_sets() {
        // [Simplified Chinese, Traditional Chinese, Japanese]
        assert_eq!(membership('一'), [true, true, true]);
        assert_eq!(membership('刘'), [true, false, false]);
        assert_eq!(membership('穂'), [false, false, true]);
        assert_eq!(membership('嶋'), [false, false, true]);
        assert_eq!(membership('東'), [false, true, true]);
        assert_eq!(membership('陳'), [false, true, true]);
        assert_eq!(membership('学'), [true, false, true]);
        assert_eq!(membership('気'), [false, false, true]);
        // Han that none of the three has.
        assert_eq!(membership('鈯'), [false, false, false]);
        // Not ideographs, though the sets hold them: a number, kana, a radical; and an
        // ideograph only Hong Kong's additions to Big5 hold.
        assert_eq!(membership('〇'), [false, false, false]);
        assert_eq!(membership('カ'), [false, false, false]);
        assert_eq!(membership('⺀'), [false, false, false]);
        assert_eq!(membership('\u{237b4}'), [false, false, false]);
    }

    #[test]
    fn a_character_of_one_set_gives_the_document_away() {
        assert_eq!(face("奥一穂", None), "jp");
        assert_eq!(face("気", None), "jp");
        assert_eq!(face("刘云飞马", None), "sc");
        assert_eq!(face("华为技术有限公司", None), "sc");
    }

    #[test]
    fn two_characters_can_decide_together() {
        // 東 is not Simplified, 学 is not Traditional: the University of Tokyo.
        assert_eq!(face("東京大学", None), "jp");
    }

    #[test]
    fn shared_characters_fall_to_the_preferred_face() {
        // In all three sets.
        assert_eq!(face("水", None), "sc");
        assert_eq!(face("山本桃歌", None), "sc");
        assert_eq!(face("", None), "sc");
        // Traditional Chinese or Japanese, not Simplified.
        assert_eq!(face("陳志華", None), "tc");
        assert_eq!(face("宮崎駿", None), "tc");
        // Characters none of the sets has say nothing.
        assert_eq!(face("鈯", None), "sc");
    }

    #[test]
    fn a_sole_face_holds_every_character_and_no_other_does() {
        let sole = |text: &str, people| sole_face(text.chars(), people);
        assert_eq!(sole("奥一穂", None), Some("jp"));
        assert_eq!(sole("刘云飞马", None), Some("sc"));
        assert_eq!(sole("東京大学", None), Some("jp"));
        // Several faces hold them all.
        assert_eq!(sole("水", None), None);
        assert_eq!(sole("宮崎駿", None), None);
        assert_eq!(sole("青山学院大学", None), None);
        // No face holds them all, and nothing to hold.
        assert_eq!(sole("刘穂", None), None);
        assert_eq!(sole("", None), None);
        // Characters that are in no set say nothing: they neither decide nor prevent it.
        assert_eq!(sole("〇", None), None);
        assert_eq!(sole("鈯", None), None);
        assert_eq!(sole("奥一穂〇鈯", None), Some("jp"));
        // The people narrow it.
        assert_eq!(sole("宮崎駿", Some(HanRegion::Chinese)), Some("tc"));
        assert_eq!(sole("水", Some(HanRegion::Chinese)), None);
        assert_eq!(sole("水", Some(HanRegion::Japanese)), Some("jp"));
    }

    #[test]
    fn the_people_narrow_the_choice() {
        assert_eq!(face("宮崎駿", Some(HanRegion::Japanese)), "jp");
        assert_eq!(face("山本桃歌", Some(HanRegion::Japanese)), "jp");
        assert_eq!(face("刘云飞马", Some(HanRegion::Japanese)), "jp");
        assert_eq!(face("金正恩", Some(HanRegion::Korean)), "kr");
        // A Chinese name: the characters say which Chinese.
        assert_eq!(face("刘云飞马", Some(HanRegion::Chinese)), "sc");
        assert_eq!(face("陳志華", Some(HanRegion::Chinese)), "tc");
        assert_eq!(face("水", Some(HanRegion::Chinese)), "sc");
        // Never Japanese, whatever the characters.
        assert_eq!(face("穂", Some(HanRegion::Chinese)), "sc");
    }
}
