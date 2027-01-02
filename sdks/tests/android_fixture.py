"""Stage a single SDK test in an isolated app-private directory."""

import io
import json
import re
import subprocess
import tarfile
import uuid
from pathlib import Path

PACKAGE = "com.localintelligence.test"


def valid_device_name(value):
    return (
        isinstance(value, str)
        and bool(value.strip())
        and value.strip().lower() != "unknown"
        and not re.search(
            "ranchu|goldfish|generic|sdk_gphone|emulator|genymotion|cuttlefish|vbox|qemu",
            value,
            re.IGNORECASE,
        )
    )


def instrument(adb, files, test_class, *, config=None, requests=None, timeout=600):
    package = "com.localintelligence.chat.test" if test_class == "chat.LiteRtTest" else PACKAGE
    run_as = [*adb, "shell", "-T", "run-as", package]
    token = "hardware-" + uuid.uuid4().hex
    target = "files/" + token
    for source in files.values():
        if not source.is_file() or source.is_symlink():
            raise SystemExit(f"Expected a local regular file at {source}")
    if requests:
        home = subprocess.check_output([*run_as, "pwd"], text=True, timeout=30).strip()
        device_dir = Path(home) / target
    subprocess.run([*run_as, "mkdir", "-p", target], check=True, timeout=30)
    try:
        with subprocess.Popen(
            [*run_as, "tar", "-C", target, "-xf", "-"], stdin=subprocess.PIPE
        ) as proc:
            with tarfile.open(
                fileobj=proc.stdin, mode="w|", format=tarfile.USTAR_FORMAT
            ) as archive:
                if config is not None:
                    raw = json.dumps(config).encode()
                    info = tarfile.TarInfo("run.json")
                    info.size = len(raw)
                    archive.addfile(info, io.BytesIO(raw))
                if requests:
                    raw = requests(device_dir)
                    info = tarfile.TarInfo("kotlin.jsonl")
                    info.size = len(raw)
                    archive.addfile(info, io.BytesIO(raw))
                for name, source in files.items():
                    archive.add(source, arcname=name, recursive=False)
            proc.stdin.close()
            if proc.wait(timeout=120):
                raise SystemExit("Device fixture staging failed")

        result = subprocess.check_output(
            [
                *adb,
                "shell",
                "am",
                "instrument",
                "-w",
                "-e",
                "fixture",
                token,
                "-e",
                "class",
                f"com.localintelligence.{test_class}",
                package + "/androidx.test.runner.AndroidJUnitRunner",
            ],
            text=True,
            timeout=timeout,
        )
        if "OK (1 test)" not in result:
            raise SystemExit(result)
        report = subprocess.check_output(
            [*run_as, "cat", target + ("/kotlin.out" if requests else "/report.json")],
            timeout=30,
        )
        return report
    finally:
        # Only the randomly generated, private test directory created by this invocation.
        subprocess.run([*run_as, "rm", "-r", target], check=True, timeout=30)
