//! Builds the mini web fonts for every RFC and Internet-Draft revision that needs them.
//!
//! Reads the scanner's `files.jsonl`, merges each document revision's XML and HTML
//! characters, and writes under `--out` (default `data/mini-fonts`):
//! - `woff2/<Family>/<hash>.woff2`: each distinct font once, named by its character set
//! - `manifest.jsonl`: one line per document revision, listing its fonts
//! - `uncovered.tsv`: characters none of the downloaded families has
//! - `uncovered-docs.tsv`: the same characters, listed per document revision
//! - `summary.txt`

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use clap::Parser;
use rayon::prelude::*;
use rfc_noto_core::{FileRecord, Format, Source, format_codepoint};
use rfc_noto_fonts::{CjkText, DocFonts, FontMaker};
use serde::Serialize;
use unicode_script::UnicodeScript;

#[derive(Parser)]
#[command(about = "Build mini web fonts for the RFCs and Internet-Drafts that need them")]
struct Args {
    /// Directory holding `noto-sans/` and `chars/`.
    #[arg(long, default_value = "data")]
    data: PathBuf,
    /// The scanner's per-file records. Defaults to `<data>/chars/files.jsonl`.
    #[arg(long)]
    chars: Option<PathBuf>,
    /// Noto Sans families. Defaults to `<data>/noto-sans`.
    #[arg(long)]
    fonts: Option<PathBuf>,
    /// Unicode ranges the hosted base font serves.
    #[arg(long, default_value = "base-ranges.txt")]
    base_ranges: PathBuf,
    /// Where to write the fonts and manifest. Defaults to `<data>/mini-fonts`.
    #[arg(long)]
    out: Option<PathBuf>,
}

/// One document revision: `(source, doc, rev)`.
type DocKey = (Source, String, Option<String>);

/// A manifest line.
#[derive(Serialize)]
struct ManifestEntry<'a> {
    doc: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    rev: Option<&'a str>,
    source: Source,
    fonts: Vec<ManifestFont>,
    /// Characters of this document that none of the downloaded families has, as `U+XXXX`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    uncovered: Vec<String>,
}

#[derive(Serialize)]
struct ManifestFont {
    family: String,
    /// CSS `unicode-range` value: exactly the characters the font holds.
    unicode_range: String,
    characters: usize,
    /// Path of the WOFF2 file, relative to the manifest.
    woff2: String,
    bytes: usize,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let chars = args
        .chars
        .clone()
        .unwrap_or_else(|| args.data.join("chars/files.jsonl"));
    let fonts_dir = args
        .fonts
        .clone()
        .unwrap_or_else(|| args.data.join("noto-sans"));
    let out = args
        .out
        .clone()
        .unwrap_or_else(|| args.data.join("mini-fonts"));

    eprintln!("loading fonts from {}...", fonts_dir.display());
    let maker = FontMaker::open(&fonts_dir, &args.base_ranges)?;
    let docs = document_characters(&chars)?;
    eprintln!(
        "{} document revisions have non-ASCII characters",
        docs.len()
    );

    let results: Vec<(&DocKey, Result<DocFonts, rfc_noto_fonts::Error>)> = docs
        .par_iter()
        .map(|(key, document)| {
            let fonts = maker.fonts_for_text(document.codepoints.iter().copied(), &document.cjk);
            (key, fonts)
        })
        .collect();

    let mut entries = Vec::new();
    // Each distinct font file once: relative path -> contents.
    let mut files: BTreeMap<String, Arc<[u8]>> = BTreeMap::new();
    let mut uncovered: BTreeMap<u32, u64> = BTreeMap::new();
    let mut uncovered_docs: Vec<(&DocKey, Vec<u32>)> = Vec::new();
    let mut failures = Vec::new();
    for (key, result) in results {
        let (source, doc, rev) = key;
        let doc_fonts = match result {
            Ok(doc_fonts) => doc_fonts,
            Err(error) => {
                failures.push(format!("{doc}: {error}"));
                continue;
            }
        };
        for &codepoint in &doc_fonts.uncovered {
            *uncovered.entry(codepoint).or_insert(0) += 1;
        }
        if !doc_fonts.uncovered.is_empty() {
            uncovered_docs.push((key, doc_fonts.uncovered.clone()));
        }
        if doc_fonts.fonts.is_empty() {
            continue;
        }
        let fonts = doc_fonts
            .fonts
            .iter()
            .map(|font| {
                let path = format!(
                    "woff2/{}/{:016x}.woff2",
                    font.family,
                    fnv1a(&font.codepoints)
                );
                files
                    .entry(path.clone())
                    .or_insert_with(|| Arc::clone(&font.woff2));
                ManifestFont {
                    family: font.family.clone(),
                    unicode_range: font.unicode_range(),
                    characters: font.codepoints.len(),
                    woff2: path,
                    bytes: font.woff2.len(),
                }
            })
            .collect();
        entries.push(ManifestEntry {
            doc,
            rev: rev.as_deref(),
            source: *source,
            fonts,
            uncovered: doc_fonts
                .uncovered
                .iter()
                .map(|&cp| format_codepoint(cp))
                .collect(),
        });
    }

    for (path, contents) in &files {
        let path = out.join(path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
        }
        fs::write(&path, contents).with_context(|| format!("writing {}", path.display()))?;
    }
    fs::create_dir_all(&out).with_context(|| format!("creating {}", out.display()))?;
    write_manifest(&out.join("manifest.jsonl"), &entries)?;
    write_uncovered(&out.join("uncovered.tsv"), &uncovered)?;
    write_uncovered_docs(&out.join("uncovered-docs.tsv"), &uncovered_docs)?;
    let summary = summarize(docs.len(), &entries, &files, &uncovered, &failures);
    fs::write(out.join("summary.txt"), &summary)
        .with_context(|| format!("writing {}", out.join("summary.txt").display()))?;
    print!("{summary}");
    if !failures.is_empty() {
        bail!("{} documents failed", failures.len());
    }
    Ok(())
}

/// What the scan says about one document revision.
#[derive(Default)]
struct Document {
    codepoints: BTreeSet<u32>,
    /// Its runs of CJK text, the people of its XML whose entries contain Han, and the
    /// runs its author marked with a language.
    cjk: CjkText,
}

/// Every document revision's characters, merged over its XML and HTML files. Plain-text
/// files are left out: they are not what the HTML is rendered from, and the legacy ones
/// are decoded on a guess.
fn document_characters(path: &Path) -> Result<BTreeMap<DocKey, Document>> {
    let file = File::open(path)
        .with_context(|| format!("opening {} (run scan-chars first)", path.display()))?;
    let mut docs: BTreeMap<DocKey, Document> = BTreeMap::new();
    for (number, line) in BufReader::new(file).lines().enumerate() {
        let line = line.with_context(|| format!("reading {}", path.display()))?;
        let record: FileRecord = serde_json::from_str(&line)
            .with_context(|| format!("{}:{}", path.display(), number + 1))?;
        if record.format == Format::Txt {
            continue;
        }
        let document = docs
            .entry((record.source, record.doc, record.rev))
            .or_default();
        document.codepoints.extend(record.chars.keys().copied());
        document.cjk.people.extend(record.han_people);
        for (run, language) in record.lang_runs {
            document.cjk.langs.entry(run).or_insert(language);
        }
        for (run, count) in record.cjk_runs {
            *document.cjk.runs.entry(run).or_insert(0) += count;
        }
    }
    Ok(docs)
}

fn fnv1a(codepoints: &[u32]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in codepoints
        .iter()
        .flat_map(|codepoint| codepoint.to_le_bytes())
    {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn write_manifest(path: &Path, entries: &[ManifestEntry]) -> Result<()> {
    let context = || format!("writing {}", path.display());
    let mut writer = BufWriter::new(File::create(path).with_context(context)?);
    for entry in entries {
        serde_json::to_writer(&mut writer, entry).with_context(context)?;
        writer.write_all(b"\n").with_context(context)?;
    }
    writer.flush().with_context(context)
}

/// `codepoint  script  documents`, most documents first.
/// `source  doc  rev  characters  codepoints`: per document revision, the characters it
/// uses that no family has. Most characters first.
fn write_uncovered_docs(path: &Path, docs: &[(&DocKey, Vec<u32>)]) -> Result<()> {
    let mut sorted: Vec<&(&DocKey, Vec<u32>)> = docs.iter().collect();
    sorted.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(b.0)));
    let mut text = String::from("source\tdoc\trev\tcharacters\tcodepoints\n");
    for ((source, doc, rev), codepoints) in sorted {
        let list: Vec<String> = codepoints.iter().map(|&cp| format_codepoint(cp)).collect();
        // Writing to a String cannot fail.
        let _ = writeln!(
            text,
            "{}\t{doc}\t{}\t{}\t{}",
            source.dir(),
            rev.as_deref().unwrap_or(""),
            codepoints.len(),
            list.join(" ")
        );
    }
    fs::write(path, text).with_context(|| format!("writing {}", path.display()))
}

fn write_uncovered(path: &Path, uncovered: &BTreeMap<u32, u64>) -> Result<()> {
    let mut sorted: Vec<(u32, u64)> = uncovered.iter().map(|(&cp, &n)| (cp, n)).collect();
    sorted.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut text = String::from("codepoint\tscript\tdocuments\n");
    for (codepoint, documents) in sorted {
        let script = char::from_u32(codepoint).map_or("Unknown", |c| c.script().full_name());
        // Writing to a String cannot fail.
        let _ = writeln!(
            text,
            "{}\t{script}\t{documents}",
            format_codepoint(codepoint)
        );
    }
    fs::write(path, text).with_context(|| format!("writing {}", path.display()))
}

fn summarize(
    scanned: usize,
    entries: &[ManifestEntry],
    files: &BTreeMap<String, Arc<[u8]>>,
    uncovered: &BTreeMap<u32, u64>,
    failures: &[String],
) -> String {
    let mut by_family: BTreeMap<&str, u64> = BTreeMap::new();
    let mut largest: Option<(usize, &ManifestEntry)> = None;
    let mut sizes = Vec::with_capacity(entries.len());
    for entry in entries {
        let bytes: usize = entry.fonts.iter().map(|font| font.bytes).sum();
        sizes.push(bytes);
        if largest.is_none_or(|(best, _)| bytes > best) {
            largest = Some((bytes, entry));
        }
        for font in &entry.fonts {
            *by_family.entry(&font.family).or_insert(0) += 1;
        }
    }
    sizes.sort_unstable();
    let total_file_bytes: usize = files.values().map(|contents| contents.len()).sum();

    let mut s = String::new();
    // Writing to a String cannot fail.
    let _ = (|| -> std::fmt::Result {
        writeln!(s, "document revisions with non-ASCII characters: {scanned}")?;
        writeln!(
            s,
            "document revisions needing mini fonts:        {}",
            entries.len()
        )?;
        writeln!(
            s,
            "distinct font files written:                  {}",
            files.len()
        )?;
        writeln!(
            s,
            "total size of font files:                     {total_file_bytes} bytes"
        )?;
        writeln!(
            s,
            "failed:                                       {}",
            failures.len()
        )?;
        if let Some(&median) = sizes.get(sizes.len() / 2) {
            writeln!(s, "\nfont bytes per document revision:")?;
            writeln!(s, "  median:  {median}")?;
            if let Some((bytes, entry)) = largest {
                let rev = entry.rev.map(|rev| format!("-{rev}")).unwrap_or_default();
                writeln!(s, "  largest: {bytes} ({}{rev})", entry.doc)?;
            }
        }
        writeln!(s, "\ndocument revisions using each family:")?;
        let mut families: Vec<(&str, u64)> = by_family.into_iter().collect();
        families.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        for (family, count) in families {
            writeln!(s, "  {family:<32} {count:>6}")?;
        }
        writeln!(
            s,
            "\ncharacters none of the downloaded families has: {} (see uncovered.tsv)",
            uncovered.len()
        )?;
        if !failures.is_empty() {
            writeln!(s, "\nfailures:")?;
            for failure in failures {
                writeln!(s, "  {failure}")?;
            }
        }
        Ok(())
    })();
    s
}
