//! Cuts the small stand-in fonts the tests run against, from the full download:
//!
//!   make_fixture_fonts <full-fonts-dir> <base-ranges.txt> <fixture-data-dir> <chars-file>
//!
//! Each line of the chars file, and each document under the fixture data directory, is one
//! "document". Every family the full fonts would supply for any of them is written to
//! `<fixture-data-dir>/noto-sans/`, reduced to the characters those documents use. The
//! result picks the same family for those characters as the full download does.
//! Run through `scripts/make-fixtures.sh`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use rfc_noto_core::{CharCounts, Format, Source, count_non_ascii, decode};
use rfc_noto_fonts::{FontMaker, subset_sfnt};

/// Families kept even if no test document draws on them, so the tests can show they are
/// *not* chosen: every CJK region, the emoji font (which also has digits and arrows), and
/// Mongolian (which has the fullwidth comma and sorts before the CJK families). Symbols 2
/// is kept because the shared triangle font is cut from it.
const ALWAYS: [&str; 9] = [
    "NotoSans",
    "NotoSansCJKjp",
    "NotoSansCJKkr",
    "NotoSansCJKsc",
    "NotoSansCJKtc",
    "NotoSansCJKhk",
    "NotoEmoji",
    "NotoSansMongolian",
    "NotoSansSymbols2",
];

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [fonts_dir, base_ranges, fixture_data, chars_file] = args.as_slice() else {
        bail!(
            "usage: make_fixture_fonts <full-fonts-dir> <base-ranges.txt> <fixture-data-dir> <chars-file>"
        );
    };
    let fonts_dir = Path::new(fonts_dir);
    let fixture_data = Path::new(fixture_data);

    let mut documents: Vec<BTreeSet<u32>> = Vec::new();
    let chars =
        std::fs::read_to_string(chars_file).with_context(|| format!("reading {chars_file}"))?;
    for line in chars.lines() {
        documents.push(
            line.chars()
                .map(u32::from)
                .filter(|&cp| cp > 0x7F)
                .collect(),
        );
    }
    for source in [Source::Rfc, Source::Id] {
        let dir = fixture_data.join(source.dir());
        for entry in
            std::fs::read_dir(&dir).with_context(|| format!("listing {}", dir.display()))?
        {
            let path = entry?.path();
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let Some(format) = Format::from_file_name(&name) else {
                continue;
            };
            let bytes =
                std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
            let mut counts = CharCounts::new();
            count_non_ascii(&decode(&bytes).text, format.is_markup(), &mut counts);
            documents.push(counts.into_keys().collect());
        }
    }

    let maker = FontMaker::open(fonts_dir, Path::new(base_ranges))?;
    let mut wanted: BTreeSet<String> = ALWAYS.iter().map(|name| name.to_string()).collect();
    for document in &documents {
        let fonts = maker.fonts_for(document.iter().copied())?;
        wanted.extend(fonts.fonts.into_iter().map(|font| font.family));
    }
    let all: BTreeSet<u32> = documents.iter().flatten().copied().collect();

    let out_dir = fixture_data.join("noto-sans");
    if out_dir.exists() {
        std::fs::remove_dir_all(&out_dir)
            .with_context(|| format!("clearing {}", out_dir.display()))?;
    }
    let mut written: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for family in maker.index().families() {
        if !wanted.remove(&family.name) {
            continue;
        }
        let keep: Vec<u32> = all
            .iter()
            .copied()
            .filter(|&cp| family.covers(cp))
            .collect();
        // Variation axes are kept: the stand-in for Noto Emoji must still be a variable font.
        let sfnt = subset_sfnt(family.data(), &keep, false)
            .map_err(|e| anyhow!("{}: {e}", family.name))?;
        let relative = family
            .path
            .strip_prefix(fonts_dir)
            .with_context(|| format!("{} is outside the fonts directory", family.path.display()))?;
        let out = out_dir.join(relative);
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
        std::fs::write(&out, &sfnt).with_context(|| format!("writing {}", out.display()))?;
        written.insert(family.name.clone(), (keep.len(), sfnt.len()));
    }
    if !wanted.is_empty() {
        bail!("families not found in {}: {wanted:?}", fonts_dir.display());
    }
    let total: usize = written.values().map(|&(_, bytes)| bytes).sum();
    for (name, (characters, bytes)) in &written {
        println!("{name:<24} {characters:>4} characters {bytes:>7} bytes");
    }
    println!(
        "{} fonts, {total} bytes, in {}",
        written.len(),
        out_dir.display()
    );
    Ok(())
}
