"""One-time npm owner setup. Never run this with publishing credentials in CI."""
import argparse
import json
import subprocess

from versions import LIBS, check


def configure(name, workflow, apply):
    expected = {"type": "github", "repository": "DeBrie/local-intelligence",
                "file": workflow, "environment": "publish"}
    flags = ["--registry=https://registry.npmjs.org/", "--workspaces=false"]

    def current():
        raw = subprocess.check_output(["npm", "trust", "list", name, "--json", *flags], text=True).strip()
        if not raw:
            return False
        binding = json.loads(raw)
        if (any(binding.get(k) != v for k, v in expected.items()) or
                "createPackage" not in binding.get("permissions", ["createPackage"])):
            raise ValueError(f"{name} has a different publisher. Review it in npm settings.")
        return True

    if not current():
        print(f"Missing: {name} → {workflow}", flush=True)
        if not apply:
            return False
        subprocess.run(["npm", "trust", "github", name, "--file", workflow, "--repo", expected["repository"],
                        "--env", "publish", "--allow-publish", "--yes", *flags], check=True)
        if not current():
            raise ValueError(f"npm did not confirm trust for {name}")
    print(f"Verified {name} → {workflow}", flush=True)
    return True


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true", help="create missing publisher bindings")
    args = parser.parse_args()
    check("rn")
    check("sdk")
    packages = {"@local-intelligence/sdk": "sdk-publish.yml",
                **{"@local-intelligence/" + p.parent.name: "publish.yaml" for p in LIBS}}
    verified = [configure(name, workflow, args.apply) for name, workflow in packages.items()]
    raise SystemExit(0 if all(verified) else 1)
