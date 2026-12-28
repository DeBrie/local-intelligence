"""Smoke-test either installed local-intelligence entry point without model downloads."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def main():
    command = sys.argv[1:] or ["local-intelligence"]

    def run(*args, expected_error=None, env=None):
        result = subprocess.run([*command, *args], text=True, capture_output=True,
                                timeout=30, env=env)
        if expected_error:
            assert result.returncode and expected_error in result.stderr, result
        else:
            assert result.returncode == 0, result
            return json.loads(result.stdout)

    report = run("doctor")
    assert len(report["models"]) == len(run("list"))
    assert report["device"]["cpuThreads"] > 0
    assert all(row["compatible"] == (row["reason"] is None) for row in report["models"])
    demo = run("demo")
    assert demo["grounding"]["reason"] == "supported"
    assert demo["sources"][0]["metadata"]["page"] == 2 and "£450" in demo["answer"]
    with tempfile.TemporaryDirectory() as folder:
        root = str(Path(folder) / "missing")
        hub = ("hf", "org/test", "onnx/model.onnx", "vocab.txt", "--root", root)
        run(*hub, "--offline", expected_error="full commit")
        run(*hub, "--revision", "a" * 40, "--offline", expected_error="MODEL_INTEGRITY")
        run(*hub, "--revision", "../main", expected_error="MODEL_INVALID")
        run(*hub, "--max-bytes", "-1", expected_error="--max-bytes")
        run("hf", "org/test", "../model.gguf", "--dry-run", expected_error="MODEL_INVALID")
        run("hf", "org/test", "a/x", "b/X", expected_error="duplicate local filename")
        run("hf", "https://example.org", expected_error="MODEL_INVALID")
        selected = run("setup", "documents", "--dry-run", "--root", root)
        assert [p["operation"] for p in selected] == ["ocr", "pii", "embed"]
        assert all(p in run("list") for p in selected)
        assert len(run("setup", "defaults", "--dry-run")) == 7
        chat, = run("setup", "chat-auto", "--dry-run")
        assert chat["id"] in {"smollm2-135m-instruct-int8", "smollm2-360m-instruct-int8"}
        large, = run("setup", "smollm2-1.7b-instruct-int8", "--dry-run")
        assert large["sizeBytes"] == 1716224402
        for blank in ("", "  "):
            run("setup", "documents", "--root", blank, "--offline",
                expected_error="non-empty --root")
        run("setup", "documents", "--root", root, "--dry-run", "--check-runtime",
            expected_error="--check-runtime")
        run("setup", "documents", "--root", root, "--offline", "--check-runtime",
            expected_error="MODEL_INTEGRITY")
        run("setup", "documents", "--root", root, "--offline", expected_error="MODEL_INTEGRITY")
        run("setup", "../bad", "--root", root, expected_error="MODEL_UNKNOWN")
        assert not Path(root).exists()
        if installed := os.getenv("LI_DOCUMENTS_ROOT"):
            args = ("setup", "documents", "--root", installed, "--offline", "--check-runtime")
            run(*args, expected_error="ORT_DYLIB_PATH", env=dict(os.environ, ORT_DYLIB_PATH=root))
            statuses = run(*args)
            assert [p["id"] for p in statuses] == [p["id"] for p in selected]
            assert all(p["verified"] and not p["loaded"] for p in statuses)


if __name__ == "__main__":
    main()
