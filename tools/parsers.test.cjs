const assert = require('node:assert/strict');
const fs = require('node:fs');
const { createRequire } = require('node:module');
const path = require('node:path');
const { test } = require('node:test');

// Check resolution too. A nested legacy dependency can pass the same API tests.
function requireAdapter(consumer, request, adapter) {
  const fromConsumer = createRequire(require.resolve(consumer));
  assert.equal(fromConsumer.resolve(request), require.resolve(adapter));
  return fromConsumer(request);
}

test('Metro reads asset dimensions from both buffers and file paths', async () => {
  requireAdapter('metro', 'image-size', './metro-image-size');
  const { getAssetData, getAssetSize } = require('metro/src/Assets');
  const file = path.resolve(
    __dirname,
    '../apps/playground/android/app/src/main/res/mipmap-mdpi/ic_launcher.png',
  );
  const size = getAssetSize('png', fs.readFileSync(file), file);
  const asset = await getAssetData(
    file,
    path.basename(file),
    [],
    'android',
    '/',
  );
  assert.ok(size.width > 0 && size.height > 0);
  assert.deepEqual(size, { width: asset.width, height: asset.height });
});

test('Detox reads split JSON lines and reports malformed input', async () => {
  const parser = requireAdapter(
    'detox',
    'stream-json/jsonl/Parser',
    './detox-stream-json/parser.cjs',
  );
  const stream = parser.make({ checkErrors: true });
  stream.write('{"id":');
  stream.end('1}\n{"id":2}\n');
  assert.deepEqual(await stream.toArray(), [
    { key: 0, value: { id: 1 } },
    { key: 1, value: { id: 2 } },
  ]);
  const invalid = parser.make({ checkErrors: true });
  invalid.end('invalid\n');
  await assert.rejects(invalid.toArray(), SyntaxError);
});

test('Bunyamin reads an array of trace events', async () => {
  const array = requireAdapter(
    'bunyamin',
    'stream-json/streamers/StreamArray.js',
    './detox-stream-json/array.cjs',
  );
  const stream = array.withParser();
  stream.end('[{"id":1}]');
  assert.deepEqual(await stream.toArray(), [{ key: 0, value: { id: 1 } }]);
});
