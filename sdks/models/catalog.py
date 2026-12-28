"""Generate the Rust crate's offline inventory from the reviewed SDK assets."""
import json
from pathlib import Path
import cdn
from language.fetch import MODELS
from vision.fetch import CLIP, CLIP_FILES, CLIP_ID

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
    return models


if __name__ == '__main__':
    CATALOG.write_text(json.dumps(catalog(), indent=2) + '\n')
