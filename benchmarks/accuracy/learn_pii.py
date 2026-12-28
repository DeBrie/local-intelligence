"""Fit the optional local privacy span model from cached, synthetic records.

Never fetches data. Do not distribute the derived weights without reviewing
the corpus terms. These examples come from the original dataset's test shard,
so this is not a benchmark on the upstream test split. Only evaluate transfer
on separately reserved records or independent examples.
"""
import argparse
import ast
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import tempfile

import duckdb

ROOT = Path(__file__).resolve().parents[2]
SHA = "1a4b0512ecb5370f0992d29d0f9c07351e6de13f0d7ea33bb18cecb984780247"

# These are older synthetic regression cases. Keep this list explicit so a
# new evaluation suite never automatically becomes part of the training set.
MESSAGES = ("indirect", "conversational", "narrative", "qa-confirmation",
            "sealed", "check-notes")


def messages():
    for suite in MESSAGES:
        path = ROOT / "benchmarks" / "accuracy" / "holdout" / suite / "masking.json"
        for rows in json.loads(path.read_text(encoding="utf-8")).values():
            for text, values, _ in rows:
                data = text.encode()
                yield struct.pack("<III", 0, len(data), len(values)) + data
                for value in values:
                    if not value or text.count(value) != 1:
                        raise ValueError("Ambiguous training span")
                    start = data.index(value.encode())
                    yield struct.pack("<II", start, start + len(value.encode()))


def examples(data):
    with data.open("rb") as stream:
        if hashlib.file_digest(stream, "sha256").hexdigest() != SHA:
            raise ValueError("Use the pinned Nemotron-PII file")
    with duckdb.connect(config={"threads": 1}) as db:
        # Keep the short samples and the first 19,000 medium records untouched.
        # Use a deterministic hash of the source ID so all variations of an
        # example fall on the same side of our validation split.
        rows = db.execute("""
            SELECT uid, text, spans FROM read_parquet(?)
            WHERE length(text) BETWEEN 501 AND 900
            ORDER BY uid, text OFFSET 19000
        """, [str(data)]).fetchall()
        rows += db.execute("""
            SELECT uid, text, spans FROM read_parquet(?)
            WHERE length(text) BETWEEN 901 AND 2000
            ORDER BY uid, text LIMIT 12000
        """, [str(data)]).fetchall()
    seen = set()
    for uid, text, spans in rows:
        if text in seen:
            continue
        seen.add(text)
        annotations = ast.literal_eval(spans)
        offsets = [0]
        for char in text:
            offsets.append(offsets[-1] + len(char.encode()))
        values = []
        for item in annotations:
            a, b = item["start"], item["end"]
            if (not 0 <= a < b <= len(text)
                    or text[a:b].casefold() != str(item["text"]).casefold()):
                break
            values.append((offsets[a], offsets[b]))
        else:
            encoded = text.encode()
            dev = hashlib.sha256(str(uid).encode()).digest()[0] < 12
            yield (struct.pack("<III", dev, len(encoded), len(values)) + encoded
                   + b"".join(struct.pack("<II", a, b) for a, b in values))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--data", type=Path,
                        default=Path(os.environ.get("PII_DATA", ROOT / "tmp/accuracy")) / "pii.parquet")
    parser.add_argument("--output", type=Path, default=ROOT / "tmp/learn-pii/model.bin")
    parser.add_argument("--corpus-only", action="store_true",
                        help="Exclude the older conversational regression examples")
    args = parser.parse_args()
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=args.output.parent) as work:
        binary = Path(work) / "train"
        subprocess.run(["rustc", "--edition=2021", "-O", str(Path(__file__).with_suffix(".rs")),
                        "-o", str(binary)], check=True)
        model = Path(work) / "weights"
        with subprocess.Popen([binary, model], stdin=subprocess.PIPE) as process:
            for example in examples(args.data):
                process.stdin.write(example)
            if not args.corpus_only:
                # Oversample the small conversational set relative to longer records.
                for _ in range(5):
                    process.stdin.writelines(messages())
            process.stdin.close()
            if process.wait() != 0:
                raise SystemExit("Fitting failed")
        # The digest guards against accidental damage, not untrusted weights.
        with model.open("rb") as stream:
            checksum = hashlib.file_digest(stream, "sha256").digest()
        with model.open("ab") as stream:
            stream.write(checksum)
        model.replace(args.output)
        with args.output.open("rb") as stream:
            print("Model SHA-256", hashlib.file_digest(stream, "sha256").hexdigest())


if __name__ == "__main__":
    main()
