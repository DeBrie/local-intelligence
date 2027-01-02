"""Validate the production Android LiteRT-LM adapter on one provisioned phone."""

import argparse
import hashlib
import json
import math
from pathlib import Path
import re
import subprocess

from android_fixture import instrument, valid_device_name

PROMPT = "What is the capital of France? Reply with only the city name."


def configuration(digest):
    return {"modelSha256": digest, "prompt": PROMPT, "expected": "Paris", "emulator": False}


def verify(report, digest):
    if (
        not isinstance(report, dict)
        or report.get("config") != configuration(digest)
        or report["config"].get("emulator") is not False
        or report.get("modelSha256") != digest
        or not re.fullmatch("[0-9a-f]{64}", digest)
    ):
        raise ValueError("Unexpected LiteRT-LM fixture or model digest")
    if (
        report.get("emulator") is not False
        or report.get("is64Bit") is not True
        or report.get("abi") != "arm64-v8a"
        or type(report.get("androidApi")) is not int
        or report["androidApi"] < 24
        or any(
            not valid_device_name(report.get(key))
            for key in ("hardware", "deviceModel")
        )
    ):
        raise ValueError("Expected physical ARM64 device evidence")
    if (
        report.get("backend") != "cpu"
        or report.get("runtime") != "litertlm-android:0.21.0"
        or report.get("stage") != "complete"
        or "failure" in report
        or report.get("cancelled") is not True
    ):
        raise ValueError("Incomplete LiteRT-LM lifecycle")
    for step in ("initial", "reloaded"):
        row = report.get(step)
        if not isinstance(row, dict):
            raise ValueError(f"Missing {step} result")
        duration = row.get("elapsedMs")
        if type(duration) not in (int, float) or not 0 < duration < math.inf:
            raise ValueError(f"Invalid {step} duration")
        answer = row.get("text")
        if not isinstance(answer, str) or not re.fullmatch(r"Paris[.!]?", answer.strip(), re.I):
            raise ValueError(f"Unexpected {step} answer")


def run(adb, model, expected, output):
    if model.suffix.lower() != ".litertlm" or not model.is_file() or model.is_symlink():
        raise SystemExit("Supply a local regular .litertlm file")
    if output and (output.exists() or output.is_symlink()):
        raise SystemExit("Choose a new report path")
    with model.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    if not model.stat().st_size or digest != expected.lower():
        raise SystemExit("Model SHA-256 mismatch or empty model")
    if adb[-1].startswith("emulator-"):
        raise SystemExit("Use a physical device")
    for prop in ("ro.kernel.qemu", "ro.boot.qemu"):
        flag = subprocess.check_output([*adb, "shell", "getprop", prop], timeout=30)
        if flag.strip().lower() not in (b"", b"0", b"false"):
            raise SystemExit("Use a physical device")
    report = json.loads(instrument(
        adb, {"model.litertlm": model}, "chat.LiteRtTest", config=configuration(digest)
    ))
    failure = None
    try:
        verify(report, digest)
    except ValueError as exc:
        failure = str(exc)
    result = json.dumps({"verified": failure is None, "reason": failure, "deviceReport": report},
                        indent=2, allow_nan=False)
    if output:
        with output.open("x") as stream:
            stream.write(result + "\n")
    print(result)
    if failure:
        raise SystemExit(failure)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--serial", required=True)
    parser.add_argument("--model", type=Path, required=True)
    parser.add_argument("--sha256", required=True, help="Expected digest from a trusted source")
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    run(["adb", "-s", args.serial], args.model, args.sha256, args.output)
