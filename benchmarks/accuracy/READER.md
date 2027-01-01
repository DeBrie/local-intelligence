# Review a possible answer within a search highlight

The optional source feature `reviewModelPath` on `rag.retrieve` highlights a short phrase for a person to check. It requires `reviewSentences: true` and the [recommended-sentence configuration](../../rust/retrieval/README.md#review-a-paraphrase-after-an-abstention). It never changes strict answers or ranking. The reader scores the first hit only when the sentence recommender selects its quote. The recommender skips masked sentences. The reader uses up to 32 contiguous WordPiece tokens and expands subword offsets to whole words. A start and end logit sum must beat the model's no-answer score by at least 9. The reported `review.span.margin` is a raw difference specific to this checkpoint.

## Results and limitations

On [six synthetic English regression sets](holdout/models/review-spans.json), 19 of 222 supported questions produced a phrase within the annotated source sentence and two of 222 unsupported questions also produced a phrase. These labels verify the source document, page and sentence. They cannot establish that the exact phrase answers the question. One unsupported prompt asked about full-size bicycles and received a quantity for another kind of bicycle.

These sets informed the sentence recommender. Two of them also informed the reader cutoff. An exploratory run without the recommendation check and with any positive margin highlighted phrases for 155 of 280 unsupported questions on a different, overlapping set of questions. Do not treat either score as proof of support. Keep the full passage visible.

## Reproduce

Prepare the MiniLM and MS MARCO directories and the parity driver in the [accuracy guide](README.md). The measured run used ONNX Runtime 1.32.0 on an M4 Mac with two CPU threads. Review the [MobileBERT SQuAD v2 checkpoint](https://huggingface.co/onnx-community/mobilebert-uncased-squad-v2-ONNX/tree/a8d7291835b8b6481505577f2aa98db0d3a4f601) and applicable terms before using it. Weights are separate. Using the source CLI, run the following and pass its returned directory to the audit.

```sh
local-intelligence hf onnx-community/mobilebert-uncased-squad-v2-ONNX \
  onnx/model_quantized.onnx vocab.txt --revision a8d7291835b8b6481505577f2aa98db0d3a4f601 \
  --max-bytes 28000000 --root ./models
python3 benchmarks/accuracy/review_spans.py "$READER_DIRECTORY"
```

The audit checks both reader hashes and reconstructs each highlight from the original passage using its UTF-16 offsets. Set `LI_MINILM` and `LI_RERANKER` for alternative fixture locations. The recommendation check depends on the exact encoder and reranker fingerprints. A missing recommendation suppresses the span. No reader is loaded when the option is omitted.
