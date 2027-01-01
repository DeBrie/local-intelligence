"""Stage the static playground from the same verified fixtures as the SDK tests."""
import argparse
import base64
import json
from pathlib import Path
from shutil import copyfile, copytree
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
WEB = ROOT / 'sdks/web'
MODULES = WEB / 'node_modules'
EXTRAS = MODULES / '.tests'
PARITY = ROOT / 'dist/parity'
OUTPUT = ROOT / 'dist/site'
sys.path.insert(0, str(ROOT / 'sdks/models'))
from cdn import DEFAULTS, install_defaults
from language.fetch import fetch_embeddings
from audio.fetch import TEST_FILES, install
from vision.fetch import TEST_IMAGES, download_test_image


def stage(site):
    copytree(ROOT / 'docs/site/public', site)
    # Chrome also reads the favicon for media playback while offline.
    icon = base64.b64encode((site / 'mark.svg').read_bytes()).decode()
    html = site / 'index.html'
    html.write_text(html.read_text().replace('href="./mark.svg"', f'href="data:image/svg+xml;base64,{icon}"'))
    for name in json.loads((WEB / 'package.json').read_text())['files']:
        if name.endswith('.mjs'):
            (site / 'sdk').mkdir(exist_ok=True)
            copyfile(WEB / name, site / 'sdk' / name)
    copyfile(WEB / 'LICENSE', site / 'sdk/LICENSE.txt')

    for folder, runtime, script in [
        ('ort', MODULES / 'onnxruntime-web', 'ort.webgpu.min.mjs'),
        ('transformers', EXTRAS / 'transformers', 'transformers.min.js'),
    ]:
        dest = site / folder
        dest.mkdir()
        backend = 'asyncify' if folder == 'ort' else 'jsep'
        stem = f'ort-wasm-simd-threaded.{backend}'
        copyfile(runtime / 'dist' / (stem + '.mjs'), dest / 'factory.mjs')
        copyfile(ROOT / 'docs/site/wasm-loader.mjs', dest / (stem + '.mjs'))
        for name in [script, stem + '.wasm']:
            copyfile(runtime / 'dist' / name, dest / name)
    copyfile(EXTRAS / 'transformers/LICENSE', site / 'transformers-LICENSE.txt')
    # Copy only the pinned English G2P source, the dictionary and its notices.
    for line in (WEB / 'fixtures.sha256').read_text().splitlines():
        name = line.split()[1]
        if name.startswith('headtts/'):
            (site / name).parent.mkdir(parents=True, exist_ok=True)
            copyfile(EXTRAS / name, site / name)
    dictionary = 'headtts/dictionaries/en-us.txt'
    sizes = {dictionary: (site / dictionary).stat().st_size}
    for task in ['chat', 'transcribe', 'speech', 'minilm', 'SmolVLM']:
        if task == 'SmolVLM':
            source = EXTRAS / task
            names = [line.split()[1].removeprefix('SmolVLM/') for line in
                     (WEB / 'fixtures.sha256').read_text().splitlines() if 'SmolVLM/' in line]
        elif task == 'minilm':
            source = PARITY / 'language/minilm'
            names = ['model_quantized.onnx', 'vocab.txt']
        else:
            source = PARITY / 'defaults' / DEFAULTS[task]
            names = json.loads((source / 'metadata.json').read_text())['files']
        for name in names:
            if name.endswith('.bin') and name != 'af_heart.bin':
                continue
            path = task + '/' + name
            (site / path).parent.mkdir(parents=True, exist_ok=True)
            copyfile(source / name, site / path)
            if name not in ['NOTICE.txt', 'LICENSE.txt']:
                sizes[path] = (site / path).stat().st_size
    (site / 'sizes.mjs').write_text('export default ' + json.dumps(sizes, indent=2) + ';\n')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--test-fixtures', action='store_true', help='Also prepare the Chrome test inputs outside the site')
    if parser.parse_args().test_fixtures:
        install(PARITY / 'audio', TEST_FILES)
        (PARITY / 'vision').mkdir(parents=True, exist_ok=True)
        download_test_image(*next(item for item in TEST_IMAGES if item[0] == 'dog.jpg'))
    install_defaults(PARITY / 'defaults', ['chat', 'transcribe', 'speech'])
    fetch_embeddings()
    subprocess.run(['bash', WEB / 'prepare-extras.sh'], check=True)
    # Replace only a previously generated site, never publish leftover files.
    with tempfile.TemporaryDirectory(dir=OUTPUT.parent) as tmp:
        staged = Path(tmp) / 'site'
        stage(staged)
        if OUTPUT.exists():
            OUTPUT.rename(Path(tmp) / 'previous')
        staged.rename(OUTPUT)
    print('Preview with python3 -m http.server 8020 --directory dist/site --bind 127.0.0.1')
