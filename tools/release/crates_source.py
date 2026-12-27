"""Resolve a crates.io dispatch to the tested parent of a public SwiftPM tag."""
import json
import re
import subprocess
import sys

from versions import check


def git(*args):
    return subprocess.check_output(["git", *args], text=True).strip()


def api(path):
    return json.loads(subprocess.check_output(["gh", "api", f"repos/DeBrie/local-intelligence/{path}"]))


def source(run_id):
    if not re.fullmatch(r"[1-9][0-9]+", run_id):
        raise ValueError("Expected a standalone release run ID")
    version = check("sdk")
    sha = git("rev-parse", f"refs/tags/{version}^")
    git("merge-base", "--is-ancestor", sha, "HEAD")
    release = api(f"releases/tags/{version}")
    if release["draft"] or release["prerelease"] or release["tag_name"] != version:
        raise ValueError("Expected a public stable release")
    run = api(f"actions/runs/{run_id}")
    if (run["event"] != "workflow_run" or run["path"] != ".github/workflows/sdk-publish.yml"
            or run["head_repository"]["full_name"] != "DeBrie/local-intelligence"
            or run["head_branch"] != "main" or run["head_sha"] != sha):
        raise ValueError("Run does not match the SDK tag's main commit")
    jobs = api(f"actions/runs/{run_id}/jobs?per_page=100")["jobs"]
    if not any(job["name"] == "release" and job["conclusion"] == "success" for job in jobs):
        raise ValueError("SDK release job has not succeeded")
    ci = api(f"actions/workflows/ci.yml/runs?head_sha={sha}&event=push&branch=main&status=success")
    if not any(r["head_repository"]["full_name"] == "DeBrie/local-intelligence"
               and r["head_sha"] == sha for r in ci["workflow_runs"]):
        raise ValueError("No successful main CI run for SDK release")
    return sha


if __name__ == "__main__":
    print(f"sha={source(sys.argv[1])}")
