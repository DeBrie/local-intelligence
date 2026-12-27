"""Offline checks that CDN-backed fixtures still match the reviewed files."""
import hashlib
import json
from pathlib import Path
import unittest
import cdn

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

    def test_packaged_catalog_matches_reviewed_files(self):
        import catalog
        self.assertEqual(json.loads(catalog.CATALOG.read_text()), catalog.catalog())

    def test_sdk_assets_are_reviewed(self):
        assets = checksums('bert.sha256')
        manifests = [cdn.manifest_path(mid) for mid in cdn.DEFAULTS.values()]
        for manifest in [*manifests, KOKORO / 'uint8.json']:
            model = json.loads(manifest.read_text())
            self.assertEqual(model['license'], 'Apache-2.0')
            prefix = model['id'] + '/latest/'
            assets[prefix + 'metadata.json'] = sha256(manifest)
            for name, file in model['files'].items():
                assets[prefix + name] = file['sha256']
        for path, digest in assets.items():
            with self.subTest(path=path):
                self.assertEqual(self.inventory['models/' + path], digest)

    def test_defaults_are_complete_installable_packages(self):
        self.assertEqual(set(cdn.DEFAULTS), {'chat', 'vision.classify', 'vision.detect', 'ocr',
                                             'speech', 'transcribe', 'translate'})
        self.assertEqual(cdn.DEFAULTS['speech'], 'kokoro-82m-v1-int8')
        for op, mid in cdn.DEFAULTS.items():
            with self.subTest(op=op):
                manifest = json.loads(cdn.manifest_path(mid).read_text())
                self.assertEqual(mid, manifest['id'])
                if op != 'speech':
                    self.assertEqual(op, manifest['task'])
                    self.assertEqual(manifest['size_bytes'], sum(f['size_bytes'] for f in manifest['files'].values()))
                self.assertTrue({'LICENSE.txt', 'NOTICE.txt'} <= manifest['files'].keys())
                prefix = f'models/{mid}/latest/'
                self.assertEqual(set(manifest['files']) | {'metadata.json'},
                                 {key[len(prefix):] for key in self.inventory if key.startswith(prefix)})
                for name in manifest['files']:
                    self.assertEqual(Path(name).name, name)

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
