//! Reads every RFC and Internet-Draft under `data/` and records the non-ASCII characters
//! each one contains.
//!
//! Outputs (in `--out`, default `data/chars`):
//! - `files.jsonl`: one record per file that has any non-ASCII character
//! - `docs.jsonl`: the same, merged per document across revisions and formats
//! - `codepoints.tsv`: every codepoint seen, with script, occurrences, documents, files
//! - `summary.txt`: what was read, what was skipped, how it was decoded

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::Parser;
use rayon::prelude::*;
use rfc_noto_core::decode::FALLBACK_LABEL;
use rfc_noto_core::{
    CharCounts, DocId, DocRecord, FileRecord, Format, HanPerson, RunCounts, RunLangs, Source,
    cjk_runs, count_non_ascii, decode, format_codepoint, han_people, is_cjk_letter, lang_runs,
};
use unicode_script::{Script, UnicodeScript};

#[derive(Parser)]
#[command(about = "Record the non-ASCII characters of every downloaded RFC and Internet-Draft")]
struct Args {
    /// Directory holding `rfc-archive/` and `id-archive/`.
    #[arg(long, default_value = "data")]
    data: PathBuf,
    /// Where to write the results. Defaults to `<data>/chars`.
    #[arg(long)]
    out: Option<PathBuf>,
}

/// A file to read.
struct Input {
    source: Source,
    name: String,
    format: Format,
}

/// What reading one file produced.
struct Scanned {
    source: Source,
    format: Format,
    /// Encoding label, for files that were not pure ASCII.
    encoding: Option<&'static str>,
    record: Option<FileRecord>,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let out = args.out.clone().unwrap_or_else(|| args.data.join("chars"));

    let mut inputs = Vec::new();
    let mut skipped: BTreeMap<(Source, String), u64> = BTreeMap::new();
    let mut missing = Vec::new();
    for source in [Source::Rfc, Source::Id] {
        let dir = args.data.join(source.dir());
        if !dir.is_dir() {
            missing.push(dir);
            continue;
        }
        list_dir(&dir, source, &mut inputs, &mut skipped)?;
    }
    if inputs.is_empty() {
        bail!(
            "nothing to scan under {}: run ./download.sh first",
            args.data.display()
        );
    }
    for dir in &missing {
        eprintln!("warning: {} does not exist; skipped", dir.display());
    }
    eprintln!("scanning {} files...", inputs.len());

    let results: Vec<Result<Scanned>> = inputs
        .par_iter()
        .map(|input| scan_file(&args.data, input))
        .collect();

    let mut records = Vec::new();
    let mut stats = Stats::default();
    let mut failures = Vec::new();
    for result in results {
        match result {
            Ok(scanned) => {
                stats.add(&scanned);
                records.extend(scanned.record);
            }
            Err(error) => failures.push(format!("{error:#}")),
        }
    }
    records.sort_by(|a, b| (a.source, &a.file).cmp(&(b.source, &b.file)));

    fs::create_dir_all(&out).with_context(|| format!("creating {}", out.display()))?;
    write_jsonl(&out.join("files.jsonl"), &records)?;
    let docs = merge_docs(&records);
    write_jsonl(&out.join("docs.jsonl"), &docs)?;
    write_codepoints(&out.join("codepoints.tsv"), &records, &docs)?;
    let summary = summarize(
        &inputs, &skipped, &missing, &stats, &records, &docs, &failures,
    );
    fs::write(out.join("summary.txt"), &summary)
        .with_context(|| format!("writing {}", out.join("summary.txt").display()))?;
    print!("{summary}");

    if !failures.is_empty() {
        bail!("{} files could not be read", failures.len());
    }
    Ok(())
}

/// Sort a directory's entries into files to read and a count of everything else.
fn list_dir(
    dir: &Path,
    source: Source,
    inputs: &mut Vec<Input>,
    skipped: &mut BTreeMap<(Source, String), u64>,
) -> Result<()> {
    let entries = fs::read_dir(dir).with_context(|| format!("listing {}", dir.display()))?;
    for entry in entries {
        let entry = entry.with_context(|| format!("listing {}", dir.display()))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let file_type = entry
            .file_type()
            .with_context(|| format!("reading the type of {}", entry.path().display()))?;
        let reason = if file_type.is_dir() {
            "(directory)".to_string()
        } else if let Some(format) = Format::from_file_name(&name) {
            inputs.push(Input {
                source,
                name,
                format,
            });
            continue;
        } else {
            match name.rsplit_once('.') {
                Some((_, ext)) => format!(".{}", ext.to_ascii_lowercase()),
                None => "(no extension)".to_string(),
            }
        };
        *skipped.entry((source, reason)).or_insert(0) += 1;
    }
    Ok(())
}

fn scan_file(data: &Path, input: &Input) -> Result<Scanned> {
    let path = data.join(input.source.dir()).join(&input.name);
    let bytes = fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
    let markup = input.format.is_markup();
    let mut scanned = Scanned {
        source: input.source,
        format: input.format,
        encoding: None,
        record: None,
    };
    // Pure ASCII with no character reference cannot contribute anything.
    if bytes.is_ascii() && !(markup && bytes.contains(&b'&')) {
        return Ok(scanned);
    }
    let decoded = decode(&bytes);
    if !bytes.is_ascii() {
        scanned.encoding = Some(decoded.encoding);
    }
    let mut chars = CharCounts::new();
    count_non_ascii(&decoded.text, markup, &mut chars);
    if !chars.is_empty() {
        let id = DocId::from_file_name(&input.name);
        scanned.record = Some(FileRecord {
            doc: id.doc,
            rev: id.rev,
            source: input.source,
            file: input.name.clone(),
            format: input.format,
            encoding: decoded.encoding.to_string(),
            han_people: han_people_of(input.format, &decoded.text, &chars),
            cjk_runs: cjk_runs_of(input.format, &decoded.text, &chars),
            lang_runs: lang_runs_of(input.format, &decoded.text, &chars),
            chars,
        });
    }
    Ok(scanned)
}

/// The people of an XML file whose entries contain Han characters. The file is only
/// parsed when it has Han at all, which few do.
fn han_people_of(format: Format, text: &str, chars: &CharCounts) -> Vec<HanPerson> {
    let has_han = || {
        chars
            .keys()
            .filter_map(|&codepoint| char::from_u32(codepoint))
            .any(|c| c.script() == Script::Han)
    };
    if format == Format::Xml && has_han() {
        han_people(text)
    } else {
        Vec::new()
    }
}

/// The runs of an XML file that its author marked with a CJK language. The file is only
/// parsed when it has CJK letters and mentions `xml:lang` somewhere.
fn lang_runs_of(format: Format, text: &str, chars: &CharCounts) -> RunLangs {
    let has_cjk = || {
        chars
            .keys()
            .filter_map(|&codepoint| char::from_u32(codepoint))
            .any(is_cjk_letter)
    };
    if format == Format::Xml && text.contains("xml:lang") && has_cjk() {
        lang_runs(text)
    } else {
        RunLangs::new()
    }
}

/// The CJK runs of an XML or HTML file. Plain text is left out, as the font builder
/// leaves it out.
fn cjk_runs_of(format: Format, text: &str, chars: &CharCounts) -> RunCounts {
    let has_cjk = || {
        chars
            .keys()
            .filter_map(|&codepoint| char::from_u32(codepoint))
            .any(is_cjk_letter)
    };
    if format.is_markup() && has_cjk() {
        cjk_runs(text, true)
    } else {
        RunCounts::new()
    }
}

/// Per source and format: files read, files with non-ASCII bytes by decoding used.
#[derive(Default)]
struct Stats {
    read: BTreeMap<(Source, Format), u64>,
    encodings: BTreeMap<(Source, Format, &'static str), u64>,
}

impl Stats {
    fn add(&mut self, scanned: &Scanned) {
        *self
            .read
            .entry((scanned.source, scanned.format))
            .or_insert(0) += 1;
        if let Some(encoding) = scanned.encoding {
            *self
                .encodings
                .entry((scanned.source, scanned.format, encoding))
                .or_insert(0) += 1;
        }
    }
}

fn merge_docs(records: &[FileRecord]) -> Vec<DocRecord> {
    let mut docs: BTreeMap<(Source, &str), DocRecord> = BTreeMap::new();
    for record in records {
        let doc = docs
            .entry((record.source, &record.doc))
            .or_insert_with(|| DocRecord {
                doc: record.doc.clone(),
                source: record.source,
                files: 0,
                chars: CharCounts::new(),
            });
        doc.files += 1;
        for (&codepoint, &count) in &record.chars {
            *doc.chars.entry(codepoint).or_insert(0) += count;
        }
    }
    docs.into_values().collect()
}

fn write_jsonl<T: serde::Serialize>(path: &Path, rows: &[T]) -> Result<()> {
    let file = File::create(path).with_context(|| format!("creating {}", path.display()))?;
    let mut writer = BufWriter::new(file);
    for row in rows {
        serde_json::to_writer(&mut writer, row)
            .with_context(|| format!("writing {}", path.display()))?;
        writer
            .write_all(b"\n")
            .with_context(|| format!("writing {}", path.display()))?;
    }
    writer
        .flush()
        .with_context(|| format!("writing {}", path.display()))
}

/// `codepoint  script  occurrences  documents  files`, most documents first.
fn write_codepoints(path: &Path, records: &[FileRecord], docs: &[DocRecord]) -> Result<()> {
    #[derive(Default)]
    struct Row {
        occurrences: u64,
        documents: u64,
        files: u64,
    }
    let mut rows: BTreeMap<u32, Row> = BTreeMap::new();
    for record in records {
        for (&codepoint, &count) in &record.chars {
            let row = rows.entry(codepoint).or_default();
            row.occurrences += count;
            row.files += 1;
        }
    }
    for doc in docs {
        for &codepoint in doc.chars.keys() {
            rows.entry(codepoint).or_default().documents += 1;
        }
    }
    let mut rows: Vec<(u32, Row)> = rows.into_iter().collect();
    rows.sort_by(|a, b| b.1.documents.cmp(&a.1.documents).then(a.0.cmp(&b.0)));

    let file = File::create(path).with_context(|| format!("creating {}", path.display()))?;
    let mut writer = BufWriter::new(file);
    let write_error = || format!("writing {}", path.display());
    writeln!(writer, "codepoint\tscript\toccurrences\tdocuments\tfiles")
        .with_context(write_error)?;
    for (codepoint, row) in rows {
        let script = char::from_u32(codepoint).map_or("Unknown", |c| c.script().full_name());
        writeln!(
            writer,
            "{}\t{}\t{}\t{}\t{}",
            format_codepoint(codepoint),
            script,
            row.occurrences,
            row.documents,
            row.files
        )
        .with_context(write_error)?;
    }
    writer.flush().with_context(write_error)
}

fn summarize(
    inputs: &[Input],
    skipped: &BTreeMap<(Source, String), u64>,
    missing: &[PathBuf],
    stats: &Stats,
    records: &[FileRecord],
    docs: &[DocRecord],
    failures: &[String],
) -> String {
    let mut s = String::new();
    // Writing to a String cannot fail.
    let _ = summarize_into(
        &mut s, inputs, skipped, missing, stats, records, docs, failures,
    );
    s
}

// A report over everything the run collected; bundling the arguments would only move the list.
#[allow(clippy::too_many_arguments)]
fn summarize_into(
    s: &mut String,
    inputs: &[Input],
    skipped: &BTreeMap<(Source, String), u64>,
    missing: &[PathBuf],
    stats: &Stats,
    records: &[FileRecord],
    docs: &[DocRecord],
    failures: &[String],
) -> std::fmt::Result {
    let total_skipped: u64 = skipped.values().sum();
    writeln!(
        s,
        "directory entries: {}",
        inputs.len() as u64 + total_skipped
    )?;
    writeln!(s, "files read:        {}", inputs.len())?;
    writeln!(s, "entries skipped:   {total_skipped}")?;
    writeln!(s, "files that could not be read: {}", failures.len())?;
    for dir in missing {
        writeln!(s, "missing directory: {}", dir.display())?;
    }

    writeln!(
        s,
        "\nfiles read, by source and format (with non-ASCII characters):"
    )?;
    for (&(source, format), &read) in &stats.read {
        let with = records
            .iter()
            .filter(|r| r.source == source && r.format == format)
            .count();
        writeln!(
            s,
            "  {:<12} {:<5} {read:>7} ({with})",
            source.dir(),
            format_name(format)
        )?;
    }

    writeln!(s, "\nfiles with non-ASCII bytes, by how they were decoded:")?;
    for (&(source, format, encoding), &count) in &stats.encodings {
        writeln!(
            s,
            "  {:<12} {:<5} {encoding:<22} {count:>7}",
            source.dir(),
            format_name(format)
        )?;
    }
    let fallback: u64 = stats
        .encodings
        .iter()
        .filter(|((_, _, encoding), _)| *encoding == FALLBACK_LABEL)
        .map(|(_, &count)| count)
        .sum();
    writeln!(s, "  decoded on a guess ({FALLBACK_LABEL}): {fallback}")?;

    writeln!(s, "\nentries skipped, by source and kind:")?;
    for ((source, reason), count) in skipped {
        writeln!(s, "  {:<12} {reason:<16} {count:>7}", source.dir())?;
    }

    let codepoints: std::collections::BTreeSet<u32> = docs
        .iter()
        .flat_map(|doc| doc.chars.keys().copied())
        .collect();
    writeln!(
        s,
        "\nfiles with non-ASCII characters:     {}",
        records.len()
    )?;
    writeln!(s, "documents with non-ASCII characters: {}", docs.len())?;
    writeln!(
        s,
        "distinct non-ASCII codepoints:       {}",
        codepoints.len()
    )?;

    if !failures.is_empty() {
        writeln!(s, "\nfailures:")?;
        for failure in failures {
            writeln!(s, "  {failure}")?;
        }
    }
    Ok(())
}

fn format_name(format: Format) -> &'static str {
    match format {
        Format::Txt => "txt",
        Format::Xml => "xml",
        Format::Html => "html",
    }
}
