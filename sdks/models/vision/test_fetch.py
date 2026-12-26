"""Offline regression tests for shared model paths and label upgrades."""
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[3]))
from sdks.models.vision import fetch
import cdn


class VisionPackages(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        base = Path(temp.name).resolve()
        self.root = base / "vision"
        self.root.mkdir()
        self.source = base / "packages"
        # Mirror the three manifests with tiny files so curl can install via file://.
        (base / "manifests").mkdir()
        for model in ("mobilenet-v2-12", "yolox", "pp-ocrv4"):
            manifest = cdn.manifest_path(model)
            meta = json.loads(manifest.read_text())
            folder = self.source / model / "latest"
            folder.mkdir(parents=True)
            for name, info in meta["files"].items():
                file = folder / name
                file.write_bytes(f"{model} {name}".encode())
                info.update(sha256=cdn.checksum(file), size_bytes=file.stat().st_size)
            meta["size_bytes"] = sum(f["size_bytes"] for f in meta["files"].values())
            data = json.dumps(meta).encode()
            (base / "manifests" / manifest.name).write_bytes(data)
            (folder / "metadata.json").write_bytes(data)

        for module, key, value in ((cdn, "HERE", base), (cdn, "CDN", self.source.as_uri()),
                                   (fetch, "ROOT", self.root)):
            override = patch.object(module, key, value)
            override.start()
            self.addCleanup(override.stop)

    def test_upgrades_only_recognized_labels_and_keeps_notices_separate(self):
        classifier = self.root / "imagenet.txt"
        detector = self.root / "coco.txt"
        classifier.write_bytes(b"old classification")
        detector.write_bytes(b"old detection")
        with patch.object(fetch, "OLD_IMAGENET", cdn.checksum(classifier)), \
                patch.object(fetch, "OLD_COCO", cdn.checksum(detector)), \
                patch.object(fetch, "download_test_image") as images:
            fetch.fetch(models_only=True)
            images.assert_not_called()
        for file in self.source.glob("*/latest/*"):
            model = file.parent.parent.name
            folder = self.root / model if file.name in ("NOTICE.txt", "LICENSE.txt", "metadata.json") else self.root
            self.assertEqual((folder / file.name).read_bytes(), file.read_bytes())
        with patch.object(cdn.subprocess, "run") as download:
            fetch.fetch(models_only=True)
            download.assert_not_called()
        detector.write_bytes(b"custom labels")
        with self.assertRaisesRegex(ValueError, "refusing to overwrite"):
            fetch.fetch(models_only=True)
        self.assertEqual(detector.read_bytes(), b"custom labels")

    def test_bad_graph_preserves_old_labels(self):
        classifier = self.root / "imagenet.txt"
        classifier.write_bytes(b"old classification")
        (self.source / "mobilenet-v2-12/latest/mobilenet.onnx").write_bytes(b"bad")
        with patch.object(fetch, "OLD_IMAGENET", cdn.checksum(classifier)):
            with self.assertRaisesRegex(ValueError, "Checksum mismatch"):
                fetch.fetch(models_only=True)
        self.assertEqual(classifier.read_bytes(), b"old classification")
        self.assertFalse((self.root / "mobilenet.onnx").exists())


if __name__ == "__main__":
    unittest.main()
