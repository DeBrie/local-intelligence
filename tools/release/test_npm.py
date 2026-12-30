import json
import unittest
from unittest.mock import patch

from npm_consumer import verify
from npm_trust import bindings, configure


class NpmTests(unittest.TestCase):
    def test_multi_publisher_output(self):
        target = dict(type="github", repository="DeBrie/local-intelligence",
                      file="publish.yaml", environment="publish", permissions=["createPackage"])
        other = dict(target, file="elsewhere.yml")
        with patch("npm_trust.subprocess.run") as run, patch("npm_trust.subprocess.check_output") as read:
            for raw in [json.dumps([other, target]), json.dumps(other) + "\n\n" + json.dumps(target, indent=2)]:
                read.return_value = raw
                self.assertTrue(configure("@local-intelligence/ocr", "publish.yaml", True))
            for invalid in [dict(target, permissions=["createStagedPackage"]),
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
