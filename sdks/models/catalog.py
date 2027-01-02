"""Generate the Rust crate's offline inventory from the reviewed SDK assets."""
import json
from pathlib import Path
import cdn
from language.fetch import MODELS
from vision.fetch import CLIP, CLIP_FILES, CLIP_ID, SMOLVLM, SMOLVLM_FILES

HERE = Path(__file__).resolve().parent
CATALOG = HERE.parents[1] / 'rust/sdk/src/catalog.json'
# Legacy metadata predates package manifests. Sizes match the reviewed CDN files.
LEGACY = {
    'bert-small-pii': ('pii', 'BERT Small PII', 681, 38461, 114151424, 370),
    'distilbert-sst2': ('sentiment', 'DistilBERT SST-2', 309, 55588, 267827200, 30),
    'minilm-l6-v2': ('semantic-search', 'MiniLM Android', 221, 45261916, 0, 0),
}


def catalog():
    hashes = {path: sha for sha, path in (line.split() for line in (HERE / 'cdn.sha256').read_text().splitlines())}
    models = []
    for model_id in sorted({path.split('/')[1] for path in hashes}):
        if model_id in LEGACY:
            op, name, metadata, graph, weights, labels = LEGACY[model_id]
            sizes = {'metadata.json': metadata, 'vocab.txt': 231508, 'LICENSE.txt': 11358,
                     'NOTICE.txt': (HERE.parents[1] / 'libs/core/model-notices' / (model_id + '.txt')).stat().st_size}
            if weights:
                sizes.update({'model.onnx': graph, 'model.onnx.data': weights, 'labels.json': labels})
            else:
                sizes['android.tflite'] = graph
        else:
            manifest = (HERE / 'audio/kokoro/uint8.json' if model_id == 'kokoro-82m-v1-uint8'
                        else cdn.manifest_path(model_id))
            meta = json.loads(manifest.read_text())
            op = 'speech' if model_id.startswith('kokoro-') else meta['task']
            name = meta['name']
            sizes = {k: v['size_bytes'] for k, v in meta['files'].items()}
            sizes['metadata.json'] = manifest.stat().st_size
        files = {f: [n, hashes.pop(f'models/{model_id}/latest/{f}')] for f, n in sorted(sizes.items())}
        models.append(dict(id=model_id, operation=op, name=name, files=files))
    if hashes:
        raise ValueError(f'Uncatalogued model assets: {list(hashes)}')
    # Portable ONNX embeddings are distinct from the Android-only TFLite model.
    base, checksums = MODELS['minilm']
    sizes = {'onnx/model_quantized.onnx': 22972370, 'vocab.txt': 231508}
    models.append(dict(id='minilm-onnx', operation='embed', name='MiniLM ONNX', base=base,
                       files={name: [sizes[name], digest] for name, digest in checksums.items()}))
    sizes = {'onnx/vision_model_quantized.onnx': 89117001, 'onnx/text_model_quantized.onnx': 64504507,
             'tokenizer.json': 2224119}
    models.append(dict(id=CLIP_ID, operation='vision.embed', name='CLIP ViT-B/32 INT8', base=CLIP,
                       files={name: [sizes[name], digest] for name, digest in CLIP_FILES.items()}))
    # Apache-2.0. Same tokenizer and template as the compact CDN package.
    models.append(dict(
        id='smollm2-360m-instruct-int8', operation='chat', name='SmolLM2 360M Instruct INT8',
        base='https://huggingface.co/HuggingFaceTB/SmolLM2-360M-Instruct/resolve/a10cc1512eabd3dde888204e902eca88bddb4951',
        files={
            'onnx/model_quantized.onnx': [364564671, '57987a3a24dc34ad2cb5e7e566840ccaece095e35a24ae4fc5b3086c7ddd6918'],
            'tokenizer.json': [2104556, '9ca9acddb6525a194ec8ac7a87f24fbba7232a9a15ffa1af0c1224fcd888e47c'],
        }))
    models.append(dict(
        id='smollm2-1.7b-instruct-int8', operation='chat', name='SmolLM2 1.7B Instruct INT8',
        base='https://huggingface.co/HuggingFaceTB/SmolLM2-1.7B-Instruct/resolve/31b70e2e869a7173562077fd711b654946d38674',
        files={
            'onnx/model_quantized.onnx': [1714119846, 'b1110061268f161512c234c4d43cd9dbe61eeb1454e9b94b652edf4de55ae51c'],
            'tokenizer.json': [2104556, '9ca9acddb6525a194ec8ac7a87f24fbba7232a9a15ffa1af0c1224fcd888e47c'],
        }))
    # Single-file GGUF packages from the publisher (Apache-2.0). Opt-in only.
    models.append(dict(
        id='qwen2.5-0.5b-instruct-q4_k_m', operation='chat', name='Qwen2.5 0.5B Instruct Q4_K_M',
        base='https://huggingface.co/Qwen/Qwen2.5-0.5B-Instruct-GGUF/resolve/9217f5db79a29953eb74d5343926648285ec7e67',
        files={'qwen2.5-0.5b-instruct-q4_k_m.gguf': [
            491400032, '74a4da8c9fdbcd15bd1f6d01d621410d31c6fc00986f5eb687824e7b93d7a9db']}))
    models.append(dict(
        id='qwen3-0.6b-q8_0', operation='chat', name='Qwen3 0.6B Q8_0',
        base='https://huggingface.co/Qwen/Qwen3-0.6B-GGUF/resolve/23749fefcc72300e3a2ad315e1317431b06b590a',
        files={'Qwen3-0.6B-Q8_0.gguf': [
            639446688, '9465e63a22add5354d9bb4b99e90117043c7124007664907259bd16d043bb031']}))
    # Opt-in third-party conversion. Pin the exact bytes used for mobile tests.
    models.append(dict(
        id='smollm2-135m-instruct-q4_k_m', operation='chat', name='SmolLM2 135M Instruct Q4_K_M',
        base='https://huggingface.co/bartowski/SmolLM2-135M-Instruct-GGUF/resolve/09816acd5d99df7be770d85ea30822623dab342c',
        files={'SmolLM2-135M-Instruct-Q4_K_M.gguf': [
            105454432, '2e8040ceae7815abe0dcb3540b9995eaa1fa0d2ca9e797d0a635ae4433c68c2d']}))
    # The projector is coupled to this revision and verified with the text model.
    sizes = {'SmolVLM-256M-Instruct-Q8_0.gguf': 175054528,
             'mmproj-SmolVLM-256M-Instruct-Q8_0.gguf': 103769856}
    models.append(dict(
        id='smolvlm-256m-instruct-q8_0', operation='vision.chat', name='SmolVLM 256M Instruct Q8_0',
        base=SMOLVLM, files={name: [sizes[name], digest] for name, digest in SMOLVLM_FILES.items()}))
    return models


if __name__ == '__main__':
    CATALOG.write_text(json.dumps(catalog(), indent=2) + '\n')
