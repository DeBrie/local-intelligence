"""Download and verify the shared SDK's pinned model files."""
import argparse
import json
from pathlib import Path
import sys
import tempfile

from . import execute


def call(**request):
    return json.loads(execute(json.dumps(request)))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("list", help="List all available models")
    commands.add_parser("demo", help="Run a strict local query without downloading models")
    setup = commands.add_parser("setup", help="Download and verify a model or profile")
    setup.add_argument("profile", help="documents, defaults, an operation or a model ID")
    setup.add_argument("--root", type=Path, default=Path("models"))
    mode = setup.add_mutually_exclusive_group()
    mode.add_argument("--dry-run", action="store_true", help="List selected files without installing")
    mode.add_argument("--offline", action="store_true", help="Verify installed files only")
    args = parser.parse_args()
    try:
        if args.command == "demo":
            with tempfile.TemporaryDirectory() as directory:
                db = str(Path(directory) / "demo.sqlite")
                call(op="document.ingest", databasePath=db, id="agreement",
                     reviewedPages=["Service agreement", "The renewal fee is £450."])
                result = call(op="rag.answer", databasePath=db, answerMode="strict",
                              question="What is the renewal fee?")
        elif args.command == "list":
            result = call(op="model.list")
        else:
            plan = call(op="model.prepare", mode="plan", profile=args.profile)
            if args.dry_run:
                result = plan
            else:
                size = sum(p["sizeBytes"] for p in plan)
                print(f"Checking {len(plan)} model(s), {size / 1e6:.1f} MB total", file=sys.stderr)
                result = call(op="model.prepare", profile=args.profile,
                              mode="verify" if args.offline else "download",
                              modelRoot=str(args.root.absolute()))
        print(json.dumps(result, indent=2, ensure_ascii=False))
    except (ValueError, OSError) as exc:
        parser.exit(1, f"{exc}\n")


if __name__ == "__main__":
    main()
