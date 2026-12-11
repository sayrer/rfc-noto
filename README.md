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
- XML and HTML comments are skipped: text an author left commented out is never displayed
  and needs no font. A `<!--` that is never closed is not treated as a comment.
- Files that are not valid UTF-8 are decoded with the encoding they declare, or as
  Windows-1252 if they declare none. Those guessed decodes are labelled
  `windows-1252-fallback` in the output.
- Other formats (`.pdf`, `.ps`, `.p7s`, `.Z`) are not read; `summary.txt` counts them.

Output, in `data/chars/`:

| File | Contents |
|---|---|
| `files.jsonl` | One line per file with any non-ASCII: `doc`, `rev`, `source` (`rfc` or `id`), `file`, `format`, `encoding`, and `chars` as `[["U+00E9", 12], ...]`. XML files also list `han_people` (below) |
| `docs.jsonl` | The same, merged per document over all revisions and formats |
| `codepoints.tsv` | Every codepoint seen: script, occurrences, documents, files |
| `summary.txt` | Files read and skipped, and how they were decoded |

### Listing the documents

Two scripts print tables from the generated data (Python 3, no dependencies):

```
scripts/xml-non-ascii.py [--latest] [--source rfc|id] [--limit N]
scripts/needs-fonts.py   [--latest] [--source rfc|id] [--limit N] [--tsv]
```

- `xml-non-ascii.py` reads `data/chars/files.jsonl` and lists the XML files with non-ASCII
  characters in two tables, each sorted by count: letters (of any script, with combining
  marks) and symbols (everything else: box drawing, arrows, punctuation, spaces).
- `needs-fonts.py` reads `data/mini-fonts/manifest.jsonl` and lists the document revisions
  that need mini fonts, with the characters, bytes and families of each.

`--latest` keeps only the newest listed revision of each draft.

### People with Han names

Han characters are shared by Chinese, Japanese and Korean, and each draws them
differently, so the font builder needs to know whose they are. For XML files that contain
Han, the scanner parses the document (with `quick-xml`) and records every `<author>` and
`<contact>` whose element contains Han characters, with the person's name in Latin letters
and the number of Han characters in the element, organization and address included:

```json
"han_people":[{"name":"Kazuho Oku","han":3,"runs":["奥 一穂"]}]
```

`runs` is the CJK text in the element, as below.

The name is `asciiFullname` if the element has one, else `fullname` or the initials and
surname, whichever is written in Latin letters. A file that is not well-formed XML gives
the people found before the first error.

### Runs of CJK text

For XML and HTML files with any CJK letters, the scanner also records each distinct run of
CJK text and how often it occurs:

```json
"cjk_runs":{"奥 一穂":2,"東京タワー":1}
```

A run is a stretch of Han, Kana, Hangul and Bopomofo with nothing else in it but the
punctuation written with them (`、。「」`, the ideographic space, fullwidth forms) and single
spaces between two such characters. Markup ends a run, so a name in an attribute value is
a run of its own. The font builder decides the language of each run by itself where it can.

### Text marked with a language

For XML files with CJK letters and an `xml:lang` anywhere, the scanner parses the document
and records the runs that are in an element marked as Chinese, Japanese or Korean, or under
one, with the language tag in lower case:

```json
"lang_runs":{"青山学院大学":"ja"}
```

The nearest `xml:lang` counts, as XML defines it, so one for another language, or an
empty one, ends the marking. The `xml:lang="en"` on the root of most documents is not
recorded: it says nothing about the CJK text.

## Building the fonts: `rfc-noto-fonts`

A library, plus a `make-fonts` command that runs it over the scan.

A character needs a mini font if the base font does not render it: it is outside the
ranges in `base-ranges.txt` (what the IETF-hosted Noto Sans serves; refresh with
`scripts/fetch-base-ranges.sh`) or Noto Sans has no glyph for it. Control characters are
ignored. Each character is taken from the Regular face of one family:

- its script's own family (`NotoSansHebrew`, `NotoSansArabic`, ..., or `NotoSerifTangut`);
- Han, Kana, Hangul and CJK punctuation from one Noto Sans CJK region per document:
  Japanese if the document has Kana, Korean if Hangul, Traditional Chinese if Bopomofo.
  Han goes by the run of text it is in, the people it belongs to and the character set
  it fits (below), so one document can use more than one region;
- arrows, box drawing, operators and other symbols from `NotoSansMono`, then
  `NotoSansMath`, `NotoSansSymbols`, `NotoSansSymbols2`. Mono is first because these
  mostly appear in fixed-width diagrams, where a proportional glyph breaks the alignment;
- emoji from `NotoEmoji`, used only for characters no other family has, since it also
  contains digits and arrows. It is a variable font and is cut at its default weight, so
  the mini font is a plain static one.

Characters none of the downloaded families has (some historic scripts, musical notation,
unassigned code points) are reported, not dropped silently.

### Whose Han it is

Han characters are shared by Chinese, Japanese and Korean, and each draws them
differently, so Noto Sans CJK comes as a face per region. A document can hold more than
one language: a Japanese name among Chinese ones, a Korean example beside a Japanese
university. So the face is chosen for each run of CJK text (the scan's `cjk_runs`), and a
character goes to the face of the runs it is found in.

Kana is always Japanese, Hangul Korean, and Bopomofo Traditional Chinese. For Han, a run
decides for itself when it can:

1. **Its author marked it with a language.** `xml:lang` on the element, or one above it,
   names the face: `ja` Japanese, `ko` Korean, `zh-Hant` or `zh-TW` Traditional Chinese,
   `zh-Hans` or `zh-CN` Simplified Chinese, `zh-HK` Hong Kong. Plain `zh` leaves Simplified
   or Traditional to the characters.
2. **It has Kana, Hangul or Bopomofo in it.** 東京タワー is Japanese, 東京 included.
3. **It is the text of a person whose name is recognised.** Each of the scan's `han_people`
   is classified by their Latin name as Japanese, Chinese, Korean or none of them, using
   the [cjk-name-origin](https://github.com/sayrer/cjk-name-origin) crate: 奥 一穂 beside
   "Kazuho Oku" is Japanese. A Chinese name leaves Simplified or Traditional to the
   characters.
4. **Its Han fits only one national character set.** Each language uses its own selection
   of Han, and had a character set holding it: GB 2312 for Simplified Chinese, Big5 for
   Traditional Chinese, JIS X 0208 for Japanese. 穂 is only in the Japanese set and 刘 only
   in the Simplified Chinese one. Two characters can decide together: 東 is not Simplified
   and 学 is not Traditional, so 東京大学 is Japanese.

Only the first of these is not a guess, and it is how an author can correct a face the
others get wrong:

```xml
<organization>Aoyama Gakuin University (<span xml:lang="ja">青山学院大学</span>)</organization>
```

No document in the archive does this yet. Of 83,431 XML files, 16,584 have `xml:lang` on
their root element, always for English, and two have it anywhere else, neither on CJK
text (`cargo run --release -p scan-chars --example xml_lang` lists every use).

A run that cannot decide takes the document's face, found the same way from the whole
document: Kana anywhere, then the people (each votes with their Han), then the one
character set all its Han fits, then Hangul anywhere, then the set that holds the most
(Simplified Chinese first when they tie, then Traditional Chinese, then Japanese).

One font serves each character in a page, so a character found in runs of two languages
goes to the one it is found in most.

Over the full download, of the document revisions that would get the Simplified Chinese
face if Han without Kana or Hangul were simply taken to be Chinese:

| Now | Revisions | Decided by | Example |
|---|---|---|---|
| Japanese | 155 | a person's name | RFC 9000: 奥 一穂, Kazuho Oku |
| Japanese | 45 | the characters | RFC 9345; `draft-ietf-iri-bidi-guidelines` |
| Traditional Chinese | 91 | the characters | RFC 10073: 陳志華 |

And 26 revisions of 12 documents get more than one face, where one face used to serve
everything: `draft-duerst-eai-mailto` draws 青山学院大学 in the Japanese face and its
Hangul example in the Korean one, and `draft-ietf-mailmaint-smtputf8-syntax` uses three.

What this still gets wrong:

- Han in all three sets, in a run that is no recognised person's, takes the document's
  face: Simplified Chinese if nothing in the document says otherwise.
- Han in the Traditional Chinese and Japanese sets but not the Simplified one goes to
  Traditional Chinese. Most such documents are Chinese, but 宮崎駿 in RFC 10050 is not.
- A character used in both a Japanese and a Chinese run is drawn in one face for both.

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

// When the Han characters are known to be someone's:
use rfc_noto_fonts::names::name_region;
let fonts = maker.fonts_for_region(text.chars().map(u32::from), name_region("Kazuho Oku"))?;

// When the document's runs of CJK text and its people are known, as from the scan:
// a face for each run.
let fonts = maker.fonts_for_text(text.chars().map(u32::from), &cjk_text)?;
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

`cargo test` runs everything, and downloads nothing. The tests use `fixtures/`: a few
small real documents and the Noto fonts cut down to the characters those tests use (see
`fixtures/README.md`; `scripts/make-fixtures.sh` rebuilds them from the full download).
GitHub Actions runs `cargo test` on every push to `main`.

To run the font tests against the full download instead:

```
RFC_NOTO_FONTS=data/noto-sans cargo test -p rfc-noto-fonts --test fonts
```

## Characters with no font

For RFCs and drafts the gaps in Noto's coverage matter little: only 2,166 characters that
actually appear in a document lack a font, and 2,148 of those come from one Unicode test
draft. They are spread over 22 documents, all Internet-Drafts and no RFCs
(`data/mini-fonts/uncovered-docs.tsv` lists them per revision):

| Document | Revisions | Characters | What they are |
|---|---|---|---|
| `draft-rathnayake-xml2rfc-unicode` | 2 | 2,148 | samples of many Unicode scripts, plus unassigned code points |
| `draft-slevinski-formal-signwriting` | 3 | 7 | unassigned code points: U+40012, U+4001A, U+421CB, U+45841, U+49A2C, U+4B7C5, U+4B809 |
| `draft-das-safety-first-execution-finality` | 1 | 4 | private-use: U+F8F1, U+F8F2, U+F8F3, U+F8F4 |
| `draft-das-receipt-gated-iev` | 1 | 3 | private-use: U+10FF92, U+10FFF4, U+10FFF7 |
| `draft-chapin-additional-reserved-tlds` | 1 | 2 | private-use: U+F0A7, U+F0B7 |
| `draft-hamarsheh-behave-biav2` | 1 | 2 | private-use: U+F0A7, U+F0B7 |
| `draft-huang-sfc-service-forwarding-label` | 1 | 2 | private-use: U+F0A7, U+F0B7 |
| `draft-jankiewicz-v6ops-v4v6biblio` | 4 | 2 | private-use: U+F0A7, U+F0B7 |
| `draft-xu-mptcp-prmp` | 1 | 2 | private-use: U+F0A7, U+F0B7 |
| `draft-buckeyne-jsox-format` | 2 | 1 | U+1D11E, the musical G clef |
| `draft-das-agent-credential-privacy` | 1 | 1 | private-use: U+F0B7 |
| `draft-das-agent-tool-integrity` | 1 | 1 | private-use: U+F0B7 |
| `draft-das-ai-safety-evidence-consistency-profiles` | 1 | 1 | private-use: U+F8F1 |
| `draft-das-cross-device-authority-revocation` | 1 | 1 | private-use: U+F0B7 |
| `draft-das-cross-platform-ai-interoperability` | 1 | 1 | private-use: U+F0B7 |
| `draft-das-distributed-effect-recovery` | 1 | 1 | private-use: U+F0B7 |
| `draft-das-finality-sink-enforcement` | 1 | 1 | private-use: U+F0B7 |
| `draft-das-hardware-execution-finality` | 1 | 1 | private-use: U+F0B7 |
| `draft-das-multi-agent-authority-control` | 1 | 1 | private-use: U+F0B7 |
| `draft-das-protected-transaction-authority` | 1 | 1 | private-use: U+F0B7 |
| `draft-geng-bmwg-srv6-service-guideline` | 2 | 1 | private-use: U+F09F |
| `draft-trung-netext-flow-mobility-support` | 1 | 1 | private-use: U+F06C |

Apart from the test draft, nearly all are private-use code points, which have no standard
glyph in any font. `U+F0B7` and `U+F0A7` are where the Symbol and Wingdings fonts put
their bullets, which usually means text pasted from a word processor.
