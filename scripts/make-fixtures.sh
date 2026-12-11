#!/usr/bin/env bash
# Rebuild fixtures/ from the full download in data/ (run ./download.sh first).
# The tests and CI use only fixtures/; they never download anything.
#
#   fixtures/data/rfc-archive, id-archive   a few small real documents, copied unchanged
#   fixtures/data/noto-sans                 the real fonts cut down to the characters the
#                                           tests and those documents use
#   fixtures/expected/chars/files.jsonl     what scan-chars reports for those documents
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

# Each exercises one case; see fixtures/README.md.
rfc_files=(rfc270.html rfc5791.html)
id_files=(
    draft-richards-fake-draft-00.txt
    draft-richards-fake-draft-00.xml
    draft-richards-fake-draft-00.html
    draft-dkg-xml2rfc-test-leading-whitespace-00.txt
    draft-dkg-xml2rfc-test-leading-whitespace-00.xml
    draft-dkg-xml2rfc-test-leading-whitespace-00.html
    draft-dachille-diverse-inter-region-path-setup-02.txt
    draft-stroeder-mailboxrelatedobject-00.xml
    draft-reschke-http-jfv-17.xml
    draft-momoka-httpbis-settings-enable-websockets-00.xml
    draft-3gpp-collaboration-01.txt
    draft-zzhang-rift-sr-03.txt.p7s
)

rm -rf fixtures/data/rfc-archive fixtures/data/id-archive fixtures/expected
mkdir -p fixtures/data/rfc-archive fixtures/data/id-archive fixtures/expected/chars
for f in "${rfc_files[@]}"; do cp "data/rfc-archive/$f" fixtures/data/rfc-archive/; done
for f in "${id_files[@]}"; do cp "data/id-archive/$f" fixtures/data/id-archive/; done

cargo run -q --release -p rfc-noto-fonts --example make_fixture_fonts -- \
    data/noto-sans base-ranges.txt fixtures/data fixtures/font-test-chars.txt
cp data/noto-sans/NotoEmoji/OFL.txt fixtures/data/noto-sans/OFL.txt

scan_out="$(mktemp -d)"
trap 'rm -rf "$scan_out"' EXIT
cargo run -q --release -p scan-chars -- --data fixtures/data --out "$scan_out" > /dev/null
cp "$scan_out/files.jsonl" fixtures/expected/chars/files.jsonl

du -sh fixtures
