const assert = require('node:assert/strict');
const { test } = require('node:test');
const fs = require('node:fs');
const { tmpdir } = require('node:os');
const { join } = require('node:path');
const { spawnSync } = require('node:child_process');
const { LocalAI, stream } = require('./');

function temp(t) {
  const dir = fs.mkdtempSync(join(tmpdir(), 'li-client-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  return dir;
}

test('document review scopes strict answers and never saves the original file', async (t) => {
  const dir = temp(t);
  const databasePath = join(dir, 'index.sqlite');
  const ai = await LocalAI.create({
    databasePath,
    modelRoot: join(dir, 'models'),
  });
  const file = join(dir, 'agreement.txt');
  fs.writeFileSync(file, 'Customer: example\nThe renewal fee is £450.');
  const source = await ai.documents.open(file);
  const review = await source.redact({ pii: false });
  assert.equal(fs.existsSync(databasePath), false);
  await assert.rejects(review.ask('Fee?'), /index/);
  const doc = await review.index(['The renewal fee is £450.']);
  assert.ok(!fs.readFileSync(databasePath).includes('Customer: example'));
  const other = await ai.documents
    .fromPages('other', ['', 'The renewal fee is £900.'])
    .index();
  assert.match((await review.ask('What is the renewal fee?')).answer, /£450/);
  const result = await other.ask('What is the renewal fee?');
  assert.match(result.answer, /£900/);
  assert.equal(result.citations[0].metadata.page, 2);
  assert.equal((await other.ask('Who is the customer?')).status, 'no_match');
  await doc.remove();
  assert.equal((await doc.ask('What is the renewal fee?')).answer, null);
});

test('offline preflight and verification cannot create a model directory', async (t) => {
  const modelRoot = join(temp(t), 'models');
  const ai = await LocalAI.create({ modelRoot, maxDownloadBytes: 0 });
  assert.equal((await ai.capabilities()).recommendedChat, null);
  await assert.rejects(ai.setup('chat'), /MODEL_INTEGRITY/);
  assert.equal(fs.existsSync(modelRoot), false);
});

test('native transfer can stop before the first network request', (t) => {
  const modelRoot = temp(t);
  const bytes = [];
  assert.throws(
    () =>
      stream({ op: 'model.download', modelId: 'chat', modelRoot }, (n) => {
        bytes.push(n);
        return false;
      }),
    /MODEL_CANCELLED/,
  );
  assert.deepEqual(bytes, ['0']);
  assert.deepEqual(fs.readdirSync(modelRoot), []);
});

test('interactive setup shows sizes and requires affirmative consent', (t) => {
  const modelRoot = join(temp(t), 'models');
  function choose(input, ...args) {
    return spawnSync(
      process.execPath,
      [join(__dirname, 'cli.cjs'), 'setup', '--root', modelRoot, ...args],
      { input, encoding: 'utf8', timeout: 15000 },
    );
  }
  const plan = choose('2\n', '--dry-run');
  assert.equal(plan.status, 0, plan.stderr);
  assert.match(plan.stderr, /documents .*MB/);
  assert.equal(JSON.parse(plan.stdout).length, 3);
  const declined = choose('1\nn\n');
  assert.equal(declined.status, 0, declined.stderr);
  assert.match(declined.stderr, /Install/);
  assert.equal(declined.stdout, '');
  assert.equal(choose('0\n').status, 1);
  assert.equal(fs.existsSync(modelRoot), false);
});
