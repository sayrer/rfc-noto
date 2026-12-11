#!/usr/bin/env bash
# Download everything into data/: ./download.sh
# Or just some of it:            ./download.sh rfcs fonts
# Targets: rfcs, drafts, fonts. Each fetch is incremental, so re-running updates in place.
set -euo pipefail

scripts="$(cd "$(dirname "$0")" && pwd)/scripts"

if [ $# -eq 0 ]; then
    set -- rfcs drafts fonts
fi

for target in "$@"; do
    case "$target" in
        rfcs)   script=fetch-rfcs.sh ;;
        drafts) script=fetch-drafts.sh ;;
        fonts)  script=fetch-noto-sans.sh ;;
        *)
            echo "error: unknown target '$target' (expected rfcs, drafts, or fonts)" >&2
            exit 1
            ;;
    esac
    echo "==> $target ($script)"
    "$scripts/$script"
done
