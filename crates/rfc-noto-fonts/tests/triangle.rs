//! The up-pointing triangle U+25B2, the page template's "back to top" link: one shared
//! font holds it (`fonts/noto-sans-triangle.woff2`), and it never goes into a mini font.
//! Runs against the stand-in fonts in `fixtures/`; see `common/mod.rs`.

mod common;

use common::{
    fonts_for, glyph, glyph_count, has_table, maker, mapped, parse, root, source, summary, unwoff2,
};
use rfc_noto_fonts::{TRIANGLE, subset_to_woff2};
use skrifa::MetadataProvider;

/// The family the shared font was cut from.
const TRIANGLE_SOURCE: &str = "NotoSansSymbols2";

fn shared_font() -> Vec<u8> {
    let path = root().join("fonts/noto-sans-triangle.woff2");
    match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) => panic!("reading {}: {error}", path.display()),
    }
}

#[test]
fn the_shared_font_holds_only_the_triangle() {
    let sfnt = unwoff2(&shared_font());
    assert_eq!(TRIANGLE, 0x25B2);
    assert_eq!(mapped(&sfnt), [TRIANGLE]);
    // The triangle and .notdef, nothing else.
    assert_eq!(glyph_count(&sfnt), 2);
}

#[test]
fn the_shared_font_draws_a_triangle() {
    let drawn = glyph(&unwoff2(&shared_font()), TRIANGLE);
    assert!(drawn.advance > 0.0);
    // One closed contour of three straight sides.
    let commands: String = drawn
        .path
        .iter()
        .filter_map(|command| command.chars().next())
        .collect();
    assert_eq!(commands, "MLLZ", "{:?}", drawn.path);
}

#[test]
fn the_shared_font_is_the_symbols_2_triangle() {
    let shared = glyph(&unwoff2(&shared_font()), TRIANGLE);
    let original = glyph(source(TRIANGLE_SOURCE).data(), TRIANGLE);
    assert_eq!(shared, original);
}

#[test]
fn the_shared_font_is_a_small_static_woff2() {
    let woff2 = shared_font();
    assert!(woff2.len() < 4_000, "{} bytes", woff2.len());
    let sfnt = unwoff2(&woff2);
    assert!(parse(&sfnt).axes().is_empty());
    for tag in [
        b"cmap", b"glyf", b"head", b"hhea", b"hmtx", b"maxp", b"name", b"OS/2", b"post",
    ] {
        assert!(
            has_table(&sfnt, tag),
            "missing {}",
            String::from_utf8_lossy(tag)
        );
    }
}

#[test]
fn cutting_the_triangle_again_gives_the_same_glyph() {
    // What `one_off subset` does: the library's subsetter on the source family.
    let woff2 = match subset_to_woff2(source(TRIANGLE_SOURCE).data(), &[TRIANGLE]) {
        Ok(woff2) => woff2,
        Err(error) => panic!("{error}"),
    };
    let sfnt = unwoff2(&woff2);
    assert_eq!(mapped(&sfnt), [TRIANGLE]);
    assert_eq!(
        glyph(&sfnt, TRIANGLE),
        glyph(&unwoff2(&shared_font()), TRIANGLE)
    );
}

#[test]
fn the_base_font_does_not_serve_the_triangle() {
    // Which is why it needs a font at all.
    assert!(!maker().in_base(TRIANGLE));
}

#[test]
fn the_triangle_never_goes_into_a_mini_font() {
    // Families that would otherwise supply it are loaded and do have the glyph.
    assert!(source("NotoSansMono").covers(TRIANGLE));
    assert!(source(TRIANGLE_SOURCE).covers(TRIANGLE));

    assert!(maker().unusual([TRIANGLE]).is_empty());
    let alone = fonts_for("\u{25b2}");
    assert!(alone.fonts.is_empty(), "{:?}", summary(&alone));
    assert!(alone.uncovered.is_empty());

    // Beside other unusual characters, including its neighbours in the same block, the
    // fonts are built without it.
    let fonts = fonts_for("\u{25b2} \u{2192} \u{2500} \u{5b57}");
    assert_eq!(
        summary(&fonts),
        [
            ("NotoSansCJKsc", "\u{5b57}".to_string()),
            ("NotoSansMono", "\u{2192}\u{2500}".to_string()),
        ]
    );
    for font in &fonts.fonts {
        assert!(!font.codepoints.contains(&TRIANGLE));
        assert!(!mapped(&unwoff2(&font.woff2)).contains(&TRIANGLE));
        assert!(!font.unicode_range().contains("25B2"));
    }
}
