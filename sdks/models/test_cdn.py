"""Offline checks that CDN-backed fixtures still match the reviewed files."""
import hashlib
import json
from pathlib import Path
import unittest

HERE = Path(__file__).resolve().parent
NOTICES = HERE.parents[1] / 'libs/core/model-notices'
KOKORO = HERE / 'audio/kokoro'


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def checksums(filename):
    return {path: digest for digest, path in
            (line.split() for line in (HERE / filename).read_text().splitlines())}


class ReviewedModels(unittest.TestCase):
    def setUp(self):
        self.inventory = checksums('cdn.sha256')

    def test_sdk_assets_are_reviewed(self):
        assets = checksums('bert.sha256')
        for profile in ('int8', 'uint8'):
            manifest = KOKORO / f'{profile}.json'
            model = json.loads(manifest.read_text())
            prefix = model['id'] + '/latest/'
            assets[prefix + 'metadata.json'] = sha256(manifest)
            for name, file in model['files'].items():
                assets[prefix + name] = file['sha256']
        for path, digest in assets.items():
            with self.subTest(path=path):
                self.assertEqual(self.inventory['models/' + path], digest)

    def test_every_directory_has_reviewed_notices(self):
        directories = {Path(key).parent for key in self.inventory}
        for directory in directories:
            model = directory.parent.name
            with self.subTest(model=model):
                notice = (KOKORO / 'NOTICE.txt' if model.startswith('kokoro-82m-v1-')
                          else NOTICES / f'{model}.txt')
                self.assertEqual(self.inventory[f'{directory.as_posix()}/LICENSE.txt'],
                                 sha256(NOTICES / 'LICENSE.txt'))
                self.assertEqual(self.inventory[f'{directory.as_posix()}/NOTICE.txt'], sha256(notice))


if __name__ == '__main__':
    unittest.main()
