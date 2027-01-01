import base64
import hashlib
import io
import json
import os
import shutil
import tarfile
import tempfile
import unittest
from pathlib import Path

import versions
from plan import plan
from registry import get, npm, python_files, wait_for
from unittest.mock import patch
from urllib.error import HTTPError


class ReleaseTests(unittest.TestCase):
    def test_windows_wheel_required_from_sdk_030(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            for version in ("0.2.1", "0.3.0"):
                prefix = f"local_intelligence_sdk-{version}-cp39-abi3-"
                for platform in ("macosx_11_0_arm64", "manylinux_2_17_x86_64"):
                    (root / f"{prefix}{platform}.whl").touch()
            self.assertEqual(len(python_files(root, "0.2.1")), 2)
            with self.assertRaises(ValueError):
                python_files(root, "0.3.0")
            (root / f"{prefix}win_amd64.whl").touch()
            self.assertEqual(len(python_files(root, "0.3.0")), 3)

    def test_skip_released_versions_and_separate_tags(self):
        for train in ("rn", "sdk"):
            self.assertEqual(plan(train, "0.3.0", ["0.3.0", "v0.3.0"], False), (False, False))
            self.assertEqual(plan(train, "1.0.0", [], True), (True, False))
        self.assertEqual(plan("rn", "0.3.0", ["v0.2.0"], False), (False, False))
        self.assertEqual(plan("rn", "0.3.1", ["0.4.0", "v0.3.0"], False), (True, True))
        self.assertEqual(plan("sdk", "0.1.1", ["v0.3.0", "0.1.0"], False), (True, True))

    def test_bump_requires_all_manifests_to_agree(self):
        with tempfile.TemporaryDirectory() as folder:
            for path in [*versions.LIBS, versions.LOCK, versions.WEB, versions.DART, versions.NODE, versions.NUGET,
                         versions.ANDROID, Path("rust/Cargo.lock"),
                         *(Path("rust", crate, "Cargo.toml") for crate in versions.CRATES)]:
                (folder / path.parent).mkdir(parents=True, exist_ok=True)
                shutil.copyfile(path, folder / path)
            previous = Path.cwd()
            try:
                os.chdir(folder)
                for train in ("rn", "sdk"):
                    major, minor, patch_number = versions.semver(versions.check(train))
                    new = f"{major}.{minor}.{patch_number + 1}"
                    versions.bump(train, new)
                    self.assertEqual(versions.check(train), new)
                    with self.assertRaises(ValueError):
                        versions.bump(train, new)
                versions.NODE.write_text('{"version":"0.0.0"}')
                with self.assertRaises(ValueError):
                    versions.check("sdk")
            finally:
                os.chdir(previous)

    def test_fail_closed_on_registry_errors(self):
        url = "https://example.invalid"
        with patch("urllib.request.urlopen", side_effect=HTTPError(url, 404, "", {}, None)):
            self.assertIsNone(get(url))
        with patch("urllib.request.urlopen", side_effect=HTTPError(url, 403, "", {}, None)):
            with self.assertRaises(HTTPError):
                get(url)
        with self.assertRaises(RuntimeError):
            wait_for(lambda: False, attempts=1)

    def test_npm_waits_for_core_and_checks_all_published_bytes(self):
        with tempfile.TemporaryDirectory() as folder:
            version = "1.2.3"
            packages = ["core", "chat", "rag"]
            manifests = [Path("libs", name, "package.json") for name in packages]
            metadata = {}
            for name in packages:
                path = Path(folder, f"local-intelligence-{name}-{version}.tgz")
                with tarfile.open(path, "w:gz") as archive:
                    info = tarfile.TarInfo("package/package.json")
                    data = json.dumps({"name": "@local-intelligence/" + name, "version": version,
                                       "peerDependencies": {"@local-intelligence/core": "^" + version}}).encode()
                    info.size = len(data)
                    archive.addfile(info, io.BytesIO(data))
                digest = "sha512-" + base64.b64encode(hashlib.sha512(path.read_bytes()).digest()).decode()
                metadata[name] = json.dumps({"versions": {version: {"dist": {"integrity": digest}}},
                                            "dist-tags": {"latest": version}})
            with patch("registry.LIBS", manifests), patch("registry.check", return_value=version), \
                    patch("registry.subprocess.run") as upload, patch("registry.time.sleep"), \
                    patch("registry.get") as read, patch("builtins.print"):
                # Even after ten minutes, keep waiting for core without resubmitting it.
                read.side_effect = [None] * 47 + [metadata["core"], None,
                                                  metadata["rag"], metadata["chat"]]
                npm("rn", Path(folder), True)
                self.assertEqual(upload.call_count, 3)
                self.assertEqual([Path(call.args[0][2]).name for call in upload.call_args_list],
                                 [f"local-intelligence-{name}-{version}.tgz" for name in packages])
                read.side_effect = [metadata["core"], metadata["rag"]]
                with self.assertRaises(ValueError):
                    npm("rn", Path(folder), True)
                self.assertEqual(upload.call_count, 3)

    def test_npm_owner_setup_only_creates_missing_bindings(self):
        from npm_trust import configure
        name = "@local-intelligence/sdk"
        valid = ('{"type":"github","repository":"DeBrie/local-intelligence",'
                 '"environment":"publish","file":"sdk-publish.yml","permissions":["createPackage"]}')
        with patch("subprocess.run") as run, patch("subprocess.check_output") as read, patch("builtins.print"):
            read.side_effect = ["", valid, valid, valid.replace("publish.yml", "other.yml")]
            self.assertTrue(configure(name, "sdk-publish.yml", True))
            self.assertTrue(configure(name, "sdk-publish.yml", True))
            with self.assertRaises(ValueError):
                configure(name, "sdk-publish.yml", True)
            run.assert_called_once()
            self.assertIn("--allow-publish", run.call_args.args[0])

    def test_central_staging_digest_mismatch_stops_signing(self):
        from central import validate
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            for ext in (".aar", "-sources.jar", "-javadoc.jar", ".module", ".pom"):
                path = root / ("local-intelligence-1.2.3" + ext)
                path.write_bytes(b"test")
                for alg in ("md5", "sha1", "sha256", "sha512"):
                    Path(f"{path}.{alg}").write_text(hashlib.new(alg, b"test").hexdigest())
            self.assertEqual(len(validate(root, "1.2.3")), 25)
            path.write_bytes(b"changed")
            with self.assertRaises(ValueError):
                validate(root, "1.2.3")

    def test_crates_dispatch_only_accepts_verified_release_source(self):
        from crates_source import source
        repo = {"full_name": "DeBrie/local-intelligence"}
        release = dict(draft=False, prerelease=False, tag_name="1.2.3")
        run = dict(event="workflow_run", path=".github/workflows/sdk-publish.yml",
                   head_repository=repo, head_branch="main", head_sha="tested")
        jobs = {"jobs": [{"name": "release", "conclusion": "success"}]}
        ci = {"workflow_runs": [dict(head_repository=repo, head_sha="tested")]}
        with patch("crates_source.check", return_value="1.2.3"), \
                patch("crates_source.git", return_value="tested") as git, patch("crates_source.api") as api:
            api.side_effect = [release, run, jobs, ci]
            self.assertEqual(source("42"), "tested")
            git.assert_any_call("rev-parse", "refs/tags/1.2.3^")
            git.assert_any_call("merge-base", "--is-ancestor", "tested", "HEAD")
            with self.assertRaises(ValueError):
                source("../42")
            for values in [[dict(release, draft=True)], [release, dict(run, event="workflow_dispatch")],
                           [release, dict(run, head_sha="unverified")], [release, dict(run, head_branch="dev")],
                           [release, run, {"jobs": []}], [release, run, jobs, {"workflow_runs": []}]]:
                api.side_effect = values
                with self.assertRaises(ValueError):
                    source("42")
