//! Font selection and subsetting, run against the stand-in fonts in `fixtures/` (the real
//! Noto fonts cut down to the characters used here; see `scripts/make-fixtures.sh`).
//! Nothing is downloaded. To run the same tests against the full download instead:
//! `RFC_NOTO_FONTS=data/noto-sans cargo test -p rfc-noto-fonts --test fonts`.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use rfc_noto_fonts::{DocFonts, FontMaker, TRIANGLE};
use skrifa::{FontRef, MetadataProvider};

fn maker() -> &'static FontMaker {
    static MAKER: OnceLock<FontMaker> = OnceLock::new();
    MAKER.get_or_init(|| {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let fonts = match std::env::var_os("RFC_NOTO_FONTS") {
            Some(dir) => root.join(PathBuf::from(dir)),
            None => root.join("fixtures/data/noto-sans"),
        };
        match FontMaker::open(&fonts, &root.join("base-ranges.txt")) {
            Ok(maker) => maker,
            Err(error) => panic!("loading the fonts from {}: {error}", fonts.display()),
        }
    })
}

fn fonts_for(text: &str) -> DocFonts {
    match maker().fonts_for(text.chars().map(u32::from)) {
        Ok(fonts) => fonts,
        Err(error) => panic!("{text:?}: {error}"),
    }
}

/// `(family, characters)` of each font, for comparing against expectations.
fn summary(fonts: &DocFonts) -> Vec<(&str, String)> {
    fonts
        .fonts
        .iter()
        .map(|font| {
            let characters = font
                .codepoints
                .iter()
                .filter_map(|&cp| char::from_u32(cp))
                .collect();
            (font.family.as_str(), characters)
        })
        .collect()
}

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
    // Han alone: Simplified Chinese. The fullwidth comma goes with it.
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
    let Some(ttf) = woofwoof::decompress(&fonts.fonts[0].woff2) else {
        panic!("the emoji WOFF2 could not be decoded");
    };
    let parsed = match FontRef::new(&ttf) {
        Ok(parsed) => parsed,
        Err(error) => panic!("{error}"),
    };
    assert!(
        parsed.axes().is_empty(),
        "the emoji subset is still a variable font"
    );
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
fn each_woff2_holds_exactly_its_characters() {
    let fonts =
        fonts_for("\u{2192}\u{2264} \u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5b57}\u{4e00} \u{915}\u{94d}");
    assert!(fonts.fonts.len() >= 3, "{:?}", summary(&fonts));
    for font in &fonts.fonts {
        assert_eq!(&font.woff2[..4], b"wOF2", "{} is not WOFF2", font.family);
        let Some(ttf) = woofwoof::decompress(&font.woff2) else {
            panic!("{}: WOFF2 could not be decoded", font.family);
        };
        let parsed = match FontRef::new(&ttf) {
            Ok(parsed) => parsed,
            Err(error) => panic!("{}: {error}", font.family),
        };
        let mut mapped: Vec<u32> = parsed.charmap().mappings().map(|(cp, _)| cp).collect();
        mapped.sort_unstable();
        mapped.dedup();
        assert_eq!(mapped, font.codepoints, "{}", font.family);
    }
}

#[test]
fn the_same_subset_is_built_once() {
    let first = fonts_for("\u{2203}\u{2200}");
    let second = fonts_for("x \u{2200} y \u{2203} caf\u{e9}");
    assert_eq!(summary(&first), summary(&second));
    assert!(std::sync::Arc::ptr_eq(
        &first.fonts[0].woff2,
        &second.fonts[0].woff2
    ));
}
