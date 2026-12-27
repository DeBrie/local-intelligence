"""Generate the Rust crate's offline inventory from the reviewed SDK assets."""
import json
from pathlib import Path
import cdn
from language.fetch import MODELS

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
    return models


if __name__ == '__main__':
    CATALOG.write_text(json.dumps(catalog(), indent=2) + '\n')
