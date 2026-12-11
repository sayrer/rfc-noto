# rfc-noto

Mini web fonts for the non-ASCII characters in RFCs and Internet-Drafts.

RFC HTML renders its text in the IETF-hosted Noto Sans, which serves only fixed Unicode
ranges (Latin, Greek, Cyrillic, Vietnamese, Devanagari). Anything else falls back to
whatever fonts the reader has. This repository finds those characters in every published
document and cuts small WOFF2 fonts from the Noto Sans families that hold exactly them.

```
./download.sh                               # RFCs, drafts, fonts into data/
cargo run --release -p scan-chars           # data/chars/: non-ASCII characters per document
cargo run --release -p rfc-noto-fonts       # data/mini-fonts/: fonts + manifest.jsonl
```

## Downloading the data

`./download.sh` fetches the RFCs, the Internet-Draft archive, and the Noto Sans fonts into
`data/`, which is git-ignored. Pass target names to fetch only some of them:

```
./download.sh                # everything
./download.sh rfcs fonts     # targets: rfcs, drafts, fonts
```

The RFC and draft fetches need GNU rsync 3.x. macOS ships openrsync, which the scripts
reject; run `brew install rsync && hash -r`, or point `RSYNC=` at a GNU rsync.

| Script | Target | Destination | Size |
|---|---|---|---|
| `scripts/fetch-rfcs.sh` | `rfcs` | `data/rfc-archive` | ~930 MB |
| `scripts/fetch-drafts.sh` | `drafts` | `data/id-archive` | ~22 GB |
| `scripts/fetch-noto-sans.sh` | `fonts` | `data/noto-sans` | ~880 MB |

Each script also takes an optional destination directory as its first argument, e.g.
`scripts/fetch-drafts.sh ~/ietf/id-archive` to update an existing mirror.

### `scripts/fetch-rfcs.sh`

Mirrors the RFC series from `rsync.rfc-editor.org::rfcs`:

- `rfcN.html` for every RFC.
- `rfcN.xml` wherever it exists: RFC 8650 onward, when XML became the publication
  format. Earlier RFCs have no XML.
- `rfc-index.xml`, the RFC Editor's metadata index (titles, authors, status,
  obsoletes/updates).

Re-running fetches only what changed and never deletes local files.

### `scripts/fetch-drafts.sh`

Mirrors the full IETF Internet-Draft archive from `rsync.ietf.org::id-archive`: every
revision of every draft, in every format published (`.txt`, `.xml`, `.html`, `.pdf`,
`.p7s` signatures, and older `.ps` / `.Z`). About 420,000 files. Re-running fetches only
new drafts.

### `scripts/fetch-noto-sans.sh`

Fetches every Noto Sans font face, one directory per family:

- `NotoSans*/`: the unhinted static TTFs from
  [notofonts/notofonts.github.io](https://github.com/notofonts/notofonts.github.io), for
  the base Noto Sans family and every script family (Arabic, Devanagari, Adlam, ...).
  One file per weight, width, and style.
- `NotoSansCJK/`: static OTFs from [notofonts/noto-cjk](https://github.com/notofonts/noto-cjk)
  for Japanese, Korean, Simplified Chinese, Traditional Chinese, and Hong Kong, 7 weights each.
- `NotoSansMonoCJK/`: Regular and Bold for the same five regions.

It also fetches two families Noto Sans has no counterpart for:

- `NotoSerifTangut/`: Tangut exists only as a Serif family (6,914 characters).
- `NotoEmoji/`: the monochrome emoji font from
  [google/fonts](https://github.com/google/fonts/tree/main/ofl/notoemoji), which ships as
  one variable-weight file, `NotoEmoji[wght].ttf`.

Only the font files are downloaded, not the repositories' history. `SOURCES.txt` records
the commit each repository was fetched at; set `NOTO_REF` / `NOTO_CJK_REF` /
`GOOGLE_FONTS_REF` to pin a commit or branch (default `main`). The new copy is built beside the old one and swapped in at the
end, so a failed run leaves the previous fonts intact.

## Finding the characters: `scan-chars`

```
cargo run --release -p scan-chars -- [--data data] [--out data/chars]
```

Reads every `.txt`, `.xml` and `.html` file in `data/rfc-archive` and `data/id-archive`
(about 325,000 files, under 10 seconds) and records each one's non-ASCII characters.

- Character references in XML and HTML (`&#x5B57;`, `&eacute;`) are decoded and counted
  as the characters they stand for.
- Files that are not valid UTF-8 are decoded with the encoding they declare, or as
  Windows-1252 if they declare none. Those guessed decodes are labelled
  `windows-1252-fallback` in the output.
- Other formats (`.pdf`, `.ps`, `.p7s`, `.Z`) are not read; `summary.txt` counts them.

Output, in `data/chars/`:

| File | Contents |
|---|---|
| `files.jsonl` | One line per file with any non-ASCII: `doc`, `rev`, `source` (`rfc` or `id`), `file`, `format`, `encoding`, and `chars` as `[["U+00E9", 12], ...]` |
| `docs.jsonl` | The same, merged per document over all revisions and formats |
| `codepoints.tsv` | Every codepoint seen: script, occurrences, documents, files |
| `summary.txt` | Files read and skipped, and how they were decoded |

## Building the fonts: `rfc-noto-fonts`

A library, plus a `make-fonts` command that runs it over the scan.

A character needs a mini font if the base font does not render it: it is outside the
ranges in `base-ranges.txt` (what the IETF-hosted Noto Sans serves; refresh with
`scripts/fetch-base-ranges.sh`) or Noto Sans has no glyph for it. Control characters are
ignored. Each character is taken from the Regular face of one family:

- its script's own family (`NotoSansHebrew`, `NotoSansArabic`, ..., or `NotoSerifTangut`);
- Han, Kana, Hangul and CJK punctuation from one Noto Sans CJK region per document:
  Japanese if the document has Kana, Korean if Hangul, Traditional Chinese if Bopomofo,
  otherwise Simplified Chinese;
- arrows, box drawing, operators and other symbols from `NotoSansMono`, then
  `NotoSansMath`, `NotoSansSymbols`, `NotoSansSymbols2`. Mono is first because these
  mostly appear in fixed-width diagrams, where a proportional glyph breaks the alignment;
- emoji from `NotoEmoji`, used only for characters no other family has, since it also
  contains digits and arrows. It is a variable font and is cut at its default weight, so
  the mini font is a plain static one.

Characters none of the downloaded families has (some historic scripts, musical notation,
unassigned code points) are reported, not dropped silently.

### The triangle

U+25B2 ▲ is the "back to top" link of the HTML template, so it is in nearly every
document, and the base font does not serve it. It is never put in a mini font. One shared
font holds it: `fonts/noto-sans-triangle.woff2` (2.4 KB, from Noto Sans Symbols 2).

### Library

```rust
use std::path::Path;
use rfc_noto_fonts::FontMaker;

let maker = FontMaker::open(Path::new("data/noto-sans"), Path::new("base-ranges.txt"))?;
// Pass all of a document's characters; the ones the base font covers are ignored.
let fonts = maker.fonts_for(text.chars().map(u32::from))?;
for font in &fonts.fonts {
    font.family;            // "NotoSansCJKsc"
    font.unicode_range();   // "U+4E00, U+5965, U+7A42", for the @font-face rule
    font.woff2;             // the font file's bytes
}
fonts.uncovered;            // characters no family has
```

Each font's character map holds exactly the characters listed, which the library checks
after cutting it. Subsetting is HarfBuzz's (built from source with the crate, nothing to
install), so the fonts keep the shaping rules their characters need.

### Command

```
cargo run --release -p rfc-noto-fonts -- [--data data] [--out data/mini-fonts]
```

For every document revision, merges the characters of its XML and HTML files and builds
its fonts. Output, in `data/mini-fonts/`:

| File | Contents |
|---|---|
| `manifest.jsonl` | One line per document revision that needs fonts |
| `woff2/<Family>/<hash>.woff2` | Each distinct font once; revisions with the same characters share a file |
| `uncovered.tsv` | Characters none of the downloaded families has, with script and document count |
| `summary.txt` | Counts, sizes, and families used |

A manifest line:

```json
{"doc":"rfc10036","source":"rfc","fonts":[{"family":"NotoSansCJKsc","unicode_range":"U+4E00, U+5965, U+7A42","characters":3,"woff2":"woff2/NotoSansCJKsc/555bb75d27031c61.woff2","bytes":1932}]}
```

Drafts also carry `"rev":"03"`, and a document with characters no family covers lists
them under `"uncovered"`. To use a font, declare one `@font-face` per entry with its
`unicode_range`, all under one family name, and add that name to the page's font stacks.

### One-off fonts

```
cargo run --release -p rfc-noto-fonts --example one_off -- covers data/noto-sans U+25B2
cargo run --release -p rfc-noto-fonts --example one_off -- subset <font> <out.woff2> U+25B2 ...
```

`covers` lists the families whose Regular face has all the given characters; `subset`
writes a WOFF2 holding only them.

### Tests

`cargo test` runs the unit tests. The tests that cut real fonts need the downloaded
families: `cargo test --release -p rfc-noto-fonts -- --ignored`.
