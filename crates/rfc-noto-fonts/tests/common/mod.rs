//! Helpers shared by the font tests. They run against the stand-in fonts in `fixtures/`
//! (the real Noto fonts cut down to the characters the tests use; see
//! `scripts/make-fixtures.sh`), so nothing is downloaded. Set `RFC_NOTO_FONTS` to a fonts
//! directory, e.g. `data/noto-sans`, to run them against the full download instead.

// Each test file compiles this module separately and uses a different part of it.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use rfc_noto_fonts::{DocFonts, Family, FontMaker};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, MetadataProvider};

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn fonts_dir() -> PathBuf {
    match std::env::var_os("RFC_NOTO_FONTS") {
        Some(dir) => root().join(PathBuf::from(dir)),
        None => root().join("fixtures/data/noto-sans"),
    }
}

pub fn new_maker() -> FontMaker {
    let fonts = fonts_dir();
    match FontMaker::open(&fonts, &root().join("base-ranges.txt")) {
        Ok(maker) => maker,
        Err(error) => panic!("loading the fonts from {}: {error}", fonts.display()),
    }
}

/// One maker shared by the tests of a file.
pub fn maker() -> &'static FontMaker {
    static MAKER: OnceLock<FontMaker> = OnceLock::new();
    MAKER.get_or_init(new_maker)
}

pub fn fonts_for(text: &str) -> DocFonts {
    match maker().fonts_for(text.chars().map(u32::from)) {
        Ok(fonts) => fonts,
        Err(error) => panic!("{text:?}: {error}"),
    }
}

/// `(family, characters)` of each font, for comparing against expectations.
pub fn summary(fonts: &DocFonts) -> Vec<(&str, String)> {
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

/// The source face a mini font was cut from.
pub fn source(family: &str) -> &'static Family {
    match maker()
        .index()
        .families()
        .iter()
        .find(|candidate| candidate.name == family)
    {
        Some(family) => family,
        None => panic!("{family} is not among the loaded fonts"),
    }
}

/// A WOFF2 file decoded back to a TTF/OTF.
pub fn unwoff2(woff2: &[u8]) -> Vec<u8> {
    assert_eq!(&woff2[..4], b"wOF2", "not a WOFF2 file");
    match woofwoof::decompress(woff2) {
        Some(sfnt) => sfnt,
        None => panic!("the WOFF2 file could not be decoded"),
    }
}

pub fn parse(sfnt: &[u8]) -> FontRef<'_> {
    match FontRef::new(sfnt) {
        Ok(font) => font,
        Err(error) => panic!("not a font: {error}"),
    }
}

/// The sorted, distinct codepoints a font's character map covers.
pub fn mapped(sfnt: &[u8]) -> Vec<u32> {
    let mut codepoints: Vec<u32> = parse(sfnt).charmap().mappings().map(|(cp, _)| cp).collect();
    codepoints.sort_unstable();
    codepoints.dedup();
    codepoints
}

/// Number of glyphs in the font, counting `.notdef`.
pub fn glyph_count(sfnt: &[u8]) -> usize {
    use skrifa::raw::TableProvider;
    match parse(sfnt).maxp() {
        Ok(maxp) => usize::from(maxp.num_glyphs()),
        Err(error) => panic!("no maxp table: {error}"),
    }
}

/// Whether the font has a table with this tag.
pub fn has_table(sfnt: &[u8], tag: &[u8; 4]) -> bool {
    parse(sfnt).table_data(skrifa::Tag::new(tag)).is_some()
}

/// A character's glyph as drawn: advance width and outline, in font units.
#[derive(Debug, PartialEq)]
pub struct Glyph {
    pub advance: f32,
    /// Path commands, e.g. `M 100 0`, `L 500 700`, `Z`.
    pub path: Vec<String>,
}

struct Recorder(Vec<String>);

impl OutlinePen for Recorder {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.push(format!("M {x} {y}"));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.push(format!("L {x} {y}"));
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.0.push(format!("Q {cx} {cy} {x} {y}"));
    }
    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.0.push(format!("C {cx0} {cy0} {cx1} {cy1} {x} {y}"));
    }
    fn close(&mut self) {
        self.0.push("Z".to_string());
    }
}

/// The glyph a font draws for a character. Panics if the font does not map it.
pub fn glyph(sfnt: &[u8], codepoint: u32) -> Glyph {
    let font = parse(sfnt);
    let Some(id) = font.charmap().map(codepoint) else {
        panic!("the font does not map U+{codepoint:04X}");
    };
    let Some(outline) = font.outline_glyphs().get(id) else {
        panic!("U+{codepoint:04X} has no outline");
    };
    let mut recorder = Recorder(Vec::new());
    let settings = DrawSettings::unhinted(Size::unscaled(), LocationRef::default());
    if let Err(error) = outline.draw(settings, &mut recorder) {
        panic!("drawing U+{codepoint:04X}: {error}");
    }
    let advance = font
        .glyph_metrics(Size::unscaled(), LocationRef::default())
        .advance_width(id)
        .unwrap_or(0.0);
    Glyph {
        advance,
        path: recorder.0,
    }
}
