"""One-time npm owner setup. Never run this with publishing credentials in CI."""
import argparse
import json
import subprocess

from versions import LIBS, check


def bindings(raw):
    # npm 12 prints one pretty-printed JSON value per connection. Older
    # clients can also return a single object or an array.
    decoder = json.JSONDecoder()
    entries = []
    raw = raw.strip()
    while raw:
        item, end = decoder.raw_decode(raw)
        entries.extend(item if isinstance(item, list) else [item])
        raw = raw[end:].strip()
    if any(not isinstance(item, dict) or not item.get("type") for item in entries):
        raise ValueError("Unexpected npm trust list response")
    return entries


def configure(name, workflow, apply):
    expected = {"type": "github", "repository": "DeBrie/local-intelligence",
                "file": workflow, "environment": "publish"}
    flags = ["--registry=https://registry.npmjs.org/", "--workspaces=false"]

    def current():
        raw = subprocess.check_output(["npm", "trust", "list", name, "--json", *flags], text=True)
        publishers = bindings(raw)
        if not publishers:
            return False
        for binding in publishers:
            if all(binding.get(k) == v for k, v in expected.items()):
                permissions = binding.get("permissions")
                if isinstance(permissions, list) and "createPackage" in permissions:
                    return True
        raise ValueError(f"{name} requires {workflow} in environment publish with direct publishing. "
                         "Review existing connections in npm settings.")

    if not current():
        print(f"Missing: {name} → {workflow}", flush=True)
        if not apply:
            return False
        subprocess.run(["npm", "trust", "github", name, "--file", workflow, "--repo", expected["repository"],
                        "--env", "publish", "--allow-publish", "--yes", *flags], check=True)
        if not current():
            raise ValueError(f"npm did not confirm trust for {name}")
    print(f"Verified settings for {name} → {workflow}", flush=True)
    return True


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true", help="create missing publisher bindings")
    parser.add_argument("--web", action="store_true", help="include web after its initial registration")
    args = parser.parse_args()
    check("rn")
    check("sdk")
    packages = {"@local-intelligence/sdk": "sdk-publish.yml",
                **{"@local-intelligence/" + p.parent.name: "publish.yaml" for p in LIBS}}
    if args.web:
        packages["@local-intelligence/web"] = "sdk-publish.yml"
    subprocess.run(["npm", "whoami", "--registry=https://registry.npmjs.org/"], check=True)
    failed = []
    for name, workflow in packages.items():
        try:
            if configure(name, workflow, args.apply):
                continue
        except ValueError as error:
            print(error, flush=True)
        failed.append(name)
    if failed:
        raise SystemExit("Check npm settings for " + ", ".join(failed))
