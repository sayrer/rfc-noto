#!/usr/bin/env bash
# Mirror the IETF Internet-Draft archive (every revision of every I-D, all formats:
# .txt, .xml, .html, .pdf, .p7s signatures, ...) into data/id-archive (or $1).
# The full archive is ~22 GB and ~420k files. Re-running is incremental, so pointing $1 at
# an existing mirror (e.g. ~/ietf/id-archive) only fetches what is new.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
dest="${1:-$root/data/id-archive}"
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
"$rsync" -az --partial --info=progress2 rsync.ietf.org::id-archive/ "$dest/"

drafts=$(find "$dest" -maxdepth 1 -name 'draft-*' | wc -l | tr -d ' ')
echo "$dest: $drafts draft files"
