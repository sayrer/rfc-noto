//! What a mini font contains: the right characters, the source font's own glyphs, and the
//! tables a browser needs. Runs against the stand-in fonts in `fixtures/`; see
//! `common/mod.rs`.

mod common;

use std::collections::BTreeSet;
use std::sync::Arc;

use common::{
    fonts_for, glyph, glyph_count, has_table, maker, mapped, new_maker, parse, source, summary,
    unwoff2,
};
use skrifa::MetadataProvider;

/// A document that draws on several families: arrows, Hebrew, Han and Devanagari.
const MIXED: &str = "\u{2192}\u{2264} \u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5b57}\u{4e00} \u{915}\u{94d}";

#[test]
fn each_woff2_holds_exactly_its_characters() {
    let fonts = fonts_for(MIXED);
    assert!(fonts.fonts.len() >= 3, "{:?}", summary(&fonts));
    for font in &fonts.fonts {
        assert_eq!(
            mapped(&unwoff2(&font.woff2)),
            font.codepoints,
            "{}",
            font.family
        );
    }
}

#[test]
fn the_fonts_of_a_document_split_its_characters_between_them() {
    // U+0378 is unassigned, so it is in no font; the e-acute is in the base font.
    let text = format!("{MIXED} caf\u{e9} \u{378}");
    let fonts = fonts_for(&text);
    let unusual: BTreeSet<u32> = maker()
        .unusual(text.chars().map(u32::from))
        .into_iter()
        .collect();

    let mut seen = BTreeSet::new();
    for font in &fonts.fonts {
        for &codepoint in &font.codepoints {
            assert!(seen.insert(codepoint), "U+{codepoint:04X} is in two fonts");
        }
        // Sorted and distinct, as the manifest and `unicode-range` rely on.
        assert!(font.codepoints.windows(2).all(|pair| pair[0] < pair[1]));
    }
    // Every unusual character is in exactly one font, or reported as uncovered.
    seen.extend(&fonts.uncovered);
    assert_eq!(seen, unusual);
    assert_eq!(fonts.uncovered, [0x378]);
    assert!(!unusual.contains(&0xE9));
}

#[test]
fn glyphs_are_the_source_fonts_own() {
    // One TrueType-outline family and one CFF-outline family (the CJK fonts).
    let fonts = fonts_for("\u{2192}\u{2500} \u{5b57}\u{4e00}");
    assert_eq!(
        summary(&fonts),
        [
            ("NotoSansCJKsc", "\u{4e00}\u{5b57}".to_string()),
            ("NotoSansMono", "\u{2192}\u{2500}".to_string()),
        ]
    );
    for font in &fonts.fonts {
        let mini = unwoff2(&font.woff2);
        let original = source(&font.family).data();
        for &codepoint in &font.codepoints {
            let cut = glyph(&mini, codepoint);
            assert!(
                cut.path.len() > 2,
                "{} U+{codepoint:04X} has an empty outline",
                font.family
            );
            assert_eq!(
                cut,
                glyph(original, codepoint),
                "{} U+{codepoint:04X}",
                font.family
            );
        }
    }
}

#[test]
fn shaping_rules_survive_for_arabic() {
    // Arabic letters change shape by position; the joined forms are extra glyphs reached
    // through the GSUB table, not through the character map.
    let fonts = fonts_for("\u{633}\u{644}\u{627}\u{645}");
    assert_eq!(
        summary(&fonts),
        [("NotoSansArabic", "\u{627}\u{633}\u{644}\u{645}".to_string())]
    );
    let mini = unwoff2(&fonts.fonts[0].woff2);
    assert!(
        has_table(&mini, b"GSUB"),
        "the Arabic mini font lost its GSUB table"
    );
    let glyphs = glyph_count(&mini);
    // Four letters, plus .notdef, plus their initial/medial/final forms.
    assert!(
        glyphs > 4 + 1,
        "only {glyphs} glyphs: the joined forms are missing"
    );
}

#[test]
fn a_mini_font_has_the_tables_a_browser_requires() {
    let fonts = fonts_for(MIXED);
    for font in &fonts.fonts {
        let mini = unwoff2(&font.woff2);
        for tag in [
            b"cmap", b"head", b"hhea", b"hmtx", b"maxp", b"name", b"OS/2", b"post",
        ] {
            assert!(
                has_table(&mini, tag),
                "{} is missing its {} table",
                font.family,
                String::from_utf8_lossy(tag)
            );
        }
        // Outlines: TrueType (glyf) or CFF, matching the source.
        assert!(
            has_table(&mini, b"glyf") || has_table(&mini, b"CFF "),
            "{}",
            font.family
        );
        // Static: no variation tables.
        assert!(
            parse(&mini).axes().is_empty(),
            "{} is a variable font",
            font.family
        );
    }
}

#[test]
fn a_mini_font_is_far_smaller_than_its_source() {
    // The real CJK face is 16 MB; even the cut-down fixture is several kilobytes.
    let fonts = fonts_for("\u{5b57}");
    let font = &fonts.fonts[0];
    assert_eq!(font.family, "NotoSansCJKsc");
    assert!(
        font.woff2.len() < 2_000,
        "{} bytes for one character",
        font.woff2.len()
    );
    assert!(font.woff2.len() < source(&font.family).data().len());
}

#[test]
fn unicode_range_lists_exactly_the_fonts_characters() {
    let fonts = fonts_for("\u{2500}\u{2501}\u{2502} \u{2514} \u{2192}");
    assert_eq!(summary(&fonts).len(), 1);
    let font = &fonts.fonts[0];
    assert_eq!(font.unicode_range(), "U+2192, U+2500-2502, U+2514");
    assert_eq!(font.codepoints, [0x2192, 0x2500, 0x2501, 0x2502, 0x2514]);
}

#[test]
fn the_same_subset_is_built_once() {
    let first = fonts_for("\u{2203}\u{2200}");
    let second = fonts_for("x \u{2200} y \u{2203} caf\u{e9}");
    assert_eq!(summary(&first), summary(&second));
    assert!(Arc::ptr_eq(&first.fonts[0].woff2, &second.fonts[0].woff2));
}

#[test]
fn building_again_gives_the_same_bytes() {
    // A fresh maker shares no cache with the first, so this builds every font twice.
    let again = match new_maker().fonts_for(MIXED.chars().map(u32::from)) {
        Ok(fonts) => fonts,
        Err(error) => panic!("{error}"),
    };
    let first = fonts_for(MIXED);
    assert_eq!(summary(&first), summary(&again));
    for (a, b) in first.fonts.iter().zip(&again.fonts) {
        assert_eq!(a.woff2, b.woff2, "{} differs between runs", a.family);
    }
}

#[test]
fn a_document_the_base_font_covers_needs_no_fonts() {
    let fonts = fonts_for("plain ASCII, caf\u{e9}, \u{201c}quotes\u{201d}");
    assert!(fonts.fonts.is_empty(), "{:?}", summary(&fonts));
    assert!(fonts.uncovered.is_empty());
}
