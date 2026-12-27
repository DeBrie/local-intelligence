"""Smoke-test either installed local-intelligence entry point without model downloads."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile


def main():
    command = sys.argv[1:] or ["local-intelligence"]

    def run(*args, expected_error=None):
        result = subprocess.run([*command, *args], text=True, capture_output=True, timeout=30)
        if expected_error:
            assert result.returncode and expected_error in result.stderr, result
        else:
            assert result.returncode == 0, result
            return json.loads(result.stdout)

    demo = run("demo")
    assert demo["grounding"]["reason"] == "supported"
    assert demo["sources"][0]["metadata"]["page"] == 2 and "£450" in demo["answer"]
    with tempfile.TemporaryDirectory() as folder:
        root = str(Path(folder) / "missing")
        selected = run("setup", "documents", "--dry-run", "--root", root)
        assert [p["operation"] for p in selected] == ["ocr", "pii", "embed"]
        assert all(p in run("list") for p in selected)
        assert len(run("setup", "defaults", "--dry-run")) == 7
        run("setup", "documents", "--root", root, "--offline", expected_error="MODEL_INTEGRITY")
        run("setup", "../bad", "--root", root, expected_error="MODEL_UNKNOWN")
        assert not Path(root).exists()


if __name__ == "__main__":
    main()
