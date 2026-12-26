"""Install parity assets with Apache-licensed Kokoro speech. MMS is an opt-in evaluation fixture."""
import argparse
from pathlib import Path
import subprocess
import sys
import tempfile
from cdn import checksum, install_defaults

HERE = Path(__file__).resolve().parent
BENCH = HERE.parents[1] / 'dist/benchmarks'


def bert():
    for line in (HERE / 'bert.sha256').read_text().splitlines():
        expected, asset = line.split()
        path = BENCH / asset
        if path.is_file():
            if checksum(path) != expected:
                raise ValueError(f'Unexpected benchmark file {path}, refusing to overwrite it')
            continue
        path.parent.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=path.parent) as temp:
            staged = Path(temp) / 'asset'
            subprocess.run(['curl', '-fsSL', '--retry', '2', '--max-time', '300',
                            'https://cdn.localintelligence.dev/models/' + asset, '-o', staged], check=True)
            if checksum(staged) != expected:
                raise ValueError(f'Unexpected digest for {asset}')
            staged.replace(path)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--defaults', action='store_true', help='Install by model ID for --cdn-models parity')
    args = parser.parse_args()
    bert()
    if args.defaults:
        from audio import fetch as audio
        from language.fetch import fetch_embeddings
        from vision import fetch as vision
        install_defaults(BENCH.parent / 'parity/defaults')
        fetch_embeddings()
        audio.install(audio.ROOT, audio.TEST_FILES)
        vision.ROOT.mkdir(parents=True, exist_ok=True)
        for image in vision.TEST_IMAGES:
            vision.download_test_image(*image)
    else:
        for profile in ['language', 'vision', 'audio', 'chat']:
            subprocess.run([sys.executable, HERE / profile / 'fetch.py'], check=True)
