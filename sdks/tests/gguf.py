"""Real, offline GGUF merge isolation, cancellation and optional visual Q&A."""
import argparse
import json
from pathlib import Path
import struct
import subprocess
import tempfile


def adapter(path):
    # A synthetic rank-one update for SmolLM2-135M. Change one projection
    # substantially so accidental reuse of an adapted model is observable.
    def string(text):
        return struct.pack("<Q", len(text)) + text.encode()

    buf = b"GGUF" + struct.pack("<IQQ", 3, 2, 4)
    for key, value in (("general.type", "adapter"), ("general.architecture", "llama"),
                       ("adapter.type", "lora")):
        buf += string(key) + struct.pack("<I", 8) + string(value)
    buf += string("adapter.lora.alpha") + struct.pack("<If", 6, 1)
    for suffix, width, height, offset in (("a", 576, 1, 0), ("b", 1, 576, 576 * 4)):
        buf += string("blk.0.attn_output.weight.lora_" + suffix)
        buf += struct.pack("<IQQIQ", 2, width, height, 0, offset)
    values = [(i % 19 - 9) / 3 for i in range(1152)]
    path.write_bytes(buf + bytes(-len(buf) % 32) + struct.pack("<1152f", *values))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--driver", default="rust/target/debug/examples/parity")
    parser.add_argument("--model", default="dist/benchmarks/smollm2-135m-instruct-q4_k_m.gguf")
    parser.add_argument("--vision", type=Path, help="Directory with SmolVLM Q8 model and projector")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as folder:
        path = Path(folder) / "adapter.gguf"
        adapter(path)
        base = dict(op="chat", modelPath=args.model, prompt="What is the capital of France?", maxTokens=12)
        adapted = dict(base, adapterPath=str(path))
        requests = [dict(op="model.compatibility"), base, adapted, dict(adapted, adapterScale=0), base]
        if args.vision:
            name = "SmolVLM-256M-Instruct-Q8_0.gguf"
            requests.append(dict(op="vision.chat", modelPath=str(args.vision / name),
                                 projectorPath=str(args.vision / ("mmproj-" + name)),
                                 imagePath="dist/parity/vision/dog.jpg", maxTokens=10,
                                 prompt="What animal is in this photo? Answer in a single word."))
        result = subprocess.run([args.driver], text=True, stdout=subprocess.PIPE, check=True,
                                input="".join(json.dumps(row) + "\n" for row in requests), timeout=180)
        report, original, changed, zero_scale, restored, *vision = map(json.loads, result.stdout.splitlines())
        assert report["backends"]["lora"] and "cpu" in report["backends"]["gguf"]
        assert original == restored == zero_scale and changed != original, result.stdout
        if args.vision:
            assert report["backends"]["visionChat"] and "dog" in vision[0].lower(), result.stdout
        print("Adapter, restoration, streaming and cancellation passed", *vision)


if __name__ == "__main__":
    main()
