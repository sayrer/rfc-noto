# Test fixtures

Small examples taken from the full download, so the tests and CI never download anything.
Rebuild them with `scripts/make-fixtures.sh` (needs `./download.sh` to have run).

## Documents (`data/rfc-archive`, `data/id-archive`)

Real RFC and Internet-Draft files, copied unchanged. Each covers one case:

| File | Case |
|---|---|
| `rfc270.html` | bare `<pre>` fragment, not UTF-8, no declared encoding: decoded as Windows-1252 on a guess |
| `rfc5791.html` | pure ASCII on disk; its only non-ASCII character is the reference `&nbsp;` |
| `draft-dachille-diverse-inter-region-path-setup-02.txt` | plain text that is not UTF-8 |
| `draft-stroeder-mailboxrelatedobject-00.xml` | not UTF-8, declares `windows-1252` in its XML declaration |
| `draft-reschke-http-jfv-17.xml` | pure ASCII; one numeric character reference |
| `draft-momoka-httpbis-settings-enable-websockets-00.xml` | an author named in Han with a Japanese ASCII name and no Kana: the Japanese CJK font |
| `draft-richards-fake-draft-00.{txt,xml,html}` | Han and Kana, so the Japanese CJK font; the HTML has the template's ▲ |
| `draft-dkg-xml2rfc-test-leading-whitespace-00.{txt,xml,html}` | box-drawing characters in a diagram |
| `draft-3gpp-collaboration-01.txt` | pure ASCII: produces no record |
| `draft-zzhang-rift-sr-03.txt.p7s` | a format the scanner skips and counts |

## Fonts (`data/noto-sans`)

The Regular faces of the Noto families the tests draw on, each cut down to the characters
in the fixture documents and in `font-test-chars.txt`. They are laid out like the full
download and pick the same family for those characters, so they stand in for it. The
emoji font is still a variable font, as upstream ships it. Licensed under the SIL Open
Font License (`data/noto-sans/OFL.txt`), like the fonts they were cut from.

## Expected output (`expected/chars/files.jsonl`)

What `scan-chars` reports for the documents above.
