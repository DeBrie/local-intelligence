"""Check the exact downloads and measurements before publishing Pages."""

import json
import tempfile
import unittest
from pathlib import Path
from statistics import median
from zipfile import ZipFile

from build import APPS, ROOT, SITE, build, read


class ExplorerTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.output = Path(temp.name)
        build(self.output)

    def test_downloads(self):
        html = (SITE / "public/explore.html").read_text()
        for app in ("documents", "voice", "studio"):
            self.assertIn(f"./downloads/{app}.zip", html)
            with ZipFile(self.output / f"{app}.zip") as archive:
                files = [
                    APPS / f"{app}.py",
                    APPS / "ui.py",
                    APPS / "README.md",
                    ROOT / "LICENSE",
                ]
                self.assertEqual(len(archive.namelist()), len(files))
                for path in files:
                    self.assertEqual(
                        archive.read(f"{app}/{path.name}"), path.read_bytes()
                    )

    def test_data(self):
        models, runs = [
            json.loads(line.split(" = ")[1].removesuffix(";"))
            for line in (self.output / "data.mjs").read_text().splitlines()
        ]
        catalogue = read("rust/sdk/src/catalog.json")
        self.assertEqual([m["id"] for m in models], [m["id"] for m in catalogue])
        self.assertEqual(
            {m["id"] for m in models if m["default"]},
            set(read("rust/sdk/src/defaults.json").values()),
        )
        bench = read("benchmarks/perf/portable-chat-m4.json")
        for run, size in zip(runs, ["small", "medium", "large"], strict=True):
            raw = bench[size]
            timings = [row["ms"] for row in raw["rows"]]
            self.assertEqual(run["medianMs"], round(median(timings), 2))
            self.assertEqual(run["firstMs"], raw["firstMs"])
            self.assertEqual(run["matches"], sum(row["match"] for row in raw["rows"]))
            tokens = sum(row["completionTokens"] for row in raw["rows"])
            self.assertEqual(
                run["tokensPerSecond"], round(tokens * 1000 / sum(timings), 2)
            )
