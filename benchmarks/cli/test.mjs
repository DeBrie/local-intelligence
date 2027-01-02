import assert from 'node:assert/strict';
import { test } from 'node:test';
import { execFileSync } from 'node:child_process';
import { readFileSync, statSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { summarize, compare, workload } from './lib/chat.mjs';
import { transcriptionScore } from './lib/quality.mjs';
import { device } from './lib/device.mjs';

const cli = fileURLToPath(new URL('cli.mjs', import.meta.url));
const run = (...args) =>
  JSON.parse(execFileSync(process.execPath, [cli, ...args], { stdio: 'pipe' }));

test('default CLI exercises the native index and checks top one', () => {
  const report = run();
  assert.equal(report.rows.length, 8);
  assert.equal(report.accuracyAt1, 1);
  assert.ok(report.peakRssBytes > 0);
});

test('binary size is the byte size of the specified file', () => {
  const report = run('size', cli);
  assert.equal(report.bytes, statSync(cli).size);
  assert.match(report.sha256, /^[a-f0-9]{64}$/);
  assert.throws(() => run('size', import.meta.dirname));
  assert.throws(() => run('chat', '--runs', '0'));
});

test('WER normalizes punctuation and counts insertions, substitutions and deletions', () => {
  assert.equal(
    transcriptionScore("Don't stop, CAFÉ!", 'dont stop café').errors,
    0,
  );
  assert.equal(transcriptionScore('one two three', 'one five').errors, 2);
  assert.equal(transcriptionScore('one', 'one two three').wordErrorRate, 2);
  assert.equal(transcriptionScore('one two', '').wordErrorRate, 1);
  assert.throws(() => transcriptionScore('!!!', 'one'));
});

const row = (firstMs, elapsedMs, tokens) => ({
  firstMs,
  elapsedMs,
  tokens,
  outputSha256: 'c'.repeat(64),
});
function report(engine = 'local') {
  return {
    schema: 1,
    version: '0.1.0',
    suite: 'chat',
    engine,
    runnerSha256: 'a'.repeat(64),
    configuration: {
      modelSha256: 'b'.repeat(64),
      modelBytes: 42,
      device: 'one',
      conditions: 'idle',
      cpu: 'CPU',
      platform: 'linux',
      arch: 'arm64',
      memoryBytes: 1024,
      os: 'one',
      quantisation: 'Q4_K_M',
      repetitions: 2,
      workload: structuredClone(workload),
    },
    raw: {
      engine,
      ...workload,
      loadMs: 100,
      peakRssBytes: null,
      rows: [row(999, 1000, 3), row(10, 110, 4), row(20, 220, 3)],
    },
  };
}

test('warmup excluded, first token removed from decode rate and single tokens skipped', () => {
  const r = report();
  assert.equal(summarize(r).medianFirstTokenMs, 15);
  assert.equal(summarize(r).medianDecodeTokensPerSecond, 20);
  r.raw.rows.forEach((sample) => (sample.tokens = 1));
  assert.equal(summarize(r).medianDecodeTokensPerSecond, null);
});

test('comparison recalculates from raw data and requires matched inputs, build, output and placement', () => {
  const other = report('llama.cpp');
  other.summary = { medianFirstTokenMs: 0 };
  assert.equal(compare([report(), other]).summaries[1].medianFirstTokenMs, 15);
  for (const change of [
    (r) => (r.configuration.device = 'two'),
    (r) => (r.configuration.conditions = 'charging'),
    (r) => (r.configuration.modelSha256 = 'f'.repeat(64)),
    (r) => (r.configuration.quantisation = 'int8'),
    (r) => (r.configuration.workload.prompt = 'other'),
    (r) => (r.raw.provider = 'metal'),
    (r) => (r.raw.threads = 8),
    (r) => (r.runnerSha256 = 'd'.repeat(64)),
    (r) => (r.raw.rows[1].tokens = 5),
    (r) => (r.raw.rows[1].outputSha256 = 'a'.repeat(64)),
    (r) => (r.raw.rows[0].firstMs = -1),
    (r) => r.raw.rows.pop(),
    (r) => (r.raw.loadMs = NaN),
  ]) {
    const changed = report();
    change(changed);
    assert.throws(() => compare([report(), changed]));
  }
});

test('unverified RunAnywhere counts cannot become a speed claim', () => {
  const r = report('runanywhere');
  for (const sample of r.raw.rows) sample.reportedTokens = 3;
  assert.equal(summarize(r).medianDecodeTokensPerSecond, null);
  assert.throws(() => compare([report(), r]), /Unverified/);
});

test('iPhone reports keep percentage points and thermal state separate from throughput', () => {
  const samples = Array.from({ length: 11 }, (_, i) => ({
    seconds: 3 * i,
    completed: i <= 5 ? i * 6 : 30 + (i - 5) * 3,
    reading: {
      thermal: i < 6 ? 'nominal' : 'fair',
      batteryState: 'unplugged',
      batteryPercent: i === 10 ? 74 : 75,
    },
  }));
  const r = {
    status: 'complete',
    environment: 'iOS-device',
    completed: 45,
    phases: [{ name: 'load', samples }],
  };
  assert.equal(device(r).batteryPercentagePoints, 1);
  assert.equal(device(r).throughputChangePct, -50);
  assert.equal(device(r).thermalStates.at(-1), 'fair');
  samples[4].reading.batteryState = 'charging';
  assert.equal(device(r).batteryPercentagePoints, null);
  assert.throws(() => device({ ...r, environment: 'iOS-simulator' }));
  assert.throws(() => device({ ...r, status: 'thermal-serious' }));
});

test('Android accepts reliable discharge only on completed physical runs', () => {
  const requests = Array.from({ length: 10 }, (_, i) => ({
    endMs: (i + 1) * 3000,
    latencyMs: 3000,
  }));
  const samples = [0, 30000].map((elapsedMs) => ({
    elapsedMs,
    energyNwh: elapsedMs ? 1000000 : 5000000,
    plugged: 0,
    batteryStatus: 3,
    thermalStatus: 0,
  }));
  const r = {
    emulator: false,
    stopReason: 'complete',
    config: { emulator: false },
    load: {
      requests,
      samples,
      elapsedMs: 30000,
      summary: { requests: 10, energySource: 'energyNwh', deviceMwh: 4 },
    },
  };
  assert.equal(device(r).deviceMwh, 4);
  assert.equal(device(r).throughputChangePct, 0);
  samples[1].energyNwh = 7000000;
  assert.equal(device(r).deviceMwh, null);
  r.load.summary.energySource = 'chargeUah';
  samples.forEach((s, i) => {
    s.chargeUah = i ? 1000 : 2000;
    s.voltageMv = 4000;
  });
  assert.equal(device(r).deviceMwh, 4);
  samples[0].plugged = 1;
  assert.equal(device(r).deviceMwh, null);
  assert.throws(() => device({ ...r, stopReason: 'thermal' }));
  assert.throws(() => device({ ...r, emulator: true }));
});

test('checked-in host evidence reproduces the summaries and excludes the unmatched run', () => {
  const paths = ['local', 'llama.cpp', 'runanywhere'].map((name) =>
    fileURLToPath(new URL('evidence/' + name + '.json', import.meta.url)),
  );
  const reports = paths.map((path) => JSON.parse(readFileSync(path, 'utf8')));
  for (const report of reports)
    assert.deepEqual(summarize(report), report.summary);
  assert.equal(run('compare', ...paths.slice(0, 2)).summaries.length, 2);
  assert.throws(() => run('compare', ...paths), /Unverified/);
});

test('host comparisons reject missing versions, inconsistent settings and impossible rates', () => {
  const r = report();
  r.version = undefined;
  assert.throws(() => compare([r, r]), /version/);
  r.raw.maxTokens = 10;
  assert.throws(() => summarize(r), /workload/);
  delete r.raw.maxTokens;
  r.raw.rows[1] = row(1e-310, 2e-310, 4);
  assert.throws(() => summarize(r), /rate/);
});

test('sample timestamps exclude end-of-call overhead and require the same timing convention', () => {
  const r = report();
  r.raw.timing = 'sampled';
  r.raw.rows.forEach((s) => (s.lastMs = s.elapsedMs));
  r.raw.rows[1].lastMs = 60;
  assert.equal(summarize(r).medianDecodeTokensPerSecond, 35);
  assert.throws(() => compare([r, report()]), /Incompatible/);
  r.raw.rows[1].lastMs = 111;
  assert.throws(() => summarize(r), /timestamp/);
});

test('GGUF phones distinguish first sample from visible text and exclude warmup', () => {
  const call = {
    latencyMs: 200,
    firstTokenMs: 10,
    firstVisibleDeltaMs: 40,
    generatedTokens: 6,
    decodeMs: 100,
  };
  const r = {
    ...workload,
    workload: 'gguf',
    placement: { provider: 'cpu', offloadedLayers: 0 },
    policy: 'cpu',
    hardware: 'iPhone',
    environment: 'iOS-device',
    status: 'complete',
    modelSha256: 'b'.repeat(64),
    completed: 1,
    warmup: { ...call, firstTokenMs: 30 },
    requests: [call],
    loadMs: 130,
    probeMs: 130,
    peakResidentBytes: 1024,
    phases: [
      {
        name: 'load',
        samples: [0, 1].map((completed) => ({
          completed,
          seconds: completed * 30,
          reading: { batteryState: 'charging' },
        })),
      },
    ],
  };
  const expected = device(r);
  assert.equal(expected.medianFirstTokenMs, 10);
  assert.equal(expected.medianFirstVisibleDeltaMs, 40);
  assert.equal(expected.medianDecodeTokensPerSecond, 50);
  assert.equal(expected.batteryPercentagePoints, null);
  assert.throws(() => device({ ...r, policy: 'metal' }), /provider/);
  assert.throws(() => device({ ...r, requests: [] }), /count/);
  assert.throws(
    () => device({ ...r, requests: [{ ...call, generatedTokens: 65 }] }),
    /token/,
  );
  const a = {
    ...r,
    environment: 'Android-device',
    deviceModel: 'Android',
    emulator: false,
    stopReason: 'complete',
    abi: 'arm64-v8a',
    is64Bit: true,
    config: {
      emulator: false,
      policy: 'cpu',
      workload: 'gguf',
      weightSha256: r.modelSha256,
    },
    load: {
      requests: [{ ...call, endMs: 200 }],
      elapsedMs: 200,
      summary: { requests: 1 },
      samples: [{ elapsedMs: 0 }, { elapsedMs: 200 }],
    },
  };
  assert.equal(device(a).medianDecodeTokensPerSecond, 50);
  assert.throws(
    () => device({ ...a, modelSha256: 'c'.repeat(64) }),
    /workload/,
  );
  assert.throws(
    () => device({ ...a, environment: 'Android-emulator' }),
    /workload/,
  );
  a.load.requests[0].generatedTokens = 1;
  a.load.requests[0].decodeMs = 0;
  assert.equal(device(a).medianDecodeTokensPerSecond, null);
});
