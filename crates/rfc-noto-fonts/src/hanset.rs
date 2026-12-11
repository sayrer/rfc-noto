//! Telling whose a document's Han characters are from the characters themselves.
//!
//! Each language uses its own selection of Han characters, and before Unicode each had a
//! national character set holding its selection: GB 2312 for Simplified Chinese, JIS X 0208
//! for Japanese, Big5 for Traditional Chinese. A character in only one of them gives its
//! document away: 穂 is only in the Japanese set, 刘 only in the Simplified Chinese one.
//! Two together can too: 学 is not Traditional and 嶋 is not Simplified, so a document
//! with both is Japanese.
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

/// Which of [`FACES`] have the Han character in their national set, in the same order.
/// Only meaningful for Han: the sets hold kana and other scripts too.
fn membership(c: char) -> [bool; 3] {
    let mut buffer = [0u8; 4];
    let text: &str = c.encode_utf8(&mut buffer);
    let bytes = |encoding: &'static Encoding| {
        let (bytes, _, unmappable) = encoding.encode(text);
        (!unmappable && bytes.len() == 2).then(|| [bytes[0], bytes[1]])
    };
    [
        // GB 2312's Han: rows 16 to 87.
        bytes(GBK).is_some_and(|[lead, trail]| (0xB0..=0xF7).contains(&lead) && trail >= 0xA1),
        // Big5, which `encoding_rs` encodes without the Hong Kong additions.
        bytes(BIG5).is_some(),
        // JIS X 0208's Han: rows 16 to 84, without the NEC and IBM extensions.
        bytes(SHIFT_JIS).is_some_and(|[lead, _]| {
            (0x88..=0x9F).contains(&lead) || (0xE0..=0xEA).contains(&lead)
        }),
    ]
}

/// The suffix of the Noto Sans CJK face for a document's Han characters: the face whose
/// national set holds the most of them, among those `people` allows.
///
/// `people` is what the names of the people the Han belongs to say, if anything (see
/// [`crate::names`]). A Japanese or Korean name settles it. A Chinese name leaves the
/// characters to say whether that is Simplified or Traditional.
pub(crate) fn han_face(
    han: impl IntoIterator<Item = char>,
    people: Option<HanRegion>,
) -> &'static str {
    let allowed: &[usize] = match people {
        Some(HanRegion::Japanese) => return "jp",
        Some(HanRegion::Korean) => return "kr",
        Some(HanRegion::Chinese) => &[0, 1],
        None => &[0, 1, 2],
    };
    let mut held = [0u32; 3];
    for c in han {
        for (count, member) in held.iter_mut().zip(membership(c)) {
            *count += u32::from(member);
        }
    }
    let mut best = allowed[0];
    for &face in allowed {
        // Strictly more: an equal count leaves the earlier, preferred face.
        if held[face] > held[best] {
            best = face;
        }
    }
    FACES[best]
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
        assert_eq!(membership('嶋'), [false, true, true]);
        assert_eq!(membership('陳'), [false, true, true]);
        assert_eq!(membership('学'), [true, false, true]);
        assert_eq!(membership('気'), [false, false, true]);
        // Han that none of the three has.
        assert_eq!(membership('鈯'), [false, false, false]);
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
        // 学 is not Traditional, 嶋 is not Simplified: Aoyama Gakuin, and Oshima.
        assert_eq!(face("青山学院大学嶋俊介", None), "jp");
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
