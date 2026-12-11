# rfc-noto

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

Only the font files are downloaded, not the repositories' history. `SOURCES.txt` records
the commit each repository was fetched at; set `NOTO_REF` / `NOTO_CJK_REF` to pin a commit
or branch (default `main`). The new copy is built beside the old one and swapped in at the
end, so a failed run leaves the previous fonts intact.
