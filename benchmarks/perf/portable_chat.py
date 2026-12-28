"""Measure complete greedy requests on the host. Uses only local model files."""
import argparse
import hashlib
import json
from pathlib import Path
import platform
import re
import statistics
import time

from local_intelligence_sdk import execute

CASES = [
    ("What is the capital of France?", "paris"),
    ("Which planet is known as the Red Planet?", "mars"),
    ("How many minutes are in two hours? Answer in digits.", "120"),
    ("What is the opposite of cold? Answer in one word.", "hot"),
    ("What is the chemical symbol of gold?", "au"),
    ("What is 17 plus 25? Answer in digits.", "42"),
    ("Translate 'good morning' to Spanish.", "buenos días"),
    ("What is the capital of Japan?", "tokyo"),
    ("A red pen costs £12. A blue pen costs £9. How much is the blue pen?", "9"),
    ("On which continent is Egypt located?", "africa"),
    ("Which is larger, 3 or 11? Answer in digits.", "11"),
    ("My ticket says seat C14. What is my seat?", "c14"),
]


def measure(folder):
    def ask(prompt):
        request = dict(op="chat.completion", modelPath=str(folder), intraOpNumThreads=2,
                       messages=[dict(role="user", content=prompt)], maxTokens=24)
        start = time.perf_counter()
        response = json.loads(execute(json.dumps(request)))
        ms = round((time.perf_counter() - start) * 1000, 2)
        return dict(text=response["text"], completionTokens=response["usage"]["completion_tokens"], ms=ms)

    with (folder / "model_quantized.onnx").open("rb") as f:
        digest = hashlib.file_digest(f, "sha256").hexdigest()
    cold = ask(CASES[0][0])
    rows = []
    for prompt, keyword in CASES:
        row = ask(prompt)
        matched = re.search(r"(?<!\w)" + re.escape(keyword) + r"(?!\w)", row["text"].lower())
        rows.append(dict(prompt=prompt, expected=keyword, match=bool(matched), **row))
    return dict(graphSha256=digest, firstMs=cold["ms"], rows=rows,
                keywordMatches=sum(row["match"] for row in rows),
                medianMs=round(statistics.median(row["ms"] for row in rows), 2),
                tokensPerSecond=round(sum(row["completionTokens"] for row in rows) * 1000 /
                                      sum(row["ms"] for row in rows), 2))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("small", type=Path)
    parser.add_argument("medium", type=Path)
    parser.add_argument("large", type=Path)
    args = parser.parse_args()
    print(json.dumps(dict(system=platform.platform(), threads=2, maxTokens=24,
                          small=measure(args.small), medium=measure(args.medium), large=measure(args.large)),
                     ensure_ascii=False, indent=2))
