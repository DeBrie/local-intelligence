"""Measure public SDK predictions against pinned held-out labels."""
import argparse
import ast
import collections
import contextlib
import csv
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / "tmp/accuracy"
MODELS = {
    "minilm": Path(os.environ.get("LI_MINILM", ROOT / "dist/parity/language/minilm")),
    "ms-marco": Path(os.environ.get("LI_RERANKER", ROOT / "dist/parity/language/ms-marco")),
}
DRIVER = Path(os.environ.get("PARITY", ROOT / "rust/target/debug/examples/parity"))


@contextlib.contextmanager
def sdk(threads=2):
    with subprocess.Popen([DRIVER], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          text=True, encoding="utf-8") as process:
        def call(**request):
            print(json.dumps(request | {"intraOpNumThreads": threads, "acceleration": "cpu"}),
                  file=process.stdin, flush=True)
            response = process.stdout.readline()
            if not response:
                raise RuntimeError(f"SDK failed at {request['op']}")
            return json.loads(response)

        yield call
        process.stdin.close()
        if process.wait():
            raise RuntimeError("SDK exited with an error")


def index(db, call, database, prefix_only):
    docs = db.execute("SELECT _id, title, text FROM read_parquet(?) ORDER BY _id",
                      [str(DATA / "corpus.parquet")]).fetchall()
    if len(docs) != 5183:
        raise ValueError("Unexpected SciFact corpus size")
    for i, (doc, title, text) in enumerate(docs, 1):
        call(op="rag.index", databasePath=str(database), id=doc, text=f"{title}\n{text}",
             chunkSize=240, hybrid={"modelPath": str(MODELS["minilm"])})
        if i % 100 == 0:
            print(f"Indexed {i} / {len(docs)}", file=sys.stderr)
        if i == 1024:
            yield i
            if prefix_only:
                return
    yield len(docs)


# Only map labels with substantially matching definitions and boundaries.
PII_LABELS = {
    "age": "age", "email": "email_address", "phone_number": "phone_number",
    "ssn": "us_ssn", "password": "password", "credit_debit_card": "credit_card",
    "ipv4": "ip_address", "ipv6": "ip_address", "mac_address": "mac_address",
    "url": "url", "coordinate": "coordinate", "license_plate": "us_license_plate",
}
PII_ROOT = Path(os.environ.get("LI_MODEL_ROOT", ROOT / "dist/benchmarks"))


def units(text):
    return len(text.encode("utf-16-le")) // 2


def pii_counts(text, spans, entities):
    """Count exact typed spans, plus class-independent masking of annotated units."""
    gold = collections.Counter()
    predicted = collections.Counter()
    sensitive, masked = set(), set()
    for span in spans:
        start, end = span["start"], span["end"]
        if not (0 <= start < end <= len(text)
                and text[start:end].casefold() == str(span["text"]).casefold()):
            raise ValueError("Invalid annotation offsets")
        left, right = units(text[:start]), units(text[:end])
        sensitive.update(range(left, right))
        if span["label"] in PII_LABELS:
            gold[PII_LABELS[span["label"]], left, right] += 1
    for entity in entities:
        left, right = entity["startIndex"], entity["endIndex"]
        if not 0 <= left < right <= units(text):
            raise ValueError("Invalid SDK offsets")
        masked.update(range(left, right))
        if entity["type"] in PII_LABELS.values():
            predicted[entity["type"], left, right] += 1
    counts = collections.Counter()
    for name, spans in [("tp", predicted & gold), ("fp", predicted - gold),
                        ("fn", gold - predicted)]:
        for (label, _, _), count in spans.items():
            counts[label, name] += count
    return counts, len(sensitive), len(masked), len(masked & sensitive)


def rates(tp, fp, fn):
    def ratio(a, b):
        return round(a / b, 6) if b else None

    return dict(tp=tp, fp=fp, fn=fn, precision=ratio(tp, tp + fp),
                recall=ratio(tp, tp + fn), f1=ratio(2 * tp, 2 * tp + fp + fn))


def pii(db, call, *, offset=0):
    rows = db.execute("""
        SELECT text, spans FROM read_parquet(?) WHERE length(text) <= 500
        ORDER BY uid, text LIMIT 1000 OFFSET ?
    """, [str(DATA / "pii.parquet"), offset]).fetchall()
    if len(rows) != 1000:
        raise ValueError("Unexpected Nemotron sample size")
    total = collections.Counter()
    sensitive = masked = covered = annotations = 0
    for i, (text, raw) in enumerate(rows, 1):
        spans = ast.literal_eval(raw)
        predictions = call(op="pii", text=text, modelRoot=str(PII_ROOT), minConfidence=0.5)
        counts, expected, actual, overlap = pii_counts(text, spans, predictions)
        total.update(counts)
        annotations += len(spans)
        sensitive += expected
        masked += actual
        covered += overlap
        if i % 100 == 0:
            print(f"Evaluated {i} / 1000", file=sys.stderr)
    by_type = {label: rates(total[label, "tp"], total[label, "fp"], total[label, "fn"])
               for label in sorted(set(PII_LABELS.values()))}
    return {
        "documents": len(rows), "annotations": annotations,
        "exact_mapped_micro": rates(*(sum(c[k] for c in by_type.values())
                                      for k in ("tp", "fp", "fn"))),
        "exact_by_type": by_type,
        "all_types_utf16_micro": rates(covered, masked - covered, sensitive - covered),
    }


def relevance(db):
    questions = dict(db.execute("SELECT _id, text FROM read_parquet(?)",
                                [str(DATA / "queries.parquet")]).fetchall())
    qrels = collections.defaultdict(set)
    with (DATA / "test.tsv").open(newline="", encoding="utf-8") as file:
        for row in csv.DictReader(file, delimiter="\t"):
            if int(row["score"]) > 0:
                qrels[row["query-id"]].add(row["corpus-id"])
    if len(qrels) != 300 or sum(map(len, qrels.values())) != 339:
        raise ValueError("Unexpected SciFact test split")
    return [(questions[q], qrels[q]) for q in sorted(qrels)]


def score(hits, relevant):
    """Rank the returned passages. Repeated doc IDs cannot earn recall twice."""
    if not relevant:
        return {"absent": 1, "abstained_absent": int(not hits)}
    first = next((i for i, doc in enumerate(hits, 1) if doc in relevant), None)
    return {
        "present": 1, "abstained_present": int(not hits),
        "recall_at_1": len(set(hits[:1]) & relevant) / len(relevant),
        "recall_at_5": len(set(hits[:5]) & relevant) / len(relevant),
        "hit_at_5": int(first is not None), "mrr_at_5": 1 / first if first else 0,
    }


def summarize(counts):
    return {
        "present": counts["present"], "absent": counts["absent"],
        "abstained_present": counts["abstained_present"],
        "abstained_absent": counts["abstained_absent"],
        **{key: round(counts[key] / counts["present"], 6)
           for key in ("recall_at_1", "recall_at_5", "hit_at_5", "mrr_at_5")},
    }


def retrieve(db, call, database, size):
    ids = {doc for doc, in db.execute(
        "SELECT _id FROM read_parquet(?) ORDER BY _id LIMIT ?",
        [str(DATA / "corpus.parquet"), size]).fetchall()}
    model = {"modelPath": str(MODELS["minilm"])}
    modes = {
        "lexical": {}, "hybrid": {"hybrid": model},
        "cross_encoder": {"hybrid": model | {"rerankerPath": str(MODELS["ms-marco"])}},
    }
    totals = {name: collections.Counter() for name in modes}
    for i, (question, labels) in enumerate(relevance(db), 1):
        for name, options in modes.items():
            answer = call(op="rag.answer", question=question, limit=5,
                          databasePath=str(database), **options)
            sources = answer["sources"]
            hits = [s["id"] for s in sources]
            if (len(hits) > 5 or not set(hits) <= ids
                    or answer["status"] != ("ok" if hits else "no_match")
                    or any(("rerankScore" in s) != (name == "cross_encoder") for s in sources)):
                raise ValueError("Unexpected retrieval response")
            totals[name].update(score(hits, labels & ids))
        if i % 25 == 0:
            print(f"Evaluated {i} / 300", file=sys.stderr)
    if any(v["present"] != {1024: 91, 5183: 300}[size] for v in totals.values()):
        raise ValueError("Unexpected count of queries with indexed labels")
    return {"documents": len(ids), "queries": 300,
            "modes": {name: summarize(counts) for name, counts in totals.items()}}


def assets(suite):
    hf = "https://huggingface.co"
    if suite == "pii":
        yield DATA / "pii.parquet", (
            f"{hf}/datasets/nvidia/Nemotron-PII/resolve/b70ffaf5ff39e079776134c5bf4381f00a9fd1ed/"
            "data/test-00000-of-00001.parquet"
        ), "1a4b0512ecb5370f0992d29d0f9c07351e6de13f0d7ea33bb18cecb984780247"
        for line in (ROOT / "sdks/models/bert.sha256").read_text().splitlines():
            checksum, relative = line.split()
            if relative.startswith("bert-small-pii/"):
                yield PII_ROOT / relative, f"https://cdn.localintelligence.dev/models/{relative}", checksum
        return

    scifact = f"{hf}/datasets/BeIR/scifact/resolve/b3b5335604bf5ee3c4447671af975ea25143d4f5"
    for name, digest in [
        ("corpus", "243324b35f03d82bd6d98a5f575966876e86cad7ce16e5333a35b1b793dc4f45"),
        ("queries", "1c37956c5dc8b810b60302323c24d1a9e79e26411ba8f5ad9d0888642e2a9034"),
    ]:
        yield DATA / f"{name}.parquet", f"{scifact}/{name}/{name}-00000-of-00001.parquet", digest
    yield DATA / "test.tsv", (
        f"{hf}/datasets/BeIR/scifact-qrels/resolve/2938d17dc3b09882fdb8c12bbbe2e2dc0e75a029/test.tsv"
    ), "0864bb985e0ca2367ba217977e72004d549054b2b06666ed9d4825ac7c21284c"
    for name, model, digest in [
        ("minilm", "all-MiniLM-L6-v2/resolve/751bff37182d3f1213fa05d7196b954e230abad9",
         "afdb6f1a0e45b715d0bb9b11772f032c399babd23bfc31fed1c170afc848bdb1"),
        ("ms-marco", "ms-marco-MiniLM-L-6-v2/resolve/a09144355adeed5f58c8ed011d209bf8ee5a1fec",
         "e9d8ebf845c413e981c175bfe49a3bfa9b3dcce2a3ba54875ee5df5a58639fbe"),
    ]:
        base = f"{hf}/Xenova/{model}"
        yield MODELS[name] / "model_quantized.onnx", f"{base}/onnx/model_quantized.onnx", digest
        yield MODELS[name] / "vocab.txt", f"{base}/vocab.txt", (
            "07eced375cec144d27c900241f3e339478dec958f92fddbc551f295c992038a3"
        )


def verify(path, expected):
    with path.open("rb") as stream:
        if hashlib.file_digest(stream, "sha256").hexdigest() != expected:
            raise ValueError(f"Checksum mismatch for {path}")


def prepare(suite, download):
    for path, url, expected in assets(suite):
        if not path.exists() and download:
            path.parent.mkdir(parents=True, exist_ok=True)
            with tempfile.TemporaryDirectory(dir=path.parent) as temp:
                staged = Path(temp) / path.name
                subprocess.run(["curl", "-fsSL", "--retry", "2", "--max-time", "300",
                                "-o", str(staged), url], check=True)
                verify(staged, expected)
                staged.replace(path)
        else:
            verify(path, expected)


def run(suite):
    import duckdb

    results = {}
    with duckdb.connect(config={"threads": 1}) as db:
        if suite in ("pii", "all"):
            with sdk(1) as call:
                results["nemotron_pii"] = pii(db, call)
        if suite != "pii":
            with tempfile.TemporaryDirectory(dir=DATA) as temp, sdk(2) as call:
                database = Path(temp) / "scifact.sqlite"
                for size in index(db, call, database, suite == "prefix"):
                    with sdk(1 if size == 1024 else 2) as query:
                        results[f"scifact_{size}"] = retrieve(db, query, database, size)
    return results


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["fetch", "verify", "run"])
    parser.add_argument("--suite", choices=["all", "pii", "retrieval", "prefix"], default="all")
    args = parser.parse_args()
    for suite in (["retrieval", "pii"] if args.suite == "all" else [args.suite]):
        prepare(suite, args.action == "fetch")
    if args.action == "run":
        print(json.dumps(run(args.suite), indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
