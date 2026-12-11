//! Runs `make-fonts` end to end over the recorded scan of the fixture documents, with the
//! stand-in fonts in `fixtures/`. Nothing is downloaded.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn make_fonts(name: &str) -> PathBuf {
    let root = root();
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let output = Command::new(env!("CARGO_BIN_EXE_make-fonts"))
        .arg("--data")
        .arg(root.join("fixtures/data"))
        .arg("--chars")
        .arg(root.join("fixtures/expected/chars/files.jsonl"))
        .arg("--base-ranges")
        .arg(root.join("base-ranges.txt"))
        .arg("--out")
        .arg(&out)
        .output();
    let output = match output {
        Ok(output) => output,
        Err(error) => panic!("running make-fonts: {error}"),
    };
    assert!(
        output.status.success(),
        "make-fonts failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    out
}

fn manifest(out: &Path) -> Vec<Value> {
    let path = out.join("manifest.jsonl");
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => panic!("reading {}: {error}", path.display()),
    };
    text.lines()
        .map(|line| match serde_json::from_str(line) {
            Ok(value) => value,
            Err(error) => panic!("{line}: {error}"),
        })
        .collect()
}

#[test]
fn only_documents_with_unusual_characters_get_fonts() {
    let out = make_fonts("make-fonts-manifest");
    let entries = manifest(&out);
    let summary: Vec<(String, String, String)> = entries
        .iter()
        .flat_map(|entry| {
            let doc = entry["doc"].as_str().unwrap_or_default().to_string();
            entry["fonts"]
                .as_array()
                .into_iter()
                .flatten()
                .map(move |font| {
                    (
                        doc.clone(),
                        font["family"].as_str().unwrap_or_default().to_string(),
                        font["unicode_range"]
                            .as_str()
                            .unwrap_or_default()
                            .to_string(),
                    )
                })
        })
        .collect();
    let expected = [
        // Box drawing in a diagram.
        (
            "draft-dkg-xml2rfc-test-leading-whitespace",
            "NotoSansMono",
            "U+2500, U+2514, U+251C, U+252C, U+2574",
        ),
        // Han alone, in the name of an author whose ASCII name is Japanese: the Japanese
        // face, where the characters by themselves would get the Simplified Chinese one.
        (
            "draft-momoka-httpbis-settings-enable-websockets",
            "NotoSansCJKjp",
            "U+5C71, U+672C, U+6843, U+6B4C",
        ),
        // Han with Kana: the Japanese face supplies both.
        (
            "draft-richards-fake-draft",
            "NotoSansCJKjp",
            "U+3044, U+304A, U+304F, U+3055, U+3060, U+3064, U+3092, U+4E09, U+610F, U+8336",
        ),
    ];
    let got: Vec<(&str, &str, &str)> = summary
        .iter()
        .map(|(doc, family, range)| (doc.as_str(), family.as_str(), range.as_str()))
        .collect();
    assert_eq!(got, expected);
    // The documents whose characters the base font covers, and the triangle of the page
    // template, need nothing: they are not in the manifest.
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[1]["rev"], "00");
}

#[test]
fn every_manifest_font_is_written_as_woff2() {
    let out = make_fonts("make-fonts-files");
    for entry in manifest(&out) {
        for font in entry["fonts"].as_array().into_iter().flatten() {
            let path = out.join(font["woff2"].as_str().unwrap_or_default());
            let bytes = match std::fs::read(&path) {
                Ok(bytes) => bytes,
                Err(error) => panic!("reading {}: {error}", path.display()),
            };
            assert_eq!(&bytes[..4], b"wOF2", "{}", path.display());
            assert_eq!(Some(bytes.len() as u64), font["bytes"].as_u64());
        }
    }
}

#[test]
fn the_template_triangle_is_left_out_of_the_manifest() {
    // The fixture HTML has the template's "back to top" triangle...
    let scan = root().join("fixtures/expected/chars/files.jsonl");
    let scanned = match std::fs::read_to_string(&scan) {
        Ok(text) => text,
        Err(error) => panic!("reading {}: {error}", scan.display()),
    };
    assert!(scanned.contains("[\"U+25B2\",1]"));
    // ...and no font in the manifest carries it.
    let out = make_fonts("make-fonts-triangle");
    for entry in manifest(&out) {
        for font in entry["fonts"].as_array().into_iter().flatten() {
            let range = font["unicode_range"].as_str().unwrap_or_default();
            assert!(!range.contains("25B2"), "{range}");
        }
    }
}
