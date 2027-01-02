"""Optional local sentence ranking for assisted review. Never changes strict answers."""

from __future__ import annotations

import hashlib
import multiprocessing
import re
from concurrent.futures import ProcessPoolExecutor
from functools import lru_cache
from pathlib import Path

CHECKPOINTS = {
    "paraphrase-multilingual-MiniLM-L12-v2": (
        "model_int8.onnx",
        "d6ea442ff6a891daefed7c83b2f596fc5dc66bf697e4d006236f64f34bbcf4c8",
        "b60b6b43406a48bf3638526314f3d232d97058bc93472ff2de930d43686fa441",
    ),
    "qnli-electra-base": (
        "model_qint8_arm64.onnx",
        "7e9ab1c954aa56d216a3c749b6b9d55b17ac9001b0d7f71241e186fe681dfe36",
        "d241a60d5e8f04cc1b2b3e9ef7a4921b27bf526d9f6050ab90f9267a1f9e5c66",
    ),
    "roberta-base-squad2-ONNX": (
        "model_int8.onnx",
        "b573474247f705a1d0bd21997e690d8b7f8bc4379066fc11498bcdd08f735b6b",
        "2bb1a22cfbe25b8e5a232b7fc4d7fc5073923b45724a5f813b00811bb6620f66",
    ),
    "nli-deberta-v3-small": (
        "model_qint8_arm64.onnx",
        "a1da6815c8da542d16381c7d84892d409b4b6604d655bb3054ecb15dd8714e6e",
        "5124ef2ead1a10a717703bc436de7f353da76d6340e4587719b42b1693707964",
    ),
}


class _TooLong(ValueError):
    pass


class _Model:
    def __init__(self, path):
        import onnxruntime as ort
        from tokenizers import Tokenizer

        graph, weights, vocabulary = CHECKPOINTS[path.name]
        for name, digest in [(graph, weights), ("tokenizer.json", vocabulary)]:
            if hashlib.sha256((path / name).read_bytes()).hexdigest() != digest:
                raise ValueError(f"Unexpected checkpoint {path / name}")
        self.tokenizer = Tokenizer.from_file(str(path / "tokenizer.json"))
        opts = ort.SessionOptions()
        opts.intra_op_num_threads = 2
        self.session = ort.InferenceSession(str(path / graph), opts, providers=["CPUExecutionProvider"])

    def run(self, text, pair=None):
        import numpy as np

        tokens = self.tokenizer.encode(text, pair)
        if len(tokens.ids) > 256:
            raise _TooLong("Sentence pair exceeds the review token limit")
        inputs = {
            "input_ids": tokens.ids,
            "attention_mask": tokens.attention_mask,
            "token_type_ids": tokens.type_ids,
        }
        feed = {x.name: np.array([inputs[x.name]], dtype=np.int64) for x in self.session.get_inputs()}
        outputs = [x[0] for x in self.session.run(None, feed)]
        if not all(np.isfinite(x).all() for x in outputs):
            raise ValueError("Non-finite model output")
        return tokens, outputs

    def vector(self, text):
        import numpy as np

        _, (states,) = self.run(text)
        pooled = states.mean(axis=0)
        norm = np.linalg.norm(pooled)
        if not norm:
            raise ValueError("Empty sentence embedding")
        return pooled / norm


def _span_margin(tokens, outputs, sentence):
    """Compare the best contiguous context span with the reader's no-answer logit."""
    start, end = outputs
    context = [i for i, seq in enumerate(tokens.sequence_ids) if seq == 1]
    best, i, j = max((start[i] + end[j], i, j) for i in context for j in context if i <= j < i + 32)
    answer = sentence[tokens.offsets[i][0] : tokens.offsets[j][1]].strip()
    return float(best - (start[0] + end[0])), answer


class _EvidenceModels:
    """Load four pinned ONNX checkpoints from local directories for assisted review."""

    def __init__(self, path: Path):
        self.encoder, self.nli, self.reader, self.entail = (_Model(Path(path) / name) for name in CHECKPOINTS)

    def rank(self, question, sources, vectors):
        import numpy as np

        similarity = vectors @ self.encoder.vector(question)
        hits = []
        for i in np.argsort(-similarity, kind="stable")[:3]:
            sentence = sources[i][2]
            _, (logits,) = self.nli.run(question, sentence)
            margin, phrase = _span_margin(*self.reader.run(question, sentence), sentence)
            hits.append((float(logits[0]) + margin, sources[i], phrase))
        rank, source, answer = max(hits, key=lambda x: x[0])
        _, (v,) = self.entail.run(source[2], f"{question} {answer}.")
        # Model classes in checkpoint order: contradiction, entailment, neutral.
        support = float(v[1] - max(v[0], v[2]))
        return {"source": source, "rank": rank, "support": support, "top3": [h[1] for h in hits]}

    def highlight(self, question: str, passages: list[dict]):
        """Return at most one additional verbatim suggestion within the supplied passages."""
        import numpy as np

        sources = []
        if not question.strip() or len(question) > 1024:
            return None
        for hit in passages[:3]:
            for sentence in re.split(r"(?<=[.!?])\s+", hit["text"].strip())[:12]:
                if (
                    sentence
                    and len(sentence) <= 512
                    and sentence.endswith((".", "!", "?"))
                    and not re.search(r"[\[<【]|\*{3}|█{3}|xxxx", sentence, re.IGNORECASE)
                ):
                    sources.append([hit["id"], hit["metadata"]["page"], sentence])
        if not sources:
            return None
        try:
            vectors = np.stack([self.encoder.vector(s) for _, _, s in sources])
            best = self.rank(question, sources, vectors)
        except _TooLong:
            return None
        # The held-out check includes false positives even at this cutoff.
        if best["rank"] + best["support"] <= 17.351414680480957:
            return None
        doc, page, quote = best["source"]
        return {"id": doc, "metadata": {"page": page}, "text": quote}


@lru_cache(maxsize=1)
def _load(path):
    return _EvidenceModels(path)


def _review(path, question, passages):
    return _load(path).highlight(question, passages)


class EvidenceReviewer:
    """Optional CPU reviewer. Close after use to release the local inference worker."""

    def __init__(self, path: Path):
        # The Python and Rust bindings load separate ONNX runtimes. Keep them out
        # of the same process, particularly on macOS where ObjC classes collide.
        self._path = Path(path).resolve()
        self._pool = ProcessPoolExecutor(max_workers=1, mp_context=multiprocessing.get_context("spawn"))

    def highlight(self, question: str, passages: list[dict]):
        """Suggest one sentence within up to three retrieved passages for human review."""
        if not passages:
            return None
        return self._pool.submit(_review, self._path, question, passages[:3]).result()

    def close(self):
        """Wait for pending review and shut down the inference process."""
        self._pool.shutdown()
