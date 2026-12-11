//! Telling whose a document's Han characters are from the names of the people they
//! belong to.
//!
//! Han characters are shared by Chinese, Japanese and Korean, and a document's characters
//! alone rarely say which it is: 奥 一穂 is a Japanese name with no kana in it. But RFC XML
//! gives each person an ASCII name too, and "Kazuho Oku" can be recognised as Japanese.

use cjk_name_origin::{NameOriginClassifier, Origin};
use rfc_noto_core::HanPerson;

use crate::HanRegion;

/// The region of a person's name written in Latin letters, if it is recognisably
/// Japanese, Chinese or Korean. `None` for names of other origins and for names that could
/// be more than one of the three.
pub fn name_region(name: &str) -> Option<HanRegion> {
    static CLASSIFIER: NameOriginClassifier = NameOriginClassifier::new();
    match CLASSIFIER.classify(name).0 {
        Origin::Japanese => Some(HanRegion::Japanese),
        Origin::Chinese => Some(HanRegion::Chinese),
        Origin::Korean => Some(HanRegion::Korean),
        Origin::Ambiguous => None,
    }
}

/// Whose a document's Han characters are: the region that most of the Han characters
/// belonging to recognisable people fall under. `None` when no person's name is
/// recognised, or when two regions tie.
pub fn han_region(people: &[HanPerson]) -> Option<HanRegion> {
    let mut votes: [(HanRegion, u64); 3] = [
        (HanRegion::Japanese, 0),
        (HanRegion::Korean, 0),
        (HanRegion::Chinese, 0),
    ];
    for person in people {
        if let Some(region) = name_region(&person.name) {
            for vote in &mut votes {
                if vote.0 == region {
                    vote.1 += person.han;
                }
            }
        }
    }
    votes.sort_by_key(|vote| std::cmp::Reverse(vote.1));
    (votes[0].1 > votes[1].1).then_some(votes[0].0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(name: &str, han: u64) -> HanPerson {
        HanPerson {
            name: name.to_string(),
            han,
            runs: Vec::new(),
        }
    }

    #[test]
    fn names_are_recognised() {
        assert_eq!(name_region("Kazuho Oku"), Some(HanRegion::Japanese));
        assert_eq!(name_region("Tomofumi Okubo"), Some(HanRegion::Japanese));
        assert_eq!(name_region("Momoka Yamamoto"), Some(HanRegion::Japanese));
        assert_eq!(name_region("Yanmei Liu"), Some(HanRegion::Chinese));
        assert_eq!(name_region("Haomian Zheng"), Some(HanRegion::Chinese));
        assert_eq!(name_region("Jaehoon Paul Jeong"), Some(HanRegion::Korean));
    }

    #[test]
    fn other_names_decide_nothing() {
        assert_eq!(name_region("Martin J. Dürst"), None);
        assert_eq!(name_region("Jennifer Richards"), None);
        assert_eq!(name_region(""), None);
    }

    #[test]
    fn the_region_with_the_most_han_wins() {
        assert_eq!(han_region(&[]), None);
        assert_eq!(
            han_region(&[person("Kazuho Oku", 3)]),
            Some(HanRegion::Japanese)
        );
        assert_eq!(
            han_region(&[
                person("Kazuho Oku", 3),
                person("Yanmei Liu", 3),
                person("Haomian Zheng", 13)
            ]),
            Some(HanRegion::Chinese)
        );
    }

    #[test]
    fn unrecognised_people_and_ties_decide_nothing() {
        // A university's Japanese name under a German author says nothing by this method.
        assert_eq!(han_region(&[person("Martin J. Dürst", 6)]), None);
        assert_eq!(
            han_region(&[person("Kazuho Oku", 3), person("Yanmei Liu", 3)]),
            None
        );
        assert_eq!(
            han_region(&[person("Martin J. Dürst", 6), person("Kazuho Oku", 3)]),
            Some(HanRegion::Japanese)
        );
    }
}
