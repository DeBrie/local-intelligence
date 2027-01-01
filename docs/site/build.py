"""Generate the static explorer data and source archives from this checkout."""

import json
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

SITE = Path(__file__).resolve().parent
ROOT = SITE.parents[1]
APPS = ROOT / "examples/desktop"


def read(path):
    return json.loads((ROOT / path).read_text(encoding="utf-8"))


def build(output):
    output.mkdir(exist_ok=True, parents=True)
    models = []
    defaults = read("rust/sdk/src/defaults.json")
    for model in read("rust/sdk/src/catalog.json"):
        files = model["files"]
        models.append(
            {
                "name": model["name"],
                "id": model["id"],
                "operation": model["operation"],
                "default": model["id"] in defaults.values(),
                "bytes": sum(size for size, _ in files.values()),
                "format": next(
                    ext.upper()
                    for ext in ("onnx", "gguf", "tflite")
                    if any(name.endswith("." + ext) for name in files)
                ),
            }
        )

    bench = read("benchmarks/perf/portable-chat-m4.json")
    runs = []
    for key, name in zip(
        ("small", "medium", "large"), ("135M", "360M", "1.7B"), strict=True
    ):
        run = bench[key]
        runs.append(
            {
                "name": name,
                "firstMs": run["firstMs"],
                "medianMs": run["medianMs"],
                "tokensPerSecond": run["tokensPerSecond"],
                "matches": run["keywordMatches"],
                "count": len(run["rows"]),
            }
        )
    (output / "data.mjs").write_text(
        f"export const models = {json.dumps(models)};\nexport const runs = {json.dumps(runs)};\n",
        encoding="utf-8",
    )

    for app in ("documents", "voice", "studio"):
        with ZipFile(output / f"{app}.zip", "w") as archive:
            for path in (
                APPS / f"{app}.py",
                APPS / "ui.py",
                APPS / "README.md",
                ROOT / "LICENSE",
            ):
                archive.writestr(
                    ZipInfo(f"{app}/{path.name}"), path.read_bytes(), ZIP_DEFLATED
                )


if __name__ == "__main__":
    build(SITE / "public/downloads")
