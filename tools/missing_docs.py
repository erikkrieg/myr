r"""Compare two Cargo JSON logs for new missing_docs diagnostics.

Use the same toolchain and feature set on each revision, changing the output file.
Set OUT to a directory outside the checkout. Keep both logs local.

    RUSTDOCFLAGS="-Wmissing-docs" cargo doc --locked --workspace --lib \
        --all-features --no-deps --message-format=json > "$OUT/before.jsonl"
    python3 -B tools/missing_docs.py "$OUT/before.jsonl" "$OUT/after.jsonl"

Exit 1 lists additions, 2 means invalid input. Review moves and renames manually.
Identical first lines in one file share a count. Review API changes separately.
"""

import argparse
from collections import Counter
import json
from pathlib import Path


def inventory(path):
    items = Counter()
    finished = False
    with path.open(encoding="utf-8") as stream:
        for line in stream:
            record = json.loads(line)
            if finished:
                raise ValueError(f"{path}: expected a single Cargo invocation")
            if record["reason"] == "build-finished":
                if not record["success"]:
                    raise ValueError(f"{path}: Cargo failed")
                finished = True
                continue
            if record["reason"] != "compiler-message":
                continue
            message = record["message"]
            if (message.get("code") or {}).get("code") != "missing_docs":
                continue
            span = next((s for s in message["spans"] if s["is_primary"]), None)
            if not span or not span["text"]:
                raise ValueError(f"{path}: missing_docs diagnostic without source")
            # Checkout paths and line numbers change even when the declaration stays put.
            source = span["file_name"].replace("\\", "/").rsplit("/src/", 1)[-1]
            source = source.removeprefix("src/")
            header = next(
                (row["text"] for row in span["text"] if not row["text"].lstrip().startswith("#[")),
                span["text"][0]["text"],
            )
            header = " ".join(header.partition("{")[0].split())
            items[record["target"]["name"], source, message["message"], header] += 1
    if not finished:
        raise ValueError(f"{path}: missing Cargo build-finished record")
    return items


def main():
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    args = parser.parse_args()
    try:
        before = inventory(args.baseline)
        after = inventory(args.candidate)
    except (OSError, ValueError, KeyError, TypeError) as error:
        parser.error(str(error))
    added = after - before
    for (target, source, kind, header), count in sorted(added.items()):
        print(f"+{count} {target}/{source}: {kind}: {header}")
    print(
        f"missing_docs: {sum(before.values())} baseline, "
        f"{sum(after.values())} candidate, {sum(added.values())} new"
    )
    return int(bool(added))


if __name__ == "__main__":
    raise SystemExit(main())
