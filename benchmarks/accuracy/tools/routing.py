"""Measure routing quality on fixed Banking77 intents, without executing any actions."""

import argparse
import csv
import hashlib
import io
import json
import math
import subprocess
import sys
from pathlib import Path

SHA = "d12d6e3bc4c3103966ae786dc435913c0c563dfa328f5a3646d0e62cfeeb474d"
TRAIN_SHA = "b06e26ac675513959a63135f11b94ea7786ed02da65db93a5650d8838cbc664b"
LABELS = {
    "activate_my_card": "How do I activate my new card?",
    "cancel_transfer": "I want to cancel a transfer that I sent.",
    "change_pin": "I need to change my card PIN.",
    "lost_or_stolen_card": "I have lost my card or it was stolen.",
    "request_refund": "How can I get a purchase refunded?",
    "terminate_account": "How do I close my bank account?",
}


ROUTING = {
    "semantic": {"minSimilarity": 0.45, "minMargin": 0.05},
    "cautious": {"minSimilarity": 0.70, "minMargin": 0.10},
    "examples": {"minSimilarity": 0.70, "minMargin": 0.10},
}


def examples(path):
    """Fixed first rows from each training category, independent of test prompts."""
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != TRAIN_SHA:
        raise ValueError("Unexpected Banking77 training split checksum")
    groups = {}
    for row in csv.DictReader(io.StringIO(data.decode("utf-8-sig"))):
        groups.setdefault(row["category"], []).append(row["text"])
    return {
        "examples": {key: groups[key][:7] for key in LABELS},
        "negativeExamples": [
            text for key, rows in groups.items() if key not in LABELS for text in rows[:3]
        ],
    }


def inputs(path, include_negatives=False):
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != SHA:
        raise ValueError("Unexpected Banking77 test split checksum")
    rows = [
        (r["text"], r["category"])
        for r in csv.DictReader(io.StringIO(data.decode("utf-8-sig")))
        if include_negatives or r["category"] in LABELS
    ]
    if any(sum(y == label for _, y in rows) != 40 for label in LABELS):
        raise ValueError("Expected 40 test records per intent")
    if include_negatives and len(rows) != 3080:
        raise ValueError("Expected 3080 examples")
    return rows


def metrics(truth, predicted):
    if not truth or len(truth) != len(predicted):
        raise ValueError("Incomplete predictions")
    matrix = {key: {k: 0 for k in LABELS} for key in LABELS}
    with_negatives = any(y not in LABELS for y in truth)
    if with_negatives:
        matrix["unsupported"] = dict.fromkeys(LABELS, 0)
    if with_negatives or None in predicted:
        for row in matrix.values():
            row["abstain"] = 0
    for actual, guess in zip(truth, predicted):
        if guess is not None and guess not in LABELS:
            raise ValueError("Unrecognized tool name")
        matrix[actual if actual in LABELS else "unsupported"][guess or "abstain"] += 1
    f1 = []
    for key in LABELS:
        denom = sum(matrix[key].values()) + sum(row[key] for row in matrix.values())
        if denom:
            f1.append(2 * matrix[key][key] / denom)
    correct = sum(matrix[label][label] for label in LABELS)
    count = sum(sum(matrix[key].values()) for key in LABELS)
    if not count:
        raise ValueError("No supported intents")
    extra = {}
    if with_negatives:
        negatives = matrix["unsupported"]
        answered = count - sum(matrix[key]["abstain"] for key in LABELS)
        false_calls = sum(negatives.values()) - negatives["abstain"]
        extra = {
            "selected": answered,
            "coverage": answered / count,
            "accuracyWhenSelected": correct / answered if answered else None,
            "unsupported": sum(negatives.values()),
            "falseCalls": false_calls,
            "unsupportedAbstentionRate": negatives["abstain"] / sum(negatives.values()),
            "precisionAcrossAllCalls": correct / (answered + false_calls)
            if answered + false_calls
            else None,
        }
    return {
        **extra,
        "correct": correct,
        "count": count,
        "accuracy": correct / count,
        "macroF1": sum(f1) / len(f1),
        "confusion": matrix,
    }


def on_android(serial, model, queries, policy):
    sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "sdks/tests"))
    from android_fixture import instrument

    adb = ["adb", "-s", serial]
    emulator = (
        subprocess.check_output(
            [*adb, "shell", "getprop", "ro.kernel.qemu"], timeout=30
        ).strip()
        == b"1"
    )

    def payload(directory):
        config = {
            "modelPath": str(directory / "model.gguf"),
            "ggufAcceleration": policy,
        }
        requests = [{"op": "device"}, dict(op="gguf.probe", **config)]
        requests.extend({**q, **config} for q in queries)
        return "".join(json.dumps(q) + "\n" for q in requests).encode()

    out = instrument(
        adb, {"model.gguf": model}, "KotlinParityTest", requests=payload, timeout=1800
    )
    device, placement, *calls = [json.loads(line) for line in out.splitlines()]
    if placement["provider"] != policy or (
        policy == "vulkan" and placement["offloadedLayers"] <= 0
    ):
        raise ValueError("Unexpected provider placement")
    return {"device": device, "emulator": emulator, "placement": placement}, calls


def evaluate(driver, model, records, kind, serial=None, policy="cpu", train=None):
    environment = {}

    def invoke(queries):
        if serial:
            info, calls = on_android(serial, model, queries, policy)
            environment.update(info)
            return calls
        process = subprocess.run(
            [driver],
            text=True,
            input="".join(json.dumps(q) + "\n" for q in queries),
            stdout=subprocess.PIPE,
            timeout=1800,
            check=True,
        )
        return [json.loads(line) for line in process.stdout.splitlines()]

    texts, truth = zip(*records)
    if kind == "embed":
        vectors = invoke(
            [
                {"op": "embed", "modelPath": str(model), "text": text}
                for text in [*LABELS.values(), *texts]
            ]
        )
        if any(
            len(v) != 384 or not math.isclose(sum(x * x for x in v), 1.0, abs_tol=1e-3)
            for v in vectors
        ):
            raise ValueError("Expected 384 normalized values")
        templates = dict(zip(LABELS, vectors))
        guesses = [
            max(
                templates,
                key=lambda k: sum(x * y for x, y in zip(templates[k], vector)),
            )
            for vector in vectors[len(LABELS) :]
        ]
    else:
        tools = [
            {
                "name": name,
                "description": description,
                "parameters": {"type": "object", "properties": {}},
            }
            for name, description in LABELS.items()
        ]
        if kind in ROUTING:
            thresholds = ROUTING[kind]
            # Exercise the default policy by omitting thresholds for semantic.
            config = {"modelPath": str(model)}
            if kind != "semantic":
                config.update(thresholds)
            if kind == "examples":
                config.update(examples(train))
                environment["trainSha256"] = TRAIN_SHA
                environment["positiveExamples"] = sum(map(len, config["examples"].values()))
                environment["negativeExamples"] = len(config["negativeExamples"])
            environment["thresholds"] = thresholds
            options = {"toolRouting": config, "intraOpNumThreads": 2}
        else:
            options = {
                "modelPath": str(model),
                "toolChoice": "required",
                "maxTokens": 48,
            }
        calls = invoke(
            [
                {"op": "chat.tools", "prompt": text, "tools": tools, **options}
                for text in texts
            ]
        )
        guesses = []
        for call in calls:
            if kind in ROUTING and call is None:
                guesses.append(None)
            elif (
                isinstance(call, dict)
                and call.get("arguments") == {}
                and call.get("name") in LABELS
            ):
                guesses.append(call["name"])
            else:
                raise ValueError("Unexpected routing response")
    graph = model if model.is_file() else model / "model_quantized.onnx"
    digest = hashlib.sha256()
    with graph.open("rb") as f:
        for chunk in iter(lambda: f.read(1048576), b""):
            digest.update(chunk)
    return dict(
        dataset="Banking77",
        testSha256=SHA,
        method=kind,
        model=model.name,
        weightSha256=digest.hexdigest(),
        **environment,
        **metrics(truth, guesses),
    )


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--csv", type=Path, required=True)
    p.add_argument("--train", type=Path)
    target = p.add_mutually_exclusive_group(required=True)
    target.add_argument("--driver", type=Path)
    target.add_argument("--android-serial")
    p.add_argument("--policy", choices=["cpu", "vulkan"], default="cpu")
    p.add_argument("--model", type=Path, required=True)
    p.add_argument("--method", choices=["embed", "chat.tools", *ROUTING], required=True)
    args = p.parse_args()
    if (args.method == "examples") != (args.train is not None):
        p.error("--train must be supplied only for --method examples")
    if args.android_serial and args.method != "chat.tools":
        p.error("Android routing requires --method chat.tools")
    if args.policy == "vulkan" and not args.android_serial:
        p.error("Vulkan requires --android-serial")
    print(
        json.dumps(
            evaluate(
                args.driver.resolve() if args.driver else None,
                args.model.resolve(),
                inputs(args.csv, args.method in ROUTING),
                args.method,
                args.android_serial,
                args.policy,
                args.train,
            ),
            indent=2,
        )
    )
