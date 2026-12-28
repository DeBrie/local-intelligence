"""Embed a photo or phrase, index local images, and search them offline."""
import argparse
import json
from pathlib import Path

from local_intelligence_sdk import execute, models


def call(op, **fields):
    return json.loads(execute(json.dumps(dict(op=op, **fields))))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", default="models", help="Model root from setup vision.embed")
    commands = parser.add_subparsers(dest="action", required=True)
    embed = commands.add_parser("embed", help="Print a normalized JSON vector")
    index = commands.add_parser("index", help="Insert or update images by absolute path")
    index.add_argument("database")
    index.add_argument("images", type=Path, nargs="+")
    search = commands.add_parser("search", help="Rank indexed images by cosine similarity")
    search.add_argument("database")
    search.add_argument("--limit", type=int, default=5)
    for command in (embed, search):
        query = command.add_mutually_exclusive_group(required=True)
        query.add_argument("--image")
        query.add_argument("--text")
    args = parser.parse_args()

    try:
        model = models("verify", "vision.embed", args.root)

        def vector(**source):
            return call("vision.embed", modelRoot=args.root, **source)

        def store(action, **fields):
            return call(f"vector.{action}", databasePath=args.database, tableName="photos",
                        modelId=model["id"], embeddingDimensions=512, revision="6b7c5237",
                        preprocessing="clip-center-v1", **fields)

        if args.action == "index":
            paths = dict.fromkeys(str(p.resolve(strict=True)) for p in args.images)
            entries = [dict(id=path, embedding=vector(imagePath=path)) for path in paths]
            result = store("upsert", entries=entries)
        else:
            result = vector(imagePath=args.image) if args.image is not None else vector(text=args.text)
            if args.action == "search":
                result = store("search", embedding=result, limit=args.limit, minSimilarity=-1)
        print(json.dumps(result, ensure_ascii=False))
    except (OSError, ValueError) as exc:
        parser.exit(1, f"{exc}\n")


if __name__ == "__main__":
    main()
