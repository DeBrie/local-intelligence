# CDN model licences

The 26 December 2026 audit covers all 11 model directories in the `local-intelligence-models` bucket. All 11 use weights released under [Apache 2.0](https://www.apache.org/licenses/LICENSE-2.0), which allows commercial use and redistribution subject to its conditions. The MobileNet package also includes BSD-3-Clause class labels. Keep the BSD text in its notice.

| CDN model ID | Use | Verified upstream release | Attribution and changes |
| --- | --- | --- | --- |
| `bert-small-pii` | English PII detection | [Gravitee BERT Small](https://huggingface.co/gravitee-io/bert-small-pii-detection/tree/31a8d0e7e2cbb8fc87f9bca6bf069d62c4760ad4) | [ONNX conversion](https://cdn.localintelligence.dev/models/bert-small-pii/latest/NOTICE.txt) |
| `distilbert-sst2` | English sentiment | [DistilBERT SST-2](https://huggingface.co/distilbert/distilbert-base-uncased-finetuned-sst-2-english/tree/714eb0fa89d2f80546fda750413ed43d93601a13) | [Repacked ONNX weights](https://cdn.localintelligence.dev/models/distilbert-sst2/latest/NOTICE.txt) |
| `minilm-l6-v2` | Android semantic search | [Sentence Transformers all-MiniLM-L6-v2](https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2/tree/c9745ed1d9f207416be6d2e6f8de32d1f16199bf) | [Float16 TFLite conversion](https://cdn.localintelligence.dev/models/minilm-l6-v2/latest/NOTICE.txt) |
| `kokoro-82m-v1-int8` | Default portable speech | [Kokoro v1.0 ONNX](https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX/tree/1939ad2a8e416c0acfeecc08a694d14ef25f2231) | [INT8 and four voices](https://cdn.localintelligence.dev/models/kokoro-82m-v1-int8/latest/NOTICE.txt) |
| `kokoro-82m-v1-uint8` | Alternative portable speech | [Kokoro v1.0 ONNX](https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX/tree/1939ad2a8e416c0acfeecc08a694d14ef25f2231) | [UINT8 and four voices](https://cdn.localintelligence.dev/models/kokoro-82m-v1-uint8/latest/NOTICE.txt) |
| `mobilenet-v2-12` | `vision.classify` | [MobileNet v2 opset 12](https://github.com/onnx/models/tree/c5cae0f1942c8d7727372c7b1f6b485aa39e4421) | [Package notice](https://cdn.localintelligence.dev/models/mobilenet-v2-12/latest/NOTICE.txt) |
| `opus-mt-en-es-int8` | `translate` | [OPUS-MT English to Spanish INT8](https://huggingface.co/Xenova/opus-mt-en-es/tree/4b002a4c7edd54a7ced58877258b87f7efd3f892) | [Package notice](https://cdn.localintelligence.dev/models/opus-mt-en-es-int8/latest/NOTICE.txt) |
| `pp-ocrv4` | `ocr` | [PP-OCRv4 detection and recognition](https://pypi.org/project/rapidocr-onnxruntime/1.4.4/) | [Package notice](https://cdn.localintelligence.dev/models/pp-ocrv4/latest/NOTICE.txt) |
| `smollm2-135m-instruct-int8` | `chat` | [SmolLM2 135M Instruct INT8](https://huggingface.co/HuggingFaceTB/SmolLM2-135M-Instruct/tree/12fd25f77366fa6b3b4b768ec3050bf629380bac) | [Package notice](https://cdn.localintelligence.dev/models/smollm2-135m-instruct-int8/latest/NOTICE.txt) |
| `wav2vec2-base-960h-int8` | `transcribe` | [Wav2Vec2 Base 960h English INT8](https://huggingface.co/Xenova/wav2vec2-base-960h/tree/a19f851b3d42865797e410752b4c570c871e4825) | [Package notice](https://cdn.localintelligence.dev/models/wav2vec2-base-960h-int8/latest/NOTICE.txt) |
| `yolox` | `vision.detect` | [YOLOX-S](https://github.com/opencv/opencv_zoo/tree/48b10fa505aeb51fbd127fc60a5c660040e823b7) | [Package notice](https://cdn.localintelligence.dev/models/yolox/latest/NOTICE.txt) |

## Shipping these files

Give recipients the [full licence](../../libs/core/model-notices/LICENSE.txt), preserve applicable attribution and mark further modifications. Each model directory has `LICENSE.txt` and `NOTICE.txt` next to its weights. Include them with any redistributed model or in the app's third-party notices. The MIT licence for SDK code does not replace these terms.

The audit covers the distributed model files. It does not grant rights to training corpora, trademarks, voice likenesses or endorsements. In particular, the historical PII model lists CoNLL-2003, which draws on [separately licensed Reuters text](https://trec.nist.gov/data/reuters/reuters.html). The [SST-2 dataset card](https://huggingface.co/datasets/stanfordnlp/sst2/blob/main/README.md) lists its dataset licence as unknown. Neither training corpus is on the CDN.

[Meta Wav2Vec2](https://huggingface.co/facebook/wav2vec2-base-960h/tree/22aad52d435eb6dbaf354bdad9b0da84ce7d6156) and [Helsinki-NLP OPUS-MT](https://huggingface.co/Helsinki-NLP/opus-mt-en-es/tree/5bc4493d463cf000c1f0b50f8d56886a392ed4ab) declare Apache 2.0. Xenova identifies the source models without declaring a separate export licence. The packages use the original terms for mechanically converted object files. The notices identify both revisions and the quantization changes.

The shared SDK's ONNX embedding fixture and test inputs are separate upstream downloads. Platform providers and user-supplied models have their own terms. [MMS-TTS English](audio/README.md) is a non-commercial evaluation option only and is absent from the CDN.

## Verification

The public files were checked against the complete bucket listing. All three WordPiece vocabularies matched their pinned sources byte for byte. Comparing tensor contents, allowing for matrix transposition, matched all 72 PII tensors and all 105 sentiment tensors. The Android export matched all 102 MiniLM encoder tensors after float16 conversion. It omits the original dense pooler and separate position-ID buffer. Both Kokoro packages matched the [INT8](audio/kokoro/int8.json) and [UINT8](audio/kokoro/uint8.json) manifests.

The [new package manifests](manifests) pin the graph, tokenizer, label and notice files. SmolLM2 matched the published graph and tokenizer. The OCR graphs matched [RapidOCR's registry](https://github.com/RapidAI/RapidOCR/blob/7273a2a8f96ec140036b21888f7256e4d035078f/python/rapidocr/default_models.yaml). Both vision graphs matched upstream. Classification labels come from TorchVision and detection labels from OpenCV Zoo. These change two classifier names and six detector names while preserving class order. The Wav2Vec2 and Marian conversions matched the original parameters within quantization precision.

The [SHA-256 inventory](cdn.sha256) records all 71 files, including notices. From the repository root, check a fresh bucket mirror with the following commands. The mirror directory should contain the `models/` prefix.

```bash
inventory="$PWD/sdks/models/cdn.sha256"
cd /path/to/bucket-mirror
shasum -a 256 -c "$inventory"
find . -type f | sed 's|^./||' | LC_ALL=C sort | diff -u <(awk '{print $2}' "$inventory") -
```

A new file or changed digest needs a new review. Confirm the upstream licence at the exact revision and check conversion and attribution requirements before updating the inventory.
