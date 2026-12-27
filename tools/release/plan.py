"""A dispatch is always a rehearsal. Only a green main push can publish."""
import os
import re
import subprocess

from versions import check, semver

# The initial npm 0.3.0 release predates the corresponding GitHub tag.
BASELINE = {"rn": "0.3.0", "sdk": "0.1.0"}


def plan(train, version, tags, manual):
    prefix = "v" if train == "rn" else ""
    released = [semver(BASELINE[train])]
    for tag in tags:
        if re.fullmatch(prefix + r"\d+\.\d+\.\d+", tag):
            released.append(semver(tag.removeprefix(prefix)))
    live = not manual and semver(version) > max(released)
    return manual or live, live


if __name__ == "__main__":
    train = os.environ["TRAIN"]
    version = check(train)
    tags = subprocess.check_output(["git", "tag", "--list"], text=True).splitlines()
    build, live = plan(train, version, tags, os.environ["GITHUB_EVENT_NAME"] != "workflow_run")
    print(f"version={version}\nbuild={str(build).lower()}\nlive={str(live).lower()}")
