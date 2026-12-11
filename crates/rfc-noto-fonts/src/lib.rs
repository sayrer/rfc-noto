//! Mini web fonts for RFCs and Internet-Drafts.
//!
//! RFC HTML renders its text in the IETF-hosted Noto Sans, which serves only a fixed set of
//! Unicode ranges (Latin, Greek, Cyrillic, Vietnamese, Devanagari). Given the characters a
//! document contains, [`FontMaker`] returns small WOFF2 fonts, cut from the Regular faces
//! of the Noto Sans families, that hold exactly the characters the base font lacks.
//!
//! ```no_run
//! use std::path::Path;
//! use rfc_noto_fonts::FontMaker;
//!
//! # fn main() -> Result<(), rfc_noto_fonts::Error> {
//! let maker = FontMaker::open(Path::new("data/noto-sans"), Path::new("base-ranges.txt"))?;
//! let fonts = maker.fonts_for("caf\u{e9} \u{2192} \u{5B57}".chars().map(u32::from))?;
//! for font in &fonts.fonts {
//!     // e.g. NotoSansMono U+2192, then NotoSansCJKsc U+5B57; the e-acute is in the base font.
//!     println!("{} {} ({} bytes)", font.family, font.unicode_range(), font.woff2.len());
//! }
//! # Ok(())
//! # }
//! ```
//!
//! The up-pointing triangle U+25B2 is deliberately left out: it is the "back to top" link
//! of the page template, present in nearly every document, and is served by one shared
//! font (`fonts/noto-sans-triangle.woff2`) instead.

pub mod cjk;
mod hanset;
mod index;
pub mod names;
pub mod ranges;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use cjk::CjkFaces;
pub use cjk::CjkText;
pub use index::{Family, FontIndex, HanRegion};
pub use ranges::unicode_range;

/// U+25B2 BLACK UP-POINTING TRIANGLE: the page template's "back to top" link, served by a
/// shared font and never put in a mini font.
pub const TRIANGLE: u32 = 0x25B2;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{}: {source}", path.display())]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("no font families under {}", .0.display())]
    NoFonts(PathBuf),
    #[error("the fonts directory has no {0} family")]
    NoBaseFamily(&'static str),
    #[error("bad unicode range {0:?}")]
    BadRange(String),
    #[error("{family}: {message}")]
    Font { family: String, message: String },
}

/// One mini font: a subset of one family's Regular face.
#[derive(Debug, Clone)]
pub struct MiniFont {
    /// The face it was cut from, e.g. `NotoSansHebrew` or `NotoSansCJKsc`.
    pub family: String,
    /// The characters it holds: sorted, distinct, and exactly what its character map has.
    pub codepoints: Vec<u32>,
    /// The font as a WOFF2 file. Shared between documents that need the same subset.
    pub woff2: Arc<[u8]>,
}

impl MiniFont {
    /// The CSS `unicode-range` value for this font, e.g. `U+2500-2502, U+2514`.
    pub fn unicode_range(&self) -> String {
        unicode_range(&self.codepoints)
    }
}

/// The mini fonts one document needs.
#[derive(Debug, Clone, Default)]
pub struct DocFonts {
    /// One font per source family, in family-name order. Their character sets are disjoint.
    pub fonts: Vec<MiniFont>,
    /// Sorted characters that no loaded family has a glyph for (unassigned code points, for example).
    pub uncovered: Vec<u32>,
}

type SubsetKey = (usize, Vec<u32>);
type SubsetResult = Result<Arc<[u8]>, String>;

/// Builds mini fonts. Loading reads every family's Regular face once; after that the
/// maker can be shared between threads, and each distinct subset is built only once.
pub struct FontMaker {
    index: FontIndex,
    base_ranges: Vec<(u32, u32)>,
    base_family: usize,
    cache: Mutex<HashMap<SubsetKey, Arc<OnceLock<SubsetResult>>>>,
}

impl FontMaker {
    /// Load the families under `fonts_dir` and the base font's ranges from the file at
    /// `base_ranges` (see `scripts/fetch-base-ranges.sh`).
    pub fn open(fonts_dir: &Path, base_ranges: &Path) -> Result<FontMaker, Error> {
        let text = std::fs::read_to_string(base_ranges).map_err(|source| Error::Io {
            path: base_ranges.to_path_buf(),
            source,
        })?;
        FontMaker::new(FontIndex::load(fonts_dir)?, &text)
    }

    /// As [`FontMaker::open`], with the families already loaded and the ranges as text.
    pub fn new(index: FontIndex, base_ranges: &str) -> Result<FontMaker, Error> {
        let base_family = index
            .family_index(index::BASE_FAMILY)
            .ok_or(Error::NoBaseFamily(index::BASE_FAMILY))?;
        Ok(FontMaker {
            base_ranges: ranges::parse_ranges(base_ranges)?,
            base_family,
            index,
            cache: Mutex::new(HashMap::new()),
        })
    }

    /// The loaded families.
    pub fn index(&self) -> &FontIndex {
        &self.index
    }

    /// Whether the hosted base font renders `codepoint`: it is inside the ranges that font
    /// serves, and Noto Sans has a glyph for it.
    pub fn in_base(&self, codepoint: u32) -> bool {
        self.base_ranges
            .iter()
            .any(|&(start, end)| (start..=end).contains(&codepoint))
            && self.index.family(self.base_family).covers(codepoint)
    }

    /// The characters of a document that need a mini font: sorted, distinct, not ASCII,
    /// not in the base font, not [`TRIANGLE`], and not control characters (the C1
    /// controls U+0080-009F turn up in mis-encoded documents and have no glyph).
    pub fn unusual(&self, codepoints: impl IntoIterator<Item = u32>) -> Vec<u32> {
        let mut unusual: Vec<u32> = codepoints
            .into_iter()
            .filter(|&codepoint| {
                codepoint > 0x7F
                    && codepoint != TRIANGLE
                    && !char::from_u32(codepoint).is_some_and(char::is_control)
                    && !self.in_base(codepoint)
            })
            .collect();
        unusual.sort_unstable();
        unusual.dedup();
        unusual
    }

    /// The mini fonts for a document with these characters. Characters the base font
    /// covers are ignored, so the document's whole character set can be passed in.
    pub fn fonts_for(&self, codepoints: impl IntoIterator<Item = u32>) -> Result<DocFonts, Error> {
        self.fonts_for_region(codepoints, None)
    }

    /// As [`FontMaker::fonts_for`], for a document whose Han characters are known to be
    /// `han`'s (see [`names::han_region`]). That decides the face they are cut from when
    /// the characters do not: Kana still means Japanese.
    pub fn fonts_for_region(
        &self,
        codepoints: impl IntoIterator<Item = u32>,
        han: Option<HanRegion>,
    ) -> Result<DocFonts, Error> {
        let unusual = self.unusual(codepoints);
        let faces = CjkFaces::of_document(&unusual, han);
        self.fonts(&unusual, &faces)
    }

    /// As [`FontMaker::fonts_for`], for a document whose CJK text is known, not just its
    /// characters: the face is chosen for each run of text, so a document can draw a
    /// Japanese name and a Chinese one each in its own face. See [`cjk`].
    pub fn fonts_for_text(
        &self,
        codepoints: impl IntoIterator<Item = u32>,
        text: &CjkText,
    ) -> Result<DocFonts, Error> {
        let unusual = self.unusual(codepoints);
        let faces = CjkFaces::of_text(&unusual, text);
        self.fonts(&unusual, &faces)
    }

    fn fonts(&self, unusual: &[u32], faces: &CjkFaces) -> Result<DocFonts, Error> {
        let (assigned, uncovered) = self.index.assign(unusual, faces);
        let mut fonts = Vec::with_capacity(assigned.len());
        for (family, codepoints) in assigned {
            let woff2 = self.subset(family, &codepoints)?;
            fonts.push(MiniFont {
                family: self.index.family(family).name.clone(),
                codepoints,
                woff2,
            });
        }
        fonts.sort_by(|a, b| a.family.cmp(&b.family));
        Ok(DocFonts { fonts, uncovered })
    }

    /// Number of distinct subsets built so far.
    pub fn subsets_built(&self) -> usize {
        self.cache.lock().map_or(0, |cache| cache.len())
    }

    fn subset(&self, family: usize, codepoints: &[u32]) -> Result<Arc<[u8]>, Error> {
        let name = &self.index.family(family).name;
        let font_error = |message: String| Error::Font {
            family: name.clone(),
            message,
        };
        let cell = {
            let mut cache = self
                .cache
                .lock()
                .map_err(|_| font_error("subset cache poisoned by an earlier panic".to_string()))?;
            Arc::clone(cache.entry((family, codepoints.to_vec())).or_default())
        };
        // The lock is released before the (slow) subsetting; a second thread wanting the
        // same subset waits on the cell instead of building it again.
        cell.get_or_init(|| build_subset(self.index.family(family), codepoints))
            .clone()
            .map_err(font_error)
    }
}

fn build_subset(family: &Family, codepoints: &[u32]) -> SubsetResult {
    subset_to_woff2(&family.data, codepoints).map(Arc::from)
}

/// Cut a font (TTF or OTF bytes) down to `codepoints` (sorted, distinct) and encode the
/// result as WOFF2. Fails with a description if the font cannot be subset, or if the
/// subset does not map exactly the characters asked for.
///
/// Subsetting is HarfBuzz's, which also reduces the CFF outlines of the CJK fonts and
/// keeps the layout rules (GSUB/GPOS) the kept characters need for shaping.
pub fn subset_to_woff2(font: &[u8], codepoints: &[u32]) -> Result<Vec<u8>, String> {
    let sfnt = subset_sfnt(font, codepoints, true)?;
    // No metadata, maximum Brotli quality, glyf/loca transforms on.
    woofwoof::compress(&sfnt, "", 11, true).ok_or_else(|| "WOFF2 encoding failed".to_string())
}

/// Cut a font down to `codepoints` (sorted, distinct), returning an uncompressed TTF/OTF.
///
/// With `instance` set, a variable font is cut at its default instance and comes out
/// static; without it the variation axes are kept, which is what a stand-in for the
/// original font needs (see `scripts/make-fixtures.sh`).
pub fn subset_sfnt(font: &[u8], codepoints: &[u32], instance: bool) -> Result<Vec<u8>, String> {
    let blob = hb_subset::Blob::from_bytes(font).map_err(|error| error.to_string())?;
    let face = hb_subset::FontFace::new(blob).map_err(|error| error.to_string())?;
    let mut input = hb_subset::SubsetInput::new().map_err(|error| error.to_string())?;
    {
        let mut wanted = input.unicode_set();
        for &codepoint in codepoints {
            let c = char::from_u32(codepoint)
                .ok_or_else(|| format!("U+{codepoint:04X} is not a character"))?;
            wanted.insert(c);
        }
    }
    // A variable font (Noto Emoji's weight axis) is cut at its default instance, so the
    // result is a plain static font without the variation tables.
    let axes = if instance {
        index::variation_axes(font)?
    } else {
        Vec::new()
    };
    for tag in axes {
        // SAFETY: `input` and `face` are live HarfBuzz objects owned by the wrappers above,
        // which outlive this call; the function only reads the face and updates the input.
        let pinned = unsafe {
            hb_subset::sys::hb_subset_input_pin_axis_to_default(input.as_raw(), face.as_raw(), tag)
        };
        if pinned == 0 {
            return Err("a variation axis could not be pinned to its default".to_string());
        }
    }
    let subset = input
        .subset_font(&face)
        .map_err(|error| format!("subsetting failed: {error}"))?;
    let sfnt = subset.underlying_blob();

    // The subset must map exactly the characters asked for: a missing one would silently
    // fall back to a system font.
    let mut got = index::cmap_codepoints(&sfnt)
        .map_err(|error| format!("the subset could not be read back: {error}"))?;
    got.sort_unstable();
    got.dedup();
    if got != codepoints {
        return Err(format!(
            "the subset maps {} characters, wanted {}",
            got.len(),
            codepoints.len()
        ));
    }
    Ok(sfnt.to_vec())
}
