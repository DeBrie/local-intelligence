const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const test = require('node:test');
const libs = path.resolve(__dirname, '../libs');
const scope = '@local-intelligence/';
const core = scope + 'core';

for (const name of fs.readdirSync(libs)) {
  const manifest = path.join(libs, name, 'package.json');
  if (!fs.existsSync(manifest)) continue;
  const pkg = require(manifest);
  test(`${name} is installable without sibling features`, () => {
    assert.equal(pkg.name, scope + name);
    const runtime = {
      ...pkg.dependencies,
      ...pkg.optionalDependencies,
    };
    assert.deepEqual(
      Object.keys(runtime).filter((n) => n.startsWith(scope)),
      [],
    );
    const peers = Object.keys(pkg.peerDependencies ?? {}).filter(
      (n) => n.startsWith(scope) && !pkg.peerDependenciesMeta?.[n]?.optional,
    );
    assert.deepEqual(peers, pkg.name === core ? [] : [core]);
    // Catch accidental source imports even if the package manifest omits them.
    const src = path.dirname(manifest) + '/src';
    for (const file of fs.readdirSync(src, { recursive: true })) {
      if (!/\.tsx?$/.test(file) || file.includes('__tests__')) continue;
      const source = fs.readFileSync(path.join(src, file), 'utf8');
      for (const [, target] of source.matchAll(
        /(?:from\s+|(?:import|require)\s*\(\s*|import\s+)['"]@local-intelligence\/([^/'"]+)/g,
      )) {
        assert.equal(target, 'core', `${name}/${file} imports ${target}`);
      }
    }
  });
}
