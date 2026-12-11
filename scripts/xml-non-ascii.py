#!/usr/bin/env python3
"""List the RFC and Internet-Draft XML files that contain non-ASCII characters.

Reads the scan that `cargo run --release -p scan-chars` writes (data/chars/files.jsonl)
and prints two tables with one row per XML file, each sorted by character count:

- letters: characters of any script (Unicode categories L and M, so combining marks count);
- symbols: everything else, such as box drawing, arrows, punctuation, spaces and digits.

A file with both kinds is in both tables. Character references (`&#x5B57;`, `&eacute;`)
count as the characters they stand for, as in the scan.

    scripts/xml-non-ascii.py                 # every revision of every draft, and every RFC
    scripts/xml-non-ascii.py --latest        # only the newest XML revision of each draft
    scripts/xml-non-ascii.py --source rfc --limit 20
"""

import argparse
import json
import sys
import unicodedata
from pathlib import Path

DEFAULT_SCAN = Path(__file__).resolve().parent.parent / "data" / "chars" / "files.jsonl"

# rfc-index.xml is the RFC Editor's metadata index, not a document.
NOT_DOCUMENTS = {"rfc-index"}


def is_letter(codepoint):
    """`codepoint` is the scan's `U+00E9` form."""
    return unicodedata.category(chr(int(codepoint[2:], 16)))[0] in "LM"


def read_rows(scan, source):
    rows = []
    with open(scan, encoding="utf-8") as lines:
        for line in lines:
            record = json.loads(line)
            if record["format"] != "xml" or record["doc"] in NOT_DOCUMENTS:
                continue
            if source != "all" and record["source"] != source:
                continue
            letters = [count for cp, count in record["chars"] if is_letter(cp)]
            symbols = [count for cp, count in record["chars"] if not is_letter(cp)]
            rows.append(
                {
                    "doc": record["doc"],
                    "rev": record.get("rev", ""),
                    "source": record["source"],
                    "letters": (sum(letters), len(letters)),
                    "symbols": (sum(symbols), len(symbols)),
                }
            )
    return rows


def latest_only(rows):
    """Keep each document's highest revision among those with non-ASCII XML."""
    latest = {}
    for row in rows:
        kept = latest.get(row["doc"])
        if kept is None or row["rev"] > kept["rev"]:
            latest[row["doc"]] = row
    return list(latest.values())


def print_table(kind, rows, limit, out):
    """The files that have `kind` characters ("letters" or "symbols"), most first."""
    rows = [r for r in rows if r[kind][0]]
    rows.sort(key=lambda r: (-r[kind][0], r["doc"], r["rev"]))
    total = len(rows)
    if limit is not None:
        rows = rows[:limit]

    headers = (kind, "distinct", "type", "document", "rev")
    cells = [
        (f"{r[kind][0]:,}", f"{r[kind][1]:,}", r["source"], r["doc"], r["rev"]) for r in rows
    ]
    widths = [max(len(row[i]) for row in [headers, *cells]) for i in range(len(headers))]
    right_aligned = (True, True, False, False, False)

    def line(row):
        parts = [
            cell.rjust(width) if right else cell.ljust(width)
            for cell, width, right in zip(row, widths, right_aligned)
        ]
        return "  ".join(parts).rstrip()

    print(line(headers), file=out)
    print("  ".join("-" * width for width in widths), file=out)
    for row in cells:
        print(line(row), file=out)
    shown = f" (showing {len(rows):,})" if len(rows) < total else ""
    print(f"\n{total:,} XML files with non-ASCII {kind}{shown}", file=out)


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument(
        "--scan", type=Path, default=DEFAULT_SCAN, help="files.jsonl from scan-chars"
    )
    parser.add_argument(
        "--source", choices=("all", "rfc", "id"), default="all", help="RFCs, drafts, or both"
    )
    parser.add_argument(
        "--latest", action="store_true", help="only the newest XML revision of each draft"
    )
    parser.add_argument("--limit", type=int, help="print only the first N rows of each table")
    args = parser.parse_args()

    if not args.scan.is_file():
        sys.exit(f"{args.scan} not found; run `cargo run --release -p scan-chars` first")

    rows = read_rows(args.scan, args.source)
    if args.latest:
        rows = latest_only(rows)

    try:
        print_table("letters", rows, args.limit, sys.stdout)
        print(file=sys.stdout)
        print_table("symbols", rows, args.limit, sys.stdout)
    except BrokenPipeError:
        # `| head` closed the pipe; that is not an error.
        sys.stderr.close()


if __name__ == "__main__":
    main()
