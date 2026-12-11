#!/usr/bin/env bash
# Mirror the RFC series from the RFC Editor into data/rfc-archive (or $1):
#   rfcN.xml   - every RFC published in XML (RFC 8650 onward; none exist earlier)
#   rfcN.html  - every RFC
#   rfc-index.xml - the RFC Editor's metadata index (titles, authors, status, obsoletes/updates)
# Re-running is incremental. Local files the filter does not match are left alone.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
dest="${1:-$root/data/rfc-archive}"
rsync="${RSYNC:-rsync}"

# macOS ships openrsync, which lacks --info; require GNU rsync 3.x (brew install rsync).
# Capture first: under pipefail, `rsync --version | head -1` fails when head closes the pipe.
version="$("$rsync" --version 2>&1 || true)"
version="${version%%$'\n'*}"
if ! [[ "$version" =~ ^rsync\ +version\ 3 ]]; then
    echo "error: need GNU rsync 3.x (got: $version)" >&2
    echo "       brew install rsync && hash -r, or set RSYNC=/path/to/rsync" >&2
    exit 1
fi

mkdir -p "$dest"
"$rsync" -az --partial --info=progress2 \
    --include='rfc*.xml' --include='rfc*.html' --exclude='*' \
    rsync.rfc-editor.org::rfcs/ "$dest/"

xml=$(find "$dest" -maxdepth 1 -name 'rfc[0-9]*.xml' | wc -l | tr -d ' ')
html=$(find "$dest" -maxdepth 1 -name 'rfc[0-9]*.html' | wc -l | tr -d ' ')
echo "$dest: $html HTML, $xml XML RFCs"
