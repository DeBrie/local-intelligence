const assert = require('node:assert/strict');
const { test } = require('node:test');
const fs = require('node:fs');
const { tmpdir } = require('node:os');
const { join } = require('node:path');
const { spawnSync } = require('node:child_process');

test('generates self-contained starters from built archives without overwriting projects', (t) => {
  const root = fs.mkdtempSync(join(tmpdir(), 'li-starter-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const create = (name, ...args) =>
    spawnSync(
      process.execPath,
      [
        join(__dirname, 'index.cjs'),
        join(root, name),
        '--packages',
        root,
        ...args,
      ],
      { encoding: 'utf8' },
    );
  assert.equal(create('missing').status, 1);
  assert.equal(create('bad', '-t', '../').status, 1);
  assert.deepEqual(fs.readdirSync(root), []);
  for (const name of ['core', 'chat', 'sdk'])
    fs.writeFileSync(
      join(root, 'local-intelligence-' + name + '-0.1.0.tgz'),
      name,
    );
  for (const name of ['node', 'expo-chat', 'expo-documents']) {
    const result = create(name, '-t', name);
    assert.equal(result.status, 0, result.stderr);
    const dir = join(root, name);
    const pkg = JSON.parse(fs.readFileSync(join(dir, 'package.json')));
    assert.equal(pkg.private, true);
    assert.ok(fs.existsSync(join(dir, pkg.main)));
    if (name !== 'node') {
      assert.ok(fs.existsSync(join(dir, 'App.js')));
      for (const key of ['expo', 'react', 'react-native'])
        assert.equal(pkg.overrides[key], pkg.dependencies[key]);
      assert.ok(
        JSON.parse(fs.readFileSync(join(dir, 'app.json'))).expo.newArchEnabled,
      );
    }
    const deps = Object.entries(pkg.dependencies).filter(([key]) =>
      key.startsWith('@local-intelligence/'),
    );
    assert.equal(deps.length, name === 'expo-chat' ? 2 : 1);
    for (const [key, location] of deps)
      assert.equal(
        fs.readFileSync(join(dir, location.slice(5)), 'utf8'),
        key.split('/')[1],
      );
    fs.writeFileSync(join(dir, pkg.main), 'keep');
    assert.equal(create(name).status, 1);
    assert.equal(fs.readFileSync(join(dir, pkg.main), 'utf8'), 'keep');
  }

  fs.renameSync(
    join(root, 'local-intelligence-chat-0.1.0.tgz'),
    join(root, 'local-intelligence-chat-0.2.0.tgz'),
  );
  assert.equal(create('mixed', '-t', 'expo-chat').status, 1);
  assert.equal(fs.existsSync(join(root, 'mixed')), false);
});
