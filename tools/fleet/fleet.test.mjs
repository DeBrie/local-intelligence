import { test } from 'node:test';
import { execFileSync } from 'node:child_process';
import assert from 'node:assert/strict';
import { once } from 'node:events';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { randomBytes } from 'node:crypto';
import { createFleet } from './server.mjs';
import { fleet } from './client.mjs';

async function fixture(t, options = {}) {
  const dir = mkdtempSync(join(tmpdir(), 'li-fleet-'));
  const database = join(dir, 'fleet.sqlite');
  const adminToken = randomBytes(32).toString('base64url');
  let server;
  async function close() {
    if (server?.listening) {
      server.close();
      await once(server, 'close');
    }
  }
  async function start() {
    await close();
    server = createFleet({ database, adminToken, ...options });
    server.listen(0, '127.0.0.1');
    await once(server, 'listening');
    const endpoint = 'http://127.0.0.1:' + server.address().port;
    return {
      admin: fleet(endpoint, adminToken),
      device: (token) => fleet(endpoint, token),
      endpoint,
    };
  }
  t.after(async () => {
    await close();
    rmSync(dir, { recursive: true, force: true });
  });
  return { start, database, adminToken, ...(await start()) };
}

test('admin enrolls, assigns, rotates policies and revokes across restarts', async (t) => {
  const { start, database, adminToken, admin, device, endpoint } =
    await fixture(t);
  const a = await admin.enroll();
  const b = await admin.enroll();
  assert.equal((await fetch(endpoint + '/v1/devices')).status, 401);
  assert.throws(() => fleet('http://example.test', a.token), /HTTPS/);
  await assert.rejects(device(a.token).devices(), /401/);
  await assert.rejects(admin.assignment(), /401/);
  await assert.rejects(
    admin.rollout({ modelIds: ['https://example.test/model'] }),
    /400/,
  );
  await assert.rejects(admin.rollout({ modelIds: [], percent: 101 }), /400/);
  const client = device(a.token);
  assert.deepEqual(await client.assignment(), { version: 0, modelIds: [] });
  const first = await admin.rollout({
    modelIds: ['bert-small-pii'],
    deviceId: a.id,
  });
  assert.deepEqual(await client.assignment(), {
    version: first.version,
    modelIds: ['bert-small-pii'],
  });
  assert.equal((await device(b.token).assignment()).version, 0);
  const second = await admin.rollout({
    modelIds: ['minilm-onnx'],
    percent: 15,
  });
  const staged = await client.assignment();
  assert.ok([first.version, second.version].includes(staged.version));
  assert.deepEqual(await client.assignment(), staged);
  const third = await admin.rollout({
    modelIds: ['minilm-onnx'],
    percent: 100,
  });
  await assert.rejects(client.checkIn(first.version, 'ready'), /409/);
  await client.checkIn(third.version, 'ready');
  assert.equal((await admin.history()).length, 3);
  assert.equal(
    (await admin.devices()).find((d) => d.id === a.id).health,
    'ready',
  );
  const next = await start();
  assert.equal(
    (await next.device(a.token).assignment()).version,
    third.version,
  );
  await next.admin.revoke(a.id);
  await assert.rejects(
    next.device(a.token).checkIn(third.version, 'ready'),
    /401/,
  );
  await assert.rejects(next.device(a.token).assignment(), /401/);
  await assert.rejects(
    next.admin.rollout({ deviceId: a.id, modelIds: [] }),
    /400/,
  );
  assert.equal(
    (await next.device(b.token).assignment()).version,
    third.version,
  );
  const stored = readFileSync(database);
  for (const secret of [a.token, b.token, adminToken]) {
    assert.equal(stored.includes(secret), false);
    assert.equal(
      JSON.stringify(await next.admin.devices()).includes(secret),
      false,
    );
  }
});

test('one-shot sync verifies by default and sends only bounded health data', async (t) => {
  const { database, admin, device, endpoint } = await fixture(t);
  const { token } = await admin.enroll();
  const client = device(token);
  const { version } = await admin.rollout({ modelIds: ['minilm-onnx'] });
  const raw = 'private-document-example';
  const unexpected = await fetch(endpoint + '/v1/check-in', {
    method: 'POST',
    headers: {
      authorization: 'Bearer ' + token,
      'content-type': 'application/json',
    },
    body: JSON.stringify({ health: 'ready', version, text: raw }),
  });
  assert.equal(unexpected.status, 400);
  const calls = [];
  function execute(req) {
    if (req.op === 'model.list') return [{ id: 'minilm-onnx' }];
    calls.push(req);
    if (req.mode === 'verify') throw new Error(raw);
    return [{ id: req.profile, verified: true }];
  }
  await assert.rejects(
    client.sync({ execute, modelRoot: raw }),
    /Local model preparation failed/,
  );
  assert.equal((await admin.devices())[0].health, 'error');
  await client.sync({ execute, modelRoot: raw, download: true });
  assert.deepEqual(
    calls,
    ['verify', 'download'].map((mode) => ({
      op: 'model.prepare',
      profile: 'minilm-onnx',
      mode,
      modelRoot: raw,
    })),
  );
  assert.equal((await admin.devices())[0].health, 'ready');
  assert.equal(readFileSync(database).includes(raw), false);
  await admin.rollout({ modelIds: ['bert-small-pii'] });
  await assert.rejects(
    client.sync({ execute, modelRoot: raw }),
    /incompatible/,
  );
  assert.equal(calls.length, 2);
});

test(
  'installed SDK model verifies offline through a real assignment',
  { skip: !process.env.FLEET_TEST_PARITY || !process.env.FLEET_TEST_MODELS },
  async (t) => {
    const { admin, device } = await fixture(t);
    const { token } = await admin.enroll();
    const modelIds = ['pp-ocrv4'];
    const { version } = await admin.rollout({ modelIds });
    function execute(request) {
      return JSON.parse(
        execFileSync(process.env.FLEET_TEST_PARITY, [], {
          input: JSON.stringify(request) + '\n',
          encoding: 'utf8',
        }),
      );
    }
    const result = await device(token).sync({
      execute,
      modelRoot: process.env.FLEET_TEST_MODELS,
    });
    assert.deepEqual(result, { version, modelIds });
    assert.equal((await admin.devices())[0].health, 'ready');
  },
);

test('device telemetry is optional, content-free, bounded and revocable', async (t) => {
  let now = 1000000000;
  const { admin, device, database, endpoint } = await fixture(t, {
    now: () => now,
    retentionDays: 2,
  });
  const a = await admin.enroll(),
    b = await admin.enroll();
  const first = device(a.token),
    second = device(b.token);
  const modelId = 'minilm-onnx';
  const { version } = await admin.rollout({ modelIds: [modelId] });
  const secret = 'raw-document-metadata';
  let inventoryCalls = 0;
  function execute(request) {
    if (request.op === 'model.list') return [{ id: modelId }];
    if (request.op === 'device') {
      inventoryCalls++;
      return {
        platform: 'android',
        architecture: 'aarch64',
        cpuThreads: 7,
        simd: true,
        hostname: secret,
      };
    }
    return [{ id: modelId, verified: true, path: secret }];
  }
  const config = { execute, modelRoot: secret };
  await first.sync(config);
  await first.sync({ ...config, telemetry: 'true' });
  assert.equal(inventoryCalls, 0);
  assert.equal(
    await first.measure({ version, modelId, telemetry: true }, () => secret),
    secret,
  );
  assert.deepEqual((await admin.summary()).comparisons, []);
  const opt = { ...config, telemetry: true };
  await first.sync(opt);
  await second.sync(opt);
  await first.measure({ version, modelId }, () => secret);
  assert.equal((await admin.summary()).comparisons.length, 1);
  const observed = { version, modelId, telemetry: true };
  await first.measure(observed, () => secret);
  await first.measure(observed, () => secret);
  await assert.rejects(
    second.measure(observed, () => {
      throw new Error(secret);
    }),
    /raw-document/,
  );
  const snapshot = await admin.summary();
  assert.deepEqual(snapshot.hardware, [
    {
      platform: 'android',
      architecture: 'aarch64',
      threads: 8,
      simd: true,
      devices: 2,
    },
  ]);
  assert.equal(snapshot.retentionDays, 2);
  const inference = snapshot.comparisons.find((m) => m.phase === 'inference');
  assert.equal(inference.devices, 2);
  assert.equal(inference.successful, 1);
  assert.deepEqual(inference.errors, { failed: 1 });
  assert.equal(inference.p95Ms % 10, 0);
  assert.equal(JSON.stringify(snapshot).includes(secret), false);
  assert.equal(readFileSync(database).includes(secret), false);
  await assert.rejects(first.summary(), /401/);
  const report = {
    consent: true,
    version,
    modelId,
    phase: 'verify',
    outcome: 'ok',
    elapsedMs: 10,
  };
  const send = async (extra) =>
    (
      await fetch(endpoint + '/v1/telemetry', {
        method: 'POST',
        headers: {
          authorization: 'Bearer ' + a.token,
          'content-type': 'application/json',
        },
        body: JSON.stringify({ ...report, ...extra }),
      })
    ).status;
  for (const invalid of [
    { consent: false },
    { consent: undefined },
    { prompt: secret },
    { outcome: secret },
    { phase: 'other' },
    { elapsedMs: 600010 },
    { elapsedMs: 3 },
    { elapsedMs: -10 },
    { hardware: { ...snapshot.hardware[0], name: secret } },
    { modelId: 'pp-ocrv4' },
  ])
    assert.equal(await send(invalid), 400);
  assert.equal(await send({ version: version + 1 }), 409);
  await admin.revoke(b.id);
  await assert.rejects(second.withdraw(), /401/);
  assert.equal((await admin.summary()).hardware[0].devices, 1);
  let release;
  const pending = first.measure(
    observed,
    () =>
      new Promise((resolve) => {
        release = resolve;
      }),
  );
  await first.withdraw();
  release();
  await pending;
  assert.deepEqual((await admin.summary()).comparisons, []);
  assert.deepEqual((await admin.summary()).hardware, []);
  await first.sync(opt);
  now += 2 * 86400000;
  assert.deepEqual((await admin.summary()).hardware, []);
  assert.deepEqual((await admin.summary()).comparisons, []);
});

test('verification failures retain only a coarse code and stale device reports fail', async (t) => {
  const { admin, device, database } = await fixture(t);
  const client = device((await admin.enroll()).token);
  const { version } = await admin.rollout({ modelIds: ['pp-ocrv4'] });
  const secret = 'a-private-model-directory';
  const execute = ({ op }) => {
    if (op === 'model.list') return [{ id: 'pp-ocrv4' }];
    if (op === 'device')
      return {
        platform: secret,
        architecture: secret,
        cpuThreads: 2,
        simd: false,
      };
    throw new Error('MODEL_INTEGRITY: ' + secret);
  };
  await assert.rejects(
    client.sync({ execute, telemetry: true }),
    /preparation failed/,
  );
  const snapshot = await admin.summary();
  assert.deepEqual(snapshot.comparisons[0].errors, { integrity: 1 });
  assert.equal(snapshot.comparisons[0].p50Ms, null);
  assert.equal(snapshot.hardware[0].platform, 'other');
  assert.equal(readFileSync(database).includes(secret), false);
  await admin.rollout({ modelIds: [] });
  await assert.rejects(client.checkIn(version, 'ready'), /409/);
});

test('stable staged rollout can be restored and device requests require credentials', async (t) => {
  const { admin, device, endpoint } = await fixture(t);
  const devices = [];
  for (let i = 0; i < 32; i++)
    devices.push(device((await admin.enroll()).token));
  const base = { modelIds: ['minilm-onnx'], percent: 100 };
  await admin.rollout(base);
  await admin.rollout({ modelIds: ['pp-ocrv4'], percent: 50 });
  const members = async () =>
    Promise.all(devices.map((client) => client.assignment()));
  const staged = await members();
  assert.deepEqual(staged, await members());
  assert.ok(staged.every((r) => r.version === 1 || r.version === 2));
  const restored = await admin.rollout(base);
  assert.ok(
    (await members()).every(
      (r) => r.version === restored.version && r.modelIds[0] === 'minilm-onnx',
    ),
  );
  assert.equal((await fetch(endpoint + '/v1/summary')).status, 401);
  const page = await fetch(endpoint);
  assert.equal(page.status, 200);
  assert.match(
    page.headers.get('content-security-policy'),
    /frame-ancestors 'none'/,
  );
});

test('comparison groups by model and phase, using only the last success or failure per device', async (t) => {
  const { admin, endpoint } = await fixture(t);
  const [a, b, c] = await Promise.all([
    admin.enroll(),
    admin.enroll(),
    admin.enroll(),
  ]);
  const models = ['smollm2-135m-instruct-int8', 'smollm2-360m-instruct-int8'];
  const { version } = await admin.rollout({ modelIds: models });
  const send = async ({ token }, modelId, elapsedMs, outcome = 'ok') => {
    const response = await fetch(endpoint + '/v1/telemetry', {
      method: 'POST',
      headers: {
        authorization: 'Bearer ' + token,
        'content-type': 'application/json',
      },
      body: JSON.stringify({
        modelId,
        elapsedMs,
        outcome,
        version,
        phase: 'inference',
        consent: true,
      }),
    });
    assert.equal(response.status, 200);
  };
  await send(a, models[0], 800);
  await send(a, models[0], 10);
  await send(b, models[0], 30);
  await send(c, models[0], 20);
  await send(a, models[1], 120);
  await send(b, models[1], 600000, 'failed');
  const { comparisons } = await admin.summary();
  assert.deepEqual(
    comparisons.map((r) => [
      r.modelId,
      r.devices,
      r.successful,
      r.p50Ms,
      r.p95Ms,
    ]),
    [
      [models[0], 3, 3, 20, 30],
      [models[1], 2, 1, 120, 120],
    ],
  );
});
