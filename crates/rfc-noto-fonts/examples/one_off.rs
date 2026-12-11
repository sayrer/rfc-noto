//! One-off font subsetting:
//!   one_off covers <fonts-dir> <U+XXXX>...          list families whose Regular face has all of them
//!   one_off subset <font> <out.woff2> <U+XXXX>...   write a WOFF2 holding only those characters
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use rfc_noto_core::parse_codepoint;
use skrifa::{FontRef, MetadataProvider};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("covers") if args.len() >= 3 => covers(Path::new(&args[1]), &codepoints(&args[2..])?),
        Some("subset") if args.len() >= 4 => subset(
            Path::new(&args[1]),
            Path::new(&args[2]),
            &codepoints(&args[3..])?,
        ),
        _ => bail!(
            "usage: one_off covers <fonts-dir> <U+XXXX>... | one_off subset <font> <out.woff2> <U+XXXX>..."
        ),
    }
}

fn codepoints(args: &[String]) -> Result<Vec<u32>> {
    args.iter()
        .map(|arg| parse_codepoint(arg).ok_or_else(|| anyhow!("bad codepoint {arg:?}")))
        .collect()
}

fn covers(dir: &Path, wanted: &[u32]) -> Result<()> {
    let mut families: Vec<_> = std::fs::read_dir(dir)
        .with_context(|| format!("listing {}", dir.display()))?
        .collect::<std::io::Result<_>>()?;
    families.sort_by_key(|entry| entry.file_name());
    for family in families {
        let name = family.file_name().to_string_lossy().into_owned();
        let path = family.path().join(format!("{name}-Regular.ttf"));
        let Ok(data) = std::fs::read(&path) else {
            continue;
        };
        let font = FontRef::new(&data).map_err(|e| anyhow!("{}: {e}", path.display()))?;
        let charmap = font.charmap();
        if wanted.iter().all(|&cp| charmap.map(cp).is_some()) {
            println!("{name}");
        }
    }
    Ok(())
}

fn subset(font_path: &Path, out: &Path, wanted: &[u32]) -> Result<()> {
    let data =
        std::fs::read(font_path).with_context(|| format!("reading {}", font_path.display()))?;
    let mut want = wanted.to_vec();
    want.sort_unstable();
    want.dedup();
    let woff2 = rfc_noto_fonts::subset_to_woff2(&data, &want)
        .map_err(|e| anyhow!("{}: {e}", font_path.display()))?;
    std::fs::write(out, &woff2).with_context(|| format!("writing {}", out.display()))?;

    println!(
        "{}: {} bytes WOFF2, characters {want:X?}",
        out.display(),
        woff2.len()
    );
    Ok(())
}
