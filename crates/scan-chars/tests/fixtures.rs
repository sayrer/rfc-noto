//! Runs the scanner over the small real documents in `fixtures/data` and compares its
//! output with the recorded result. Nothing is downloaded.

use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &Path) -> String {
    match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => panic!("reading {}: {error}", path.display()),
    }
}

/// Run `scan-chars` over the fixtures and return its output directory.
fn scan(name: &str) -> PathBuf {
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let status = Command::new(env!("CARGO_BIN_EXE_scan-chars"))
        .arg("--data")
        .arg(root().join("fixtures/data"))
        .arg("--out")
        .arg(&out)
        .output();
    let output = match status {
        Ok(output) => output,
        Err(error) => panic!("running scan-chars: {error}"),
    };
    assert!(
        output.status.success(),
        "scan-chars failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    out
}

#[test]
fn per_file_records_match_the_recorded_scan() {
    let out = scan("scan-records");
    let got = read(&out.join("files.jsonl"));
    let want = read(&root().join("fixtures/expected/chars/files.jsonl"));
    assert_eq!(got, want);
}

#[test]
fn every_decoding_case_is_in_the_fixtures() {
    let out = scan("scan-cases");
    let files = read(&out.join("files.jsonl"));
    let line = |file: &str| -> &str {
        let needle = format!("\"file\":\"{file}\"");
        match files.lines().find(|line| line.contains(&needle)) {
            Some(line) => line,
            None => panic!("{file} has no record"),
        }
    };
    // Not UTF-8 and declaring nothing: decoded as Windows-1252 on a guess, and labelled.
    let guessed = line("draft-dachille-diverse-inter-region-path-setup-02.txt");
    assert!(guessed.contains("\"encoding\":\"windows-1252-fallback\""));
    assert!(guessed.contains("[\"U+2019\",1]"));
    assert!(line("rfc270.html").contains("\"encoding\":\"windows-1252-fallback\""));
    // Not UTF-8 but declaring its encoding in the XML declaration.
    let declared = line("draft-stroeder-mailboxrelatedobject-00.xml");
    assert!(declared.contains("\"encoding\":\"windows-1252\""));
    assert!(declared.contains("[\"U+00F6\",2]"));
    // Pure ASCII on disk: the characters exist only as references (`&nbsp;`, `&#252;`).
    assert!(line("rfc5791.html").contains("[[\"U+00A0\",1]]"));
    assert!(line("draft-reschke-http-jfv-17.xml").contains("[[\"U+00FC\",1]]"));
    // A draft's revision is split from its name.
    assert!(
        line("draft-richards-fake-draft-00.html")
            .contains("\"doc\":\"draft-richards-fake-draft\",\"rev\":\"00\"")
    );
    // An author named in Han: recorded with their ASCII name, Han count and text, and the
    // name is one of the file's runs of CJK text.
    let named = line("draft-momoka-httpbis-settings-enable-websockets-00.xml");
    assert!(named.contains(
        "\"han_people\":[{\"name\":\"Momoka Yamamoto\",\"han\":4,\"runs\":[\"\u{5c71}\u{672c} \u{6843}\u{6b4c}\"]}]"
    ));
    assert!(named.contains("\"cjk_runs\":{\"\u{5c71}\u{672c} \u{6843}\u{6b4c}\":1}"));
    // Han that belongs to no person is not: the fake draft has none listed.
    let unnamed = line("draft-richards-fake-draft-00.xml");
    assert!(!unnamed.contains("han_people"));
    assert!(unnamed.contains("\"cjk_runs\":{\""));
    // A pure-ASCII file has no record at all.
    assert!(!files.contains("draft-3gpp-collaboration-01.txt"));
}

#[test]
fn summary_accounts_for_every_directory_entry() {
    let out = scan("scan-summary");
    let summary = read(&out.join("summary.txt"));
    // 14 entries: 13 documents read, and one signature file skipped by extension.
    assert!(summary.contains("directory entries: 14\n"), "{summary}");
    assert!(summary.contains("files read:        13\n"), "{summary}");
    assert!(summary.contains("entries skipped:   1\n"), "{summary}");
    assert!(summary.contains(".p7s"), "{summary}");
    assert!(
        summary.contains("decoded on a guess (windows-1252-fallback): 2\n"),
        "{summary}"
    );

    // docs.jsonl merges a document's formats: the fake draft has three files.
    let docs = read(&out.join("docs.jsonl"));
    assert!(
        docs.contains("\"doc\":\"draft-richards-fake-draft\",\"source\":\"id\",\"files\":3"),
        "{docs}"
    );
}
