#!/usr/bin/env bash
# Fetch every Noto Sans font face into data/noto-sans (or $1), one directory per family,
# plus two families Noto Sans has no counterpart for:
#   NotoSans*/        unhinted static TTFs from notofonts/notofonts.github.io (all script families)
#   NotoSerifTangut/  likewise; Tangut exists only as a Serif family
#   NotoSansCJK/      static OTFs for jp, kr, sc, tc, hk from notofonts/noto-cjk (7 weights each)
#   NotoSansMonoCJK/  Regular and Bold for the same five regions
#   NotoEmoji/        the monochrome emoji font from google/fonts (one variable-weight file)
# SOURCES.txt records the commit each repo was fetched at.
# Pin a commit or branch with NOTO_REF / NOTO_CJK_REF / GOOGLE_FONTS_REF (default: main).
# Only the needed blobs are downloaded (shallow, blobless, sparse clones).
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
dest="${1:-$root/data/noto-sans}"
noto_ref="${NOTO_REF:-main}"
cjk_ref="${NOTO_CJK_REF:-main}"
google_ref="${GOOGLE_FONTS_REF:-main}"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# sparse_fetch <url> <ref> <dir> <pattern>... : check out only files matching the patterns.
sparse_fetch() {
    local url="$1" ref="$2" dir="$3"
    shift 3
    git init -q "$dir"
    git -C "$dir" remote add origin "$url"
    git -C "$dir" sparse-checkout set --no-cone "$@"
    git -C "$dir" fetch -q --depth 1 --filter=blob:none origin "$ref"
    git -C "$dir" checkout -q FETCH_HEAD
}

echo "fetching notofonts/notofonts.github.io ($noto_ref)..."
sparse_fetch https://github.com/notofonts/notofonts.github.io.git "$noto_ref" "$work/noto" \
    '/fonts/NotoSans*/unhinted/ttf/*.ttf' '/fonts/NotoSerifTangut/unhinted/ttf/*.ttf'
echo "fetching notofonts/noto-cjk ($cjk_ref)..."
sparse_fetch https://github.com/notofonts/noto-cjk.git "$cjk_ref" "$work/cjk" \
    '/Sans/OTF/*/*.otf' '/Sans/Mono/*.otf' '/Sans/LICENSE'
echo "fetching google/fonts ($google_ref)..."
sparse_fetch https://github.com/google/fonts.git "$google_ref" "$work/google" \
    '/ofl/notoemoji/*.ttf' '/ofl/notoemoji/OFL.txt'

# Build the new tree beside the old one, then swap, so a failed run leaves the old copy intact.
stage="$dest.new"
rm -rf "$stage"
mkdir -p "$stage"

for fam in "$work"/noto/fonts/*/; do
    name="$(basename "$fam")"
    ttfs=("$fam"unhinted/ttf/*.ttf)
    if [ ! -e "${ttfs[0]}" ]; then
        echo "warning: $name has no unhinted static TTFs; skipped" >&2
        continue
    fi
    mkdir "$stage/$name"
    cp "${ttfs[@]}" "$stage/$name/"
done

mkdir "$stage/NotoSansCJK" "$stage/NotoSansMonoCJK"
cp "$work"/cjk/Sans/OTF/*/*.otf "$work/cjk/Sans/LICENSE" "$stage/NotoSansCJK/"
cp "$work"/cjk/Sans/Mono/*.otf "$work/cjk/Sans/LICENSE" "$stage/NotoSansMonoCJK/"

mkdir "$stage/NotoEmoji"
cp "$work"/google/ofl/notoemoji/*.ttf "$work/google/ofl/notoemoji/OFL.txt" "$stage/NotoEmoji/"

# A placeholder (e.g. an LFS pointer) instead of a font would break rendering silently.
for f in "$stage"/NotoSansCJK/*.otf "$stage"/NotoSansMonoCJK/*.otf; do
    if [ "$(head -c 4 "$f")" != "OTTO" ]; then
        echo "error: $f is not an OpenType/CFF font" >&2
        exit 1
    fi
done

{
    echo "notofonts/notofonts.github.io $(git -C "$work/noto" rev-parse HEAD)"
    echo "notofonts/noto-cjk $(git -C "$work/cjk" rev-parse HEAD)"
    echo "google/fonts $(git -C "$work/google" rev-parse HEAD)"
} > "$stage/SOURCES.txt"

rm -rf "$dest"
mv "$stage" "$dest"

families=$(find "$dest" -mindepth 1 -maxdepth 1 -type d | wc -l | tr -d ' ')
ttf=$(find "$dest" -name '*.ttf' | wc -l | tr -d ' ')
otf=$(find "$dest" -name '*.otf' | wc -l | tr -d ' ')
echo "$dest: $families families, $ttf TTF + $otf OTF faces"
cat "$dest/SOURCES.txt"
