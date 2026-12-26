# CDN model licences

The 26 December 2026 audit covers all five model directories in the `local-intelligence-models` bucket. All five use weights released under [Apache 2.0](https://www.apache.org/licenses/LICENSE-2.0), which allows commercial use and redistribution subject to its conditions. No SDK default needed to change.

| CDN model ID | Use | Verified upstream release | Attribution and changes |
| --- | --- | --- | --- |
| `bert-small-pii` | English PII detection | [Gravitee BERT Small](https://huggingface.co/gravitee-io/bert-small-pii-detection/tree/31a8d0e7e2cbb8fc87f9bca6bf069d62c4760ad4) | [ONNX conversion](https://cdn.localintelligence.dev/models/bert-small-pii/latest/NOTICE.txt) |
| `distilbert-sst2` | English sentiment | [DistilBERT SST-2](https://huggingface.co/distilbert/distilbert-base-uncased-finetuned-sst-2-english/tree/714eb0fa89d2f80546fda750413ed43d93601a13) | [Repacked ONNX weights](https://cdn.localintelligence.dev/models/distilbert-sst2/latest/NOTICE.txt) |
| `minilm-l6-v2` | Android semantic search | [Sentence Transformers all-MiniLM-L6-v2](https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2/tree/c9745ed1d9f207416be6d2e6f8de32d1f16199bf) | [Float16 TFLite conversion](https://cdn.localintelligence.dev/models/minilm-l6-v2/latest/NOTICE.txt) |
| `kokoro-82m-v1-int8` | Default portable speech | [Kokoro v1.0 ONNX](https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX/tree/1939ad2a8e416c0acfeecc08a694d14ef25f2231) | [INT8 and four voices](https://cdn.localintelligence.dev/models/kokoro-82m-v1-int8/latest/NOTICE.txt) |
| `kokoro-82m-v1-uint8` | Alternative portable speech | [Kokoro v1.0 ONNX](https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX/tree/1939ad2a8e416c0acfeecc08a694d14ef25f2231) | [UINT8 and four voices](https://cdn.localintelligence.dev/models/kokoro-82m-v1-uint8/latest/NOTICE.txt) |

## Shipping these files

Give recipients the [full licence](../../libs/core/model-notices/LICENSE.txt), preserve applicable attribution and mark further modifications. Each model directory has `LICENSE.txt` and `NOTICE.txt` next to its weights. Include them with any redistributed model or in the app's third-party notices. The MIT licence for SDK code does not replace these terms.

The audit covers the distributed model files. It does not grant rights to training corpora, trademarks, voice likenesses or endorsements. In particular, the historical PII model lists CoNLL-2003, which draws on [separately licensed Reuters text](https://trec.nist.gov/data/reuters/reuters.html). The [SST-2 dataset card](https://huggingface.co/datasets/stanfordnlp/sst2/blob/main/README.md) lists its dataset licence as unknown. Neither training corpus is on the CDN.

The shared SDK's ONNX embedding model, chat, vision, OCR, transcription and translation fixtures are separate upstream downloads. Platform providers and user-supplied models have their own terms. [MMS-TTS English](audio/README.md) is a non-commercial evaluation option only and is absent from the CDN.

## Verification

The public files were checked against the complete bucket listing. All three WordPiece vocabularies matched their pinned sources byte for byte. Comparing tensor contents, allowing for matrix transposition, matched all 72 PII tensors and all 105 sentiment tensors. The Android export matched all 102 MiniLM encoder tensors after float16 conversion. It omits the original dense pooler and separate position-ID buffer. Both Kokoro packages matched the [INT8](audio/kokoro/int8.json) and [UINT8](audio/kokoro/uint8.json) manifests.

The [SHA-256 inventory](cdn.sha256) records all 37 files, including notices. From the repository root, check a fresh bucket mirror with the following commands. The mirror directory should contain the `models/` prefix.

```bash
inventory="$PWD/sdks/models/cdn.sha256"
cd /path/to/bucket-mirror
shasum -a 256 -c "$inventory"
find . -type f | sed 's|^./||' | LC_ALL=C sort | diff -u <(awk '{print $2}' "$inventory") -
```

A new file or changed digest needs a new review. Confirm the upstream licence at the exact revision and check conversion and attribution requirements before updating the inventory.
