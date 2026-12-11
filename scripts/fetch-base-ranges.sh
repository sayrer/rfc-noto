#!/usr/bin/env bash
# Refresh base-ranges.txt: the Unicode ranges the IETF-hosted base Noto Sans serves.
# RFC HTML loads that font with `@import url('https://static.ietf.org/fonts/noto-sans/import.css')`;
# its @font-face rules each carry a unicode-range. A character outside all of them is not
# rendered by the base font, so inline-fonts has to supply it.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
url="${1:-https://static.ietf.org/fonts/noto-sans/import.css}"
out="$root/base-ranges.txt"

css="$(curl -fsS "$url")"
ranges="$(printf '%s\n' "$css" \
    | grep -o 'unicode-range:[^;]*' \
    | sed 's/unicode-range://' \
    | tr ',' '\n' \
    | tr -d ' \t' \
    | grep -E '^U\+[0-9A-Fa-f]+(-[0-9A-Fa-f]+)?$' \
    | sort -u)"

if [ -z "$ranges" ]; then
    echo "error: no unicode-range found in $url" >&2
    exit 1
fi

{
    echo "# Unicode ranges served by the IETF-hosted base Noto Sans."
    echo "# Source: $url"
    echo "# Regenerate with scripts/fetch-base-ranges.sh; do not edit by hand."
    printf '%s\n' "$ranges"
} > "$out"

echo "$out: $(printf '%s\n' "$ranges" | wc -l | tr -d ' ') ranges"
