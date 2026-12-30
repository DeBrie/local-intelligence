import hashlib
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from npm_consumer import verify
from npm_audit import audit
from npm_trust import bindings, configure
from registry import npm_integrity


class NpmTests(unittest.TestCase):
    def test_release_audit_never_publishes_or_accepts_unverified_files(self):
        with tempfile.TemporaryDirectory() as folder, patch("npm_audit.get") as github, \
                patch("registry.get") as registry, patch("npm_audit.npm_archives") as archives, \
                patch("subprocess.run") as upload, patch("builtins.print"):
            directory = Path(folder)
            path = directory / "local-intelligence-core-0.4.0.tgz"
            path.write_bytes(b"fixture")
            digest = "sha256:" + hashlib.sha256(path.read_bytes()).hexdigest()
            release = dict(tag_name="v0.4.0", draft=False, prerelease=False,
                           assets=[dict(name=path.name, digest=digest)])
            github.return_value = json.dumps(release)
            archives.return_value = {"core": path}
            registry.return_value = None
            self.assertEqual(audit("rn", "0.4.0", directory), ["core"])
            metadata = {"dist-tags": {"latest": "0.4.0"},
                        "versions": {"0.4.0": {"dist": {"integrity": npm_integrity(path)}}}}
            registry.return_value = json.dumps(metadata)
            self.assertEqual(audit("rn", "0.4.0", directory), [])
            metadata["dist-tags"]["latest"] = "0.5.0"
            registry.return_value = json.dumps(metadata)
            with self.assertRaisesRegex(ValueError, "newer"):
                audit("rn", "0.4.0", directory)
            path.write_bytes(b"replaced")
            with self.assertRaisesRegex(ValueError, "verified release"):
                audit("rn", "0.4.0", directory)
            github.return_value = json.dumps(dict(release, draft=True))
            with self.assertRaisesRegex(ValueError, "stable GitHub release"):
                audit("rn", "0.4.0", directory)
            upload.assert_not_called()

    def test_multi_publisher_output(self):
        target = dict(type="github", repository="DeBrie/local-intelligence",
                      file="publish.yaml", environment="publish", permissions=["createPackage"])
        other = dict(target, file="elsewhere.yml")
        with patch("npm_trust.subprocess.run") as run, patch("npm_trust.subprocess.check_output") as read:
            for raw in [json.dumps([other, target]), json.dumps(other) + "\n\n" + json.dumps(target, indent=2)]:
                read.return_value = raw
                self.assertTrue(configure("@local-intelligence/ocr", "publish.yaml", True))
            for invalid in [dict(target, permissions=["createStagedPackage"]),
                            dict(target, permissions="createPackage"),
                            {k: v for k, v in target.items() if k != "permissions"},
                            dict(target, environment="test"), dict(target, repository="other/repo")]:
                read.return_value = json.dumps([other, invalid])
                with self.assertRaises(ValueError):
                    configure("@local-intelligence/ocr", "publish.yaml", True)
            run.assert_not_called()
        for raw in ["null", "{}", "[] invalid", "[null]"]:
            with self.assertRaises(ValueError):
                bindings(raw)

    def test_consumer_rejects_silent_downgrade_and_nested_core(self):
        name = "@local-intelligence/core"
        expected = {name: "0.4.0"}
        packages = {"node_modules/" + name: {"version": "0.4.0"}}
        verify(packages, expected)
        with self.assertRaises(ValueError):
            verify({**packages, "node_modules/other/node_modules/" + name: {}}, expected)
        packages["node_modules/" + name]["version"] = "0.3.0"
        with self.assertRaisesRegex(ValueError, "npm resolved 0.3.0"):
            verify(packages, expected)
