//! The Noto Sans families on disk: which characters each covers, and which family a
//! character should come from.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use rayon::prelude::*;
use skrifa::{FontRef, MetadataProvider};
use unicode_script::{Script, UnicodeScript};

use crate::Error;

/// One family's Regular face.
pub struct Family {
    /// The face's name: the family directory (`NotoSansHebrew`), or for CJK the directory
    /// plus region (`NotoSansCJKsc`).
    pub name: String,
    /// The font file the face was read from.
    pub path: PathBuf,
    pub(crate) data: Vec<u8>,
    /// Sorted codepoints the face has a glyph for.
    codepoints: Vec<u32>,
}

impl Family {
    /// The font file's bytes.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// Sorted codepoints the face has a glyph for.
    pub fn codepoints(&self) -> &[u32] {
        &self.codepoints
    }

    /// Whether the face has a glyph for `codepoint`.
    pub fn covers(&self, codepoint: u32) -> bool {
        self.codepoints.binary_search(&codepoint).is_ok()
    }
}

/// The CJK faces, which share one directory and differ by region.
const CJK_DIR: &str = "NotoSansCJK";
const CJK_REGIONS: [&str; 5] = ["jp", "kr", "sc", "tc", "hk"];
/// Region used for Han with nothing else to go by.
const DEFAULT_CJK_REGION: &str = "sc";

/// Whose Han characters a document's are, when something other than its characters says
/// so (see [`crate::names`]). Han is drawn differently for each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum HanRegion {
    Japanese,
    Korean,
    Chinese,
}

impl HanRegion {
    /// The suffix of the Noto Sans CJK face. Chinese is Simplified: nothing here tells the
    /// Chinese-speaking regions apart.
    fn face(self) -> &'static str {
        match self {
            HanRegion::Japanese => "jp",
            HanRegion::Korean => "kr",
            HanRegion::Chinese => DEFAULT_CJK_REGION,
        }
    }
}
/// The monospaced CJK variant is never chosen.
const SKIPPED_DIRS: [&str; 1] = ["NotoSansMonoCJK"];
/// Emoji also contain digits and arrows other families cover properly, so the emoji font
/// is only used for characters nothing else has.
const EMOJI_FAMILY: &str = "NotoEmoji";
/// The base family: what the hosted base font is cut from.
pub(crate) const BASE_FAMILY: &str = "NotoSans";

/// Symbol families tried, in order, for characters that belong to no single script.
/// Mono is first because arrows and operators mostly appear in fixed-width diagrams, where
/// a proportional glyph would break the alignment.
const SYMBOL_FAMILIES: [&str; 4] = [
    "NotoSansMono",
    "NotoSansMath",
    "NotoSansSymbols",
    "NotoSansSymbols2",
];

/// Every family's Regular face, loaded.
pub struct FontIndex {
    families: Vec<Family>,
    by_name: HashMap<String, usize>,
}

impl FontIndex {
    /// Read the Regular face of every family directory under `dir` (the layout
    /// `scripts/fetch-noto-sans.sh` produces).
    pub fn load(dir: &Path) -> Result<FontIndex, Error> {
        let io = |source| Error::Io {
            path: dir.to_path_buf(),
            source,
        };
        let mut faces: Vec<(String, PathBuf)> = Vec::new();
        for entry in std::fs::read_dir(dir).map_err(io)? {
            let entry = entry.map_err(io)?;
            if !entry.path().is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if SKIPPED_DIRS.contains(&name.as_str()) {
                continue;
            }
            if name == CJK_DIR {
                for region in CJK_REGIONS {
                    let face = format!("{CJK_DIR}{region}");
                    let path = entry.path().join(format!("{face}-Regular.otf"));
                    faces.push((face, path));
                }
            } else {
                // A family is its static Regular face, or failing that its variable font
                // (Noto Emoji ships only as `NotoEmoji[wght].ttf`), cut at the default weight.
                let regular = entry.path().join(format!("{name}-Regular.ttf"));
                let variable = entry.path().join(format!("{name}[wght].ttf"));
                let path = if !regular.exists() && variable.exists() {
                    variable
                } else {
                    regular
                };
                faces.push((name, path));
            }
        }
        if faces.is_empty() {
            return Err(Error::NoFonts(dir.to_path_buf()));
        }

        let mut families = faces
            .into_par_iter()
            .map(|(name, path)| {
                let data = std::fs::read(&path).map_err(|source| Error::Io {
                    path: path.clone(),
                    source,
                })?;
                let mut codepoints = cmap_codepoints(&data).map_err(|message| Error::Font {
                    family: name.clone(),
                    message,
                })?;
                codepoints.sort_unstable();
                codepoints.dedup();
                Ok(Family {
                    name,
                    path,
                    data,
                    codepoints,
                })
            })
            .collect::<Result<Vec<Family>, Error>>()?;
        families.sort_by(|a, b| a.name.cmp(&b.name));
        let by_name = families
            .iter()
            .enumerate()
            .map(|(index, family)| (family.name.clone(), index))
            .collect();
        Ok(FontIndex { families, by_name })
    }

    /// The loaded families, in name order.
    pub fn families(&self) -> &[Family] {
        &self.families
    }

    pub(crate) fn family(&self, index: usize) -> &Family {
        &self.families[index]
    }

    pub(crate) fn family_index(&self, name: &str) -> Option<usize> {
        self.by_name.get(name).copied()
    }

    /// Assign each character to the family that should supply it. Returns the characters
    /// grouped by family index (each list sorted and distinct), and the sorted characters
    /// no family covers.
    pub(crate) fn assign(
        &self,
        codepoints: &[u32],
        han: Option<HanRegion>,
    ) -> (BTreeMap<usize, Vec<u32>>, Vec<u32>) {
        let cjk = self.cjk_family(codepoints, han);
        let mut assigned: BTreeMap<usize, Vec<u32>> = BTreeMap::new();
        let mut uncovered = Vec::new();
        let mut shared = Vec::new();

        // Characters that belong to a script go first: they decide which families the
        // document uses, and shared punctuation then prefers those families.
        for &codepoint in codepoints {
            let Some(c) = char::from_u32(codepoint) else {
                uncovered.push(codepoint);
                continue;
            };
            let script = c.script();
            if matches!(script, Script::Common | Script::Inherited | Script::Unknown) {
                shared.push(codepoint);
                continue;
            }
            let family = self
                .script_family(codepoint, script, cjk)
                .or_else(|| self.any_covering(codepoint, cjk));
            match family {
                Some(index) => assigned.entry(index).or_default().push(codepoint),
                None => uncovered.push(codepoint),
            }
        }

        let document_families: Vec<usize> = assigned.keys().copied().collect();
        for codepoint in shared {
            let family = self
                .first_covering(codepoint, &SYMBOL_FAMILIES)
                .or_else(|| {
                    cjk.into_iter()
                        .chain(document_families.iter().copied())
                        .find(|&index| self.families[index].covers(codepoint))
                })
                .or_else(|| self.any_covering(codepoint, cjk));
            match family {
                Some(index) => assigned.entry(index).or_default().push(codepoint),
                None => uncovered.push(codepoint),
            }
        }
        for list in assigned.values_mut() {
            list.sort_unstable();
            list.dedup();
        }
        uncovered.sort_unstable();
        uncovered.dedup();
        (assigned, uncovered)
    }

    /// The CJK face for a document: Kana means Japanese, Hangul Korean, Bopomofo
    /// Traditional Chinese. Han alone is `han`'s region if one is given, and Simplified
    /// Chinese otherwise. `None` when the document has no CJK script at all.
    fn cjk_family(&self, codepoints: &[u32], han: Option<HanRegion>) -> Option<usize> {
        let mut best: Option<(&str, u8)> = None;
        for script in codepoints
            .iter()
            .filter_map(|&codepoint| char::from_u32(codepoint))
            .map(|c| c.script())
        {
            let candidate = match script {
                Script::Hiragana | Script::Katakana => ("jp", 3),
                Script::Hangul => ("kr", 2),
                Script::Bopomofo => ("tc", 1),
                Script::Han => (han.map_or(DEFAULT_CJK_REGION, HanRegion::face), 0),
                _ => continue,
            };
            if best.is_none_or(|(_, rank)| candidate.1 > rank) {
                best = Some(candidate);
            }
        }
        best.and_then(|(region, _)| self.family_index(&format!("{CJK_DIR}{region}")))
    }

    /// The family for the character's script, if it exists and has the glyph.
    fn script_family(&self, codepoint: u32, script: Script, cjk: Option<usize>) -> Option<usize> {
        match script {
            Script::Han
            | Script::Hiragana
            | Script::Katakana
            | Script::Hangul
            | Script::Bopomofo => cjk.filter(|&index| self.families[index].covers(codepoint)),
            // Noto Sans itself covers more Latin, Greek and Cyrillic than the ranges the
            // hosted base font serves.
            Script::Latin | Script::Greek | Script::Cyrillic => {
                self.first_covering(codepoint, &[BASE_FAMILY, "NotoSansMono"])
            }
            _ => {
                // `Old_Italic` -> `NotoSansOldItalic`.
                let name: String = script
                    .full_name()
                    .chars()
                    .filter(char::is_ascii_alphanumeric)
                    .collect();
                // A few scripts (Tangut) exist only as a Serif family.
                self.first_covering(
                    codepoint,
                    &[&format!("NotoSans{name}"), &format!("NotoSerif{name}")],
                )
            }
        }
    }

    fn first_covering(&self, codepoint: u32, names: &[&str]) -> Option<usize> {
        names
            .iter()
            .filter_map(|name| self.family_index(name))
            .find(|&index| self.families[index].covers(codepoint))
    }

    /// Any family with the glyph, in name order, with the emoji font last. Of the CJK faces only one is considered:
    /// the document's own, or the default region when the document has no CJK script but
    /// still uses a character only those faces have (a fullwidth digit, for example).
    fn any_covering(&self, codepoint: u32, cjk: Option<usize>) -> Option<usize> {
        let cjk = cjk.or_else(|| self.family_index(&format!("{CJK_DIR}{DEFAULT_CJK_REGION}")));
        self.families
            .iter()
            .enumerate()
            .position(|(index, family)| {
                (Some(index) == cjk || !family.name.starts_with(CJK_DIR))
                    && family.name != EMOJI_FAMILY
                    && family.covers(codepoint)
            })
            .or_else(|| self.first_covering(codepoint, &[EMOJI_FAMILY]))
    }
}

/// The codepoints a font's character map covers.
pub(crate) fn cmap_codepoints(data: &[u8]) -> Result<Vec<u32>, String> {
    let font = FontRef::new(data).map_err(|error| error.to_string())?;
    Ok(font
        .charmap()
        .mappings()
        .map(|(codepoint, _)| codepoint)
        .collect())
}

/// The tags of a font's variation axes, as HarfBuzz tags; empty for a static font.
pub(crate) fn variation_axes(data: &[u8]) -> Result<Vec<u32>, String> {
    let font = FontRef::new(data).map_err(|error| error.to_string())?;
    Ok(font
        .axes()
        .iter()
        .map(|axis| u32::from_be_bytes(axis.tag().to_be_bytes()))
        .collect())
}
