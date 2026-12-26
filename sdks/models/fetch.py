"""Install parity assets with Apache-licensed Kokoro speech. MMS is an opt-in evaluation fixture."""
import hashlib
from pathlib import Path
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
BENCH = HERE.parents[1] / 'dist/benchmarks'


def checksum(path):
    digest = hashlib.sha256()
    with path.open('rb') as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b''):
            digest.update(chunk)
    return digest.hexdigest()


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
    bert()
    for profile in ['language', 'vision', 'audio', 'chat']:
        subprocess.run([sys.executable, HERE / profile / 'fetch.py'], check=True)
