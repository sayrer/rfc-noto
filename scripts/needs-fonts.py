#!/usr/bin/env python3
"""List the RFCs and Internet-Draft revisions that need mini fonts.

Reads the manifest that `cargo run --release -p rfc-noto-fonts` writes
(data/mini-fonts/manifest.jsonl) and prints one row per document revision, sorted by the
number of characters that need a font. A revision is in the manifest if its XML or HTML has
a character the IETF-hosted Noto Sans does not serve.

    scripts/needs-fonts.py                   # every revision of every draft, and every RFC
    scripts/needs-fonts.py --latest          # only the newest listed revision of each draft
    scripts/needs-fonts.py --source rfc --limit 20
    scripts/needs-fonts.py --tsv > needs-fonts.tsv
"""

import argparse
import json
import sys
from pathlib import Path

DEFAULT_MANIFEST = (
    Path(__file__).resolve().parent.parent / "data" / "mini-fonts" / "manifest.jsonl"
)

HEADERS = ("chars", "no font", "bytes", "type", "document", "rev", "families")
RIGHT_ALIGNED = (True, True, True, False, False, False, False)


def read_rows(manifest, source):
    rows = []
    with open(manifest, encoding="utf-8") as lines:
        for line in lines:
            record = json.loads(line)
            if source != "all" and record["source"] != source:
                continue
            fonts = record["fonts"]
            rows.append(
                {
                    "doc": record["doc"],
                    "rev": record.get("rev", ""),
                    "source": record["source"],
                    "chars": sum(font["characters"] for font in fonts),
                    "uncovered": len(record.get("uncovered", [])),
                    "bytes": sum(font["bytes"] for font in fonts),
                    "families": [font["family"] for font in fonts],
                }
            )
    return rows


def latest_only(rows):
    """Keep each document's highest revision among those that need fonts."""
    latest = {}
    for row in rows:
        kept = latest.get(row["doc"])
        if kept is None or row["rev"] > kept["rev"]:
            latest[row["doc"]] = row
    return list(latest.values())


def cells(row, grouped):
    number = "{:,}" if grouped else "{}"
    return (
        number.format(row["chars"]),
        number.format(row["uncovered"]) if row["uncovered"] else "",
        number.format(row["bytes"]),
        row["source"],
        row["doc"],
        row["rev"],
        " ".join(row["families"]),
    )


def print_tsv(rows, out):
    print("\t".join(HEADERS), file=out)
    for row in rows:
        print("\t".join(cells(row, grouped=False)), file=out)


def print_table(rows, total, out):
    table = [cells(row, grouped=True) for row in rows]
    widths = [max(len(r[i]) for r in [HEADERS, *table]) for i in range(len(HEADERS))]

    def line(row):
        parts = [
            cell.rjust(width) if right else cell.ljust(width)
            for cell, width, right in zip(row, widths, RIGHT_ALIGNED)
        ]
        return "  ".join(parts).rstrip()

    print(line(HEADERS), file=out)
    print("  ".join("-" * width for width in widths), file=out)
    for row in table:
        print(line(row), file=out)
    shown = f" (showing {len(rows):,})" if len(rows) < total else ""
    print(f"\n{total:,} document revisions need fonts{shown}", file=out)


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument(
        "--manifest",
        type=Path,
        default=DEFAULT_MANIFEST,
        help="manifest.jsonl from rfc-noto-fonts",
    )
    parser.add_argument(
        "--source", choices=("all", "rfc", "id"), default="all", help="RFCs, drafts, or both"
    )
    parser.add_argument(
        "--latest", action="store_true", help="only the newest listed revision of each draft"
    )
    parser.add_argument("--limit", type=int, help="print only the first N rows")
    parser.add_argument("--tsv", action="store_true", help="tab-separated, no totals line")
    args = parser.parse_args()

    if not args.manifest.is_file():
        sys.exit(
            f"{args.manifest} not found; run `cargo run --release -p rfc-noto-fonts` first"
        )

    rows = read_rows(args.manifest, args.source)
    if args.latest:
        rows = latest_only(rows)
    rows.sort(key=lambda r: (-r["chars"], r["doc"], r["rev"]))
    total = len(rows)
    if args.limit is not None:
        rows = rows[: args.limit]

    try:
        if args.tsv:
            print_tsv(rows, sys.stdout)
        else:
            print_table(rows, total, sys.stdout)
    except BrokenPipeError:
        # `| head` closed the pipe; that is not an error.
        sys.stderr.close()


if __name__ == "__main__":
    main()
