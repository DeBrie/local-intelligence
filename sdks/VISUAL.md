# Local image search, vision-language and image generation

## Search images by text or another image

Use `vision.embed` in a source build with the Rust `vision` feature. It returns a JSON array of 512 numbers with unit L2 norm. Pass exactly one of `imagePath` and `text`. The paired CLIP encoders put both inputs in the same vector space. Use cosine similarity to rank results. Scores are relative to the query and collection, so calibrate any cutoff with your own examples.

### Try the sample photos

Install the Python SDK from this checkout. The explicit setup command downloads and verifies [CLIP ViT-B/32 INT8](https://huggingface.co/Xenova/clip-vit-base-patch32/tree/6b7c523703ae26e39be4b03774966f8571c7f523) (156 MB). It is separate from the seven default models. The [example](examples/image_search.py) runs offline after setup.

```sh
python3 -m pip install './rust/sdk[onnx]'
local-intelligence setup vision.embed --root ./models
python3 sdks/examples/image_search.py embed --image apps/playground/samples/retriever.jpg
python3 sdks/examples/image_search.py index photos.sqlite apps/playground/samples/retriever.jpg apps/playground/samples/ticket.png
python3 sdks/examples/image_search.py search photos.sqlite --text "a train ticket"
python3 sdks/examples/image_search.py search photos.sqlite --image apps/playground/samples/retriever.jpg
```

The example uses absolute file paths as IDs, so repeating `index` updates those entries. For large collections, submit small groups of paths at a time. Keep the database private. It contains the paths and embeddings. The sample stores no image bytes.

### Use the SDK directly

All native SDK bindings accept the same requests. This Node.js example uses the model directory from setup and the same index settings as the Python example. Build with `retrieval` as well as `vision` to use the SQLite vector store.

```ts
import { execute } from '@local-intelligence/sdk';

const clip = { op: 'vision.embed', modelRoot: './models' } as const;
const index = {
  databasePath: 'photos.sqlite', tableName: 'photos',
  modelId: 'clip-vit-base-patch32-int8', revision: '6b7c5237',
  preprocessing: 'clip-center-v1', embeddingDimensions: 512,
};
const imagePath = '/photos/dog.jpg';
const embedding = execute({ ...clip, imagePath });
execute({ op: 'vector.upsert', ...index, entries: [{ id: imagePath, embedding }] });

const query = execute({ ...clip, text: 'a golden retriever' });
const hits = execute({ op: 'vector.search', ...index, embedding: query, limit: 5 });
console.log(hits);
```

Use a dedicated table for each model revision and preprocessing method. Rebuild the index if either changes. The regular `embed` operation uses MiniLM for text search and cannot query CLIP vectors.

- Use local JPEG or PNG files up to 24 megapixels and 8,192 pixels per side. The SDK applies EXIF orientation, takes a square centre crop, resizes it to 224 × 224 with bicubic interpolation and applies CLIP RGB normalization. Subjects near the edges can fall outside the crop.
- Use short descriptive phrases. Input is limited to 4,096 UTF-8 bytes and 75 content tokens. Overlong queries and reserved CLIP tokens return errors.
- Use `modelRoot` for the managed package. For a custom installation, pass `modelPath` pointing to the directory containing `vision_model_quantized.onnx` for images and `text_model_quantized.onnx` plus `tokenizer.json` for queries. Keep the files from the same revision.
- Inference loads each encoder on first use. Process images sequentially to reuse the session. `model.load` prepares both encoders, `model.status` reports loaded if either is resident, and `model.unload` releases both.

## Ask about an image with the native SDK

Build the Rust SDK with the `vlm` feature or use `LI_MOBILE_VLM=1` with the [mobile build](../rust/mobile/README.md#optional-gguf-chat). The mobile option enables GGUF on iOS and 64-bit Android. The regular portable build omits llama.cpp. Check `backends.visionChat` in [model.compatibility](MODELS.md#check-compatibility-before-installing) before offering photo questions.

```json
{
  "op": "vision.chat",
  "modelPath": "/models/SmolVLM-256M-Instruct-Q8_0.gguf",
  "projectorPath": "/models/mmproj-SmolVLM-256M-Instruct-Q8_0.gguf",
  "imagePath": "/photos/dog.jpg",
  "prompt": "What animal is in this photo? Answer in a single word.",
  "maxTokens": 10
}
```

Use a trusted model with a chat template and its matching projector. The request reads one local image selected by the app, returns text and supports the SDK streaming callback. The host owns camera access and frame selection. Use a worker thread. Generation accepts 1–4,096 tokens and must fit alongside the prompt and projected image in at most 8,192 context tokens. React Native exposes `describeImage` from the chat package.

To reproduce the offline test, put the two Q8 files from [SmolVLM 256M Instruct GGUF](https://huggingface.co/ggml-org/SmolVLM-256M-Instruct-GGUF/tree/b9e4379657e1450d04d02eec8e345667265b0a00) (Apache 2.0) in a trusted directory. Prepare the [vision fixtures](tests/README.md) and SmolLM2-135M Q4_K_M GGUF first. The test exercises a synthetic LoRA adapter, restores base outputs and checks streamed photo answers and cancellation.

```sh
python3 sdks/models/vision/fetch.py --smolvlm-only
cargo build --locked --manifest-path rust/Cargo.toml -p local-intelligence-sdk --features full,vlm --example parity
python3 sdks/tests/gguf.py --vision dist/parity/vision/smolvlm
```

## Python adapters

These optional Python APIs run PyTorch on the host. Neither Python extra installs model files. Supply a trusted local model directory, including its configuration, tokenizer, processors and safetensors weights. Review the model licence before distribution. The loaders request local files only.

## Ask about an image

Build the `vlm` extra from this checkout with `python3 -m pip install './rust/sdk[vlm]'` at the repository root.

The adapter accepts Idefics3 models with an image chat template. We tested the [SmolVLM 256M Instruct checkpoint](https://huggingface.co/HuggingFaceTB/SmolVLM-256M-Instruct/tree/d039ab0d4b9311b617e8ffec1d06c8464364aeb3) (Apache 2.0) with Python 3.11 on macOS arm64. Use the files at the root of that revision, including `model.safetensors` (513 MB). The ONNX subdirectory is unnecessary.

```python
from local_intelligence_sdk.visual import VisionLanguageModel

model = VisionLanguageModel("./models/smolvlm")
print(model.ask("./photo.jpg", "What animal is in the image?", max_tokens=50))
```

Use one local JPEG, PNG or WebP frame of up to 16 megapixels. Questions can contain up to 4,096 characters. The generation limit is 1–512 tokens. Check answers against the image before relying on them.

## Generate an image

Build the `diffusion` extra from this checkout with `python3 -m pip install './rust/sdk[diffusion]'`. Use a local [Diffusers directory](https://huggingface.co/docs/diffusers/using-diffusers/loading) with `StableDiffusionPipeline` in `model_index.json`, including the text encoder, tokenizer, scheduler, U-Net, VAE and any configured safety components. Single-file checkpoints and custom pipelines are unsupported.

The trained test fixture uses the [safetensors conversion](https://huggingface.co/segmind/tiny-sd/tree/3d25de3e8d5aacf94ce91176f204e6d11d120315) of [Segmind Tiny-SD](https://huggingface.co/segmind/tiny-sd) (1.06 GB). Its CreativeML Open RAIL-M licence includes use restrictions. Review those terms before use. This revision has no safety checker. Use the JSON files, tokenizer assets and `.safetensors` files, omitting `.bin` files.

```python
from local_intelligence_sdk.visual import ImageGenerator

generator = ImageGenerator("./models/stable-diffusion")
image = generator.generate("Watercolour of a lighthouse at dawn", seed=7, steps=25)
with open("lighthouse.png", "xb") as output:
    image.save(output, format="PNG")
```

Generation returns a PIL image in memory. Width and height default to 512 and must be multiples of 8 from 64 to 1,024. Choose 1–100 steps. A per-call seed isolates requests. Results can vary across hardware and library versions. The adapter raises an error if the pipeline's safety checker flags the output. Some checkpoints supply no safety checker.

Both classes keep model weights in memory for reuse. They default to CPU. Pass a PyTorch device such as `device="cuda"` only on a compatible system. Run inference in a worker to keep an interactive app responsive.

## Run offline tests

With the extras installed and the [vision fixture](models/vision/README.md) available, run this from the checkout.

```sh
HF_HUB_OFFLINE=1 LI_VLM_MODEL=./models/smolvlm LI_DIFFUSION_TEST=1 \
  LI_DIFFUSION_MODEL=./models/stable-diffusion \
  python3 rust/sdk/tests/test_visual.py
```

The vision-language test asks about the dog fixture. One image test builds a miniature random-weight diffusion pipeline locally to exercise loading, output dimensions and repeatability. A second test uses trained weights to check for a nonblank 256-pixel image. These checks do not evaluate image quality. All inference tests block Python socket connections.
