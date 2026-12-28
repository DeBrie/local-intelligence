"""Download and verify catalog models or selected public Hugging Face files."""
import argparse
import json
from pathlib import Path
import sys
import tempfile

from . import execute, models


def call(**request):
    return json.loads(execute(json.dumps(request)))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("doctor", help="Check native engines and model compatibility offline")
    commands.add_parser("list", help="List all available models")
    commands.add_parser("demo", help="Run a strict local query without downloading models")
    hub = commands.add_parser("hf", help="Download files from a public Hugging Face model")
    hub.add_argument("repo", help="owner/repository")
    hub.add_argument("files", nargs="*", help="Exact repository paths. Omit to list available files.")
    hub.add_argument("--root", default="models")
    hub.add_argument("--revision", default="main", help="Branch, tag or full commit (default main)")
    hub.add_argument("--max-bytes", type=int, help="Reject larger selections before downloading")
    mode = hub.add_mutually_exclusive_group()
    mode.add_argument("--dry-run", action="store_true", help="Fetch metadata only")
    mode.add_argument("--offline", action="store_true", help="Verify locally with --revision <full commit>")
    setup = commands.add_parser("setup", help="Download and verify a model or profile")
    setup.add_argument("profile", help="documents, defaults, chat-auto, an operation or a model ID")
    setup.add_argument("--root", default="models")
    setup.add_argument("--check-runtime", action="store_true",
                       help="Open each verified model and release it before continuing")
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
        elif args.command == "doctor":
            result = call(op="model.compatibility")
        elif args.command == "list":
            result = call(op="model.list")
        elif args.command == "hf":
            if not args.root.strip():
                parser.error("Expected non-empty --root")
            if args.offline and not args.files:
                parser.error("Expected files for offline verification")
            request = dict(op="model.huggingface", repoId=args.repo, revision=args.revision,
                           modelRoot=str(Path(args.root).absolute()), mode="plan")
            if args.files:
                request["files"] = args.files
                if not args.dry_run:
                    request["mode"] = "verify" if args.offline else "download"
            if args.max_bytes is not None:
                if not 0 <= args.max_bytes < 2**53:
                    parser.error("Expected a nonnegative safe integer for --max-bytes")
                request["maxDownloadBytes"] = args.max_bytes
            result = call(**request)
        else:
            if not args.root.strip():
                parser.error("Expected non-empty --root")
            if args.check_runtime and args.dry_run:
                parser.error("--check-runtime cannot be combined with --dry-run")
            plan = call(op="model.prepare", mode="plan", profile=args.profile)
            if args.dry_run:
                result = plan
            else:
                size = sum(p["sizeBytes"] for p in plan)
                print(f"Checking {len(plan)} model(s), {size / 1e6:.1f} MB total", file=sys.stderr)
                root = str(Path(args.root).absolute())
                result = call(op="model.prepare", profile=args.profile,
                              mode="verify" if args.offline else "download",
                              modelRoot=root)
                if args.check_runtime:
                    for item in result:
                        print(f"Opening {item['id']}", file=sys.stderr)
                        models("load", item["id"], root)
                        models("unload", item["id"], root)
        print(json.dumps(result, indent=2, ensure_ascii=False))
    except (ValueError, OSError) as exc:
        parser.exit(1, f"{exc}\n")


if __name__ == "__main__":
    main()
