"""Choose the previous stable tag for a release train's generated notes."""
import argparse
import sys

from versions import semver


def previous_tag(train, version, refs):
    """Select the highest older tag on the same train, or None for its first release."""
    prefix = {"sdk": "", "rn": "v"}[train]
    current = semver(version)
    candidates = []
    for line in refs:
        fields = line.split()
        if len(fields) != 2 or not fields[1].startswith("refs/tags/"):
            continue
        tag = fields[1].removeprefix("refs/tags/")
        if not tag.startswith(prefix):
            continue
        try:
            older = semver(tag.removeprefix(prefix))
        except ValueError:
            continue
        if older < current:
            candidates.append((older, tag))
    return max(candidates, default=(None, None))[1]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("train", choices=["sdk", "rn"])
    parser.add_argument("version")
    args = parser.parse_args()
    tag = previous_tag(args.train, args.version, sys.stdin)
    if tag:
        print(tag)
