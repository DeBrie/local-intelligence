import hashlib
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import fixture


class TestFixture(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.model = Path(temp.name) / "test.gguf"
        self.data = b"fixture"
        self.enterContext(patch.object(fixture, "SIZE", len(self.data)))
        self.enterContext(patch.object(fixture, "SHA256", hashlib.sha256(self.data).hexdigest()))

    @patch("fixture.subprocess.run")
    def test_verify_before_install_and_on_reuse(self, download):
        def fetch(args, **kwargs):
            Path(args[args.index("--output") + 1]).write_bytes(self.data)

        download.side_effect = fetch
        fixture.install(self.model)
        fixture.install(self.model)
        self.assertEqual(self.model.read_bytes(), self.data)
        self.model.write_bytes(b"changed")
        with self.assertRaises(ValueError):
            fixture.install(self.model)
        self.assertEqual(self.model.read_bytes(), b"changed")
        download.assert_called_once()

    @patch("fixture.subprocess.run")
    def test_reject_partial_download(self, download):
        def fetch(args, **kwargs):
            Path(args[args.index("--output") + 1]).write_bytes(b"part")

        download.side_effect = fetch
        with self.assertRaises(ValueError):
            fixture.install(self.model)
        self.assertFalse(self.model.exists())
