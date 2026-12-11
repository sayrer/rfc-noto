//! Which family each character comes from. Runs against the stand-in fonts in `fixtures/`;
//! see `common/mod.rs`.

mod common;

use common::{fonts_for, maker, mapped, parse, summary, unwoff2};
use rfc_noto_core::HanPerson;
use rfc_noto_fonts::names::han_region;
use rfc_noto_fonts::{CjkText, HanRegion, TRIANGLE};
use skrifa::MetadataProvider;

#[test]
fn base_font_characters_and_the_triangle_need_nothing() {
    // ASCII, Latin-1, curly quotes, Greek and Cyrillic are all in the hosted base font.
    let fonts =
        fonts_for("plain caf\u{e9} \u{201c}x\u{201d} \u{3b1}\u{3b2} \u{434}\u{430} \u{a0}\u{b6}");
    assert!(fonts.fonts.is_empty(), "{:?}", summary(&fonts));
    assert!(fonts.uncovered.is_empty());

    let fonts = fonts_for("\u{25b2}");
    assert!(fonts.fonts.is_empty());
    assert!(fonts.uncovered.is_empty());
    assert!(maker().unusual([TRIANGLE]).is_empty());
}

#[test]
fn diagram_characters_come_from_the_mono_family() {
    let fonts = fonts_for("\u{250c}\u{2500}\u{2510} a \u{2192} b");
    assert_eq!(
        summary(&fonts),
        [(
            "NotoSansMono",
            "\u{2192}\u{2500}\u{250c}\u{2510}".to_string()
        )]
    );
    assert_eq!(
        fonts.fonts[0].unicode_range(),
        "U+2192, U+2500, U+250C, U+2510"
    );
}

#[test]
fn scripts_come_from_their_own_family() {
    let fonts = fonts_for("\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{633}\u{644}\u{627}\u{645}");
    assert_eq!(
        summary(&fonts),
        [
            ("NotoSansArabic", "\u{627}\u{633}\u{644}\u{645}".to_string()),
            ("NotoSansHebrew", "\u{5d5}\u{5dc}\u{5dd}\u{5e9}".to_string()),
        ]
    );
}

#[test]
fn cjk_region_follows_the_document() {
    // Han alone, in characters every region uses: Simplified Chinese. The fullwidth comma
    // goes with it.
    let fonts = fonts_for("\u{5b57}\u{ff0c}");
    assert_eq!(
        summary(&fonts),
        [("NotoSansCJKsc", "\u{5b57}\u{ff0c}".to_string())]
    );
    // Kana anywhere in the document: Japanese, for the Han too.
    let fonts = fonts_for("\u{5b57}\u{30ab}");
    assert_eq!(
        summary(&fonts),
        [("NotoSansCJKjp", "\u{30ab}\u{5b57}".to_string())]
    );
    // Hangul: Korean.
    let fonts = fonts_for("\u{5b57}\u{d55c}");
    assert_eq!(
        summary(&fonts),
        [("NotoSansCJKkr", "\u{5b57}\u{d55c}".to_string())]
    );
}

#[test]
fn han_alone_follows_the_character_set_it_fits() {
    let family = |text: &str| {
        let fonts = fonts_for(text);
        summary(&fonts)
            .into_iter()
            .map(|(family, _)| family.to_string())
            .collect::<Vec<_>>()
    };
    // In the Japanese national set only.
    assert_eq!(family("\u{7a42}\u{4e00}"), ["NotoSansCJKjp"]);
    // In the Simplified Chinese set only.
    assert_eq!(family("\u{5218}\u{4e00}"), ["NotoSansCJKsc"]);
    // Traditional Chinese or Japanese, not Simplified: Traditional Chinese.
    assert_eq!(family("\u{9673}\u{4e00}"), ["NotoSansCJKtc"]);
    // Kana still decides before any of that.
    assert_eq!(family("\u{9673}\u{30ab}"), ["NotoSansCJKjp"]);
}

#[test]
fn han_alone_follows_the_people_it_belongs_to() {
    let region = |text: &str, han| {
        let fonts = match maker().fonts_for_region(text.chars().map(u32::from), han) {
            Ok(fonts) => fonts,
            Err(error) => panic!("fonts for {text:?}: {error}"),
        };
        summary(&fonts)
            .into_iter()
            .map(|(family, _)| family.to_string())
            .collect::<Vec<_>>()
    };
    // The names of the people the Han belongs to decide its face.
    let japanese = han_region(&[HanPerson {
        name: "Kazuho Oku".to_string(),
        han: 3,
        runs: Vec::new(),
    }]);
    assert_eq!(japanese, Some(HanRegion::Japanese));
    assert_eq!(region("\u{5b57}", japanese), ["NotoSansCJKjp"]);
    assert_eq!(
        region("\u{5b57}", Some(HanRegion::Korean)),
        ["NotoSansCJKkr"]
    );
    assert_eq!(
        region("\u{5b57}", Some(HanRegion::Chinese)),
        ["NotoSansCJKsc"]
    );
    assert_eq!(region("\u{5b57}", None), ["NotoSansCJKsc"]);
    // A Chinese name leaves Simplified or Traditional to the characters, and a Japanese
    // one overrides them.
    assert_eq!(
        region("\u{9673}", Some(HanRegion::Chinese)),
        ["NotoSansCJKtc"]
    );
    assert_eq!(region("\u{9673}", japanese), ["NotoSansCJKjp"]);
    assert_eq!(region("\u{5218}", japanese), ["NotoSansCJKjp"]);
    // Kana anywhere in the document still comes first.
    assert_eq!(
        region("\u{5b57}\u{30ab}", Some(HanRegion::Chinese)),
        ["NotoSansCJKjp"]
    );
    // Hangul does not: it is Korean itself, and the Han stays its people's.
    assert_eq!(
        region("\u{5b57}\u{d55c}", Some(HanRegion::Japanese)),
        ["NotoSansCJKjp", "NotoSansCJKkr"]
    );
}

#[test]
fn each_run_of_text_gets_its_own_face() {
    // A Japanese university and a Korean example in one document, as in
    // draft-duerst-eai-mailto, and a Chinese name beside a Japanese one.
    let text = |runs: &[&str]| CjkText {
        runs: runs.iter().map(|run| (run.to_string(), 1)).collect(),
        people: Vec::new(),
        langs: Default::default(),
    };
    let fonts = |runs: &[&str]| {
        let codepoints = runs.concat().chars().map(u32::from).collect::<Vec<_>>();
        match maker().fonts_for_text(codepoints, &text(runs)) {
            Ok(fonts) => fonts,
            Err(error) => panic!("fonts for {runs:?}: {error}"),
        }
    };
    assert_eq!(
        summary(&fonts(&["\u{7a42}\u{4e00}", "\u{5b57}\u{d55c}"])),
        [
            ("NotoSansCJKjp", "\u{4e00}\u{7a42}".to_string()),
            ("NotoSansCJKkr", "\u{5b57}\u{d55c}".to_string())
        ]
    );
    assert_eq!(
        summary(&fonts(&["\u{5218}", "\u{7a42}", "\u{9673}\u{30ab}"])),
        [
            ("NotoSansCJKjp", "\u{30ab}\u{7a42}\u{9673}".to_string()),
            ("NotoSansCJKsc", "\u{5218}".to_string())
        ]
    );
}

#[test]
fn characters_without_a_family_are_reported() {
    // U+0378 is not an assigned character, so no font has it.
    let fonts = fonts_for("\u{378} \u{5b57}");
    assert_eq!(fonts.uncovered, [0x378]);
    assert_eq!(summary(&fonts), [("NotoSansCJKsc", "\u{5b57}".to_string())]);
}

#[test]
fn emoji_come_from_the_emoji_font_and_nothing_else_does() {
    // The emoji font also has digits and arrows; those still come from their own families.
    let fonts = fonts_for("\u{2705} \u{274c} \u{1f600} 1 \u{2192}");
    assert_eq!(
        summary(&fonts),
        [
            ("NotoEmoji", "\u{2705}\u{274c}\u{1f600}".to_string()),
            ("NotoSansMono", "\u{2192}".to_string()),
        ]
    );
    assert!(fonts.uncovered.is_empty());

    // The source is a variable font; the mini font must be a plain static one.
    let sfnt = unwoff2(&fonts.fonts[0].woff2);
    assert!(
        parse(&sfnt).axes().is_empty(),
        "the emoji subset is still a variable font"
    );
    assert_eq!(mapped(&sfnt), fonts.fonts[0].codepoints);
    assert!(
        fonts.fonts[0].woff2.len() < 8_000,
        "{} bytes",
        fonts.fonts[0].woff2.len()
    );
}

#[test]
fn tangut_comes_from_its_serif_family() {
    let fonts = fonts_for("\u{17000}\u{17001}");
    assert_eq!(
        summary(&fonts),
        [("NotoSerifTangut", "\u{17000}\u{17001}".to_string())]
    );
}

#[test]
fn text_marked_with_a_language_gets_that_languages_face() {
    // U+5B57 is in every character set and would be Simplified Chinese by itself. Marked
    // with xml:lang, it is drawn as its author says.
    let face = |language: &str| {
        let text = CjkText {
            runs: [("\u{5b57}".to_string(), 1)].into_iter().collect(),
            people: Vec::new(),
            langs: [("\u{5b57}".to_string(), language.to_string())]
                .into_iter()
                .collect(),
        };
        let fonts = match maker().fonts_for_text([0x5b57], &text) {
            Ok(fonts) => fonts,
            Err(error) => panic!("fonts for {language}: {error}"),
        };
        summary(&fonts)
            .into_iter()
            .map(|(family, _)| family.to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(face("ja"), ["NotoSansCJKjp"]);
    assert_eq!(face("ko"), ["NotoSansCJKkr"]);
    assert_eq!(face("zh-hant"), ["NotoSansCJKtc"]);
    assert_eq!(face("zh-hk"), ["NotoSansCJKhk"]);
    assert_eq!(face("zh"), ["NotoSansCJKsc"]);
    assert_eq!(face("en"), ["NotoSansCJKsc"]);
}
