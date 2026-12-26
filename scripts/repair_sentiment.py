# /// script
# requires-python = ">=3.10,<3.13"
# dependencies = ["onnx==1.17.0", "onnxruntime==1.20.1", "numpy<2"]
# ///
"""Prepare and verify the external weights for this specific SST-2 CDN export.
Run with uv run --python 3.11 scripts/repair_sentiment.py. No upload is performed.
"""
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
from subprocess import run

import numpy as np
import onnx
import onnxruntime as ort

CDN = "https://cdn.localintelligence.dev/models/distilbert-sst2/latest"
UPSTREAM = ("https://huggingface.co/distilbert/distilbert-base-uncased-finetuned-sst-2-english/"
            "resolve/714eb0fa89d2f80546fda750413ed43d93601a13/onnx")
OUTPUT = Path(__file__).resolve().parents[1] / "dist/model-repair/distilbert-sst2/latest"


def fetch(url, dest, digest):
    run(["curl", "-fsSL", "--retry", "2", "--max-time", "180", url, "-o", str(dest)], check=True)
    if sha256(dest.read_bytes()).hexdigest() != digest:
        raise ValueError(f"Unexpected contents for {url}. Refusing to combine different exports.")


def matrices(graph):
    # Both pinned exports traverse the six attention and FFN weights in
    # q, k, v, out, lin1, lin2 order per layer. Bias tensors retain names.
    names = {t.name for t in graph.initializer}
    order = [node.input[1] for node in graph.node
             if node.op_type == "MatMul" and node.input[1] in names]
    if len(order) != 36:
        raise ValueError("Unexpected transformer layout")
    return order


def assemble(source, target, weights):
    old = onnx.load(source).graph
    new = onnx.load(target, load_external_data=False).graph
    tensors = {t.name: t for t in old.initializer}
    # The source graph generates positions dynamically. The target stores them.
    tensors["distilbert.embeddings.position_ids"] = onnx.numpy_helper.from_array(
        np.arange(512, dtype=np.int64).reshape(1, 512))
    aliases = dict(zip(matrices(new), matrices(old), strict=True))
    with weights.open("wb") as file:
        for tensor in new.initializer:
            if not tensor.external_data:
                continue
            meta = {item.key: item.value for item in tensor.external_data}
            key = aliases.get(tensor.name, tensor.name.removeprefix("model."))
            original = tensors[key]
            if (original.dims != tensor.dims or original.data_type != tensor.data_type
                    or len(original.raw_data) != int(meta["length"])
                    or meta["location"] != weights.name):
                raise ValueError(f"Incompatible tensor {key}")
            file.seek(int(meta["offset"]))
            file.write(original.raw_data)


def verify(source, target, vocab):
    sessions = [ort.InferenceSession(str(path), providers=["CPUExecutionProvider"])
                for path in (source, target)]
    ids = {w: i for i, w in enumerate(vocab.read_text().splitlines())}
    for text in ("i love this movie", "i hate this movie", "it was a very good day .",
                 "this is the worst product ever", "the weather is cloudy today"):
        tokens = [ids[w] for w in ["[CLS]", *text.split(), "[SEP]"]]
        values = np.zeros((1, 512), dtype=np.int64)
        values[0, :len(tokens)] = tokens
        inputs = {"input_ids": values, "attention_mask": (values != 0).astype(np.int64)}
        old, new = [session.run(["logits"], inputs)[0] for session in sessions]
        np.testing.assert_allclose(new, old, rtol=1e-4, atol=1e-4)


def main():
    OUTPUT.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=OUTPUT) as tmp:
        folder = Path(tmp)
        source, target = folder / "source.onnx", folder / "model.onnx"
        weights, vocab = folder / "model.onnx.data", folder / "vocab.txt"
        fetch(f"{CDN}/model.onnx", target, "15f5b19ab18e53920f6c16f7d3ff856e6c28e18f03bc001024de83010a1ec03e")
        fetch(f"{CDN}/vocab.txt", vocab, "07eced375cec144d27c900241f3e339478dec958f92fddbc551f295c992038a3")
        fetch(f"{UPSTREAM}/model.onnx", source, "252cf7048af94a1599019fef35961b2bd3d6db13df0b0a4b032b92baeae31939")
        assemble(source, target, weights)
        verify(source, target, vocab)
        print(f"Verified five samples. SHA-256 {sha256(weights.read_bytes()).hexdigest()}")
        print(weights.replace(OUTPUT / weights.name))


if __name__ == "__main__":
    main()
