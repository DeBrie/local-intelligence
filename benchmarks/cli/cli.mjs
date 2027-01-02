#!/usr/bin/env node
import { createHash } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { createReadStream, readFileSync, statSync } from 'node:fs';
import { createRequire } from 'node:module';
import { cpus, release, totalmem } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { check, compare, summarize, workload } from './lib/chat.mjs';
import { device } from './lib/device.mjs';
import { retrieval, transcriptionScore } from './lib/quality.mjs';

const require = createRequire(import.meta.url);
const version = require('./package.json').version;
const help = `benchmark [retrieval]
benchmark chat --engine local|llama.cpp|runanywhere (--runner PATH | --sdk-dir DIR) --model GGUF
               --quant NAME --device LABEL --conditions LABEL [--runs 5]
benchmark compare REPORT.json REPORT.json [...]
benchmark device REPORT.json
benchmark transcribe --model DIR --audio WAV --reference TXT
benchmark size APP.apk|APP.ipa
Writes JSON to stdout. Only use trusted local runners, SDKs and models.
See README for build instructions and the RunAnywhere adapter contract.`;

async function hash(path) {
  const h = createHash('sha256');
  for await (const chunk of createReadStream(path)) h.update(chunk);
  return h.digest('hex');
}

const json = (path) => JSON.parse(readFileSync(path, 'utf8'));
const host = () => ({
  cpu: cpus()[0]?.model,
  arch: process.arch,
  platform: process.platform,
  os: release(),
  memoryBytes: totalmem(),
});

function options(args, required, optional = []) {
  const { values } = parseArgs({
    args,
    options: Object.fromEntries(
      [...required, ...optional].map((name) => [name, { type: 'string' }]),
    ),
  });
  for (const name of required) check(values[name]?.trim(), 'Missing --' + name);
  return values;
}

async function chat(args) {
  const {
    engine,
    runner,
    model,
    quant,
    device,
    conditions,
    runs = '5',
    'sdk-dir': sdkDir,
  } = options(
    args,
    ['engine', 'model', 'quant', 'device', 'conditions'],
    ['runs', 'runner', 'sdk-dir'],
  );
  const external = engine === 'runanywhere';
  check(
    external ? sdkDir && !runner : runner && !sdkDir,
    'Use --sdk-dir for RunAnywhere and --runner for Rust engines',
  );
  check(
    ['local', 'llama.cpp', 'runanywhere'].includes(engine),
    'Unknown engine',
  );
  const repetitions = Number(runs);
  check(
    Number.isInteger(repetitions) && repetitions >= 1 && repetitions <= 1000,
    'Use 1–1000 runs',
  );
  const configuration = {
    ...host(),
    device,
    conditions,
    quantisation: quant,
    modelBytes: statSync(model).size,
    modelSha256: await hash(model),
    workload,
    repetitions,
  };
  const executable = external
    ? fileURLToPath(new URL('./lib/runanywhere.mjs', import.meta.url))
    : resolve(runner);
  const runnerSha256 = await hash(executable);
  const result = spawnSync(
    external ? process.execPath : executable,
    external ? [executable] : [],
    {
      encoding: 'utf8',
      stdio: ['pipe', 'pipe', 'inherit'],
      input: JSON.stringify({
        engine,
        sdkDir,
        modelPath: resolve(model),
        ...workload,
        repetitions,
      }),
    },
  );
  if (result.error) throw result.error;
  check(
    result.status === 0,
    'Runner failed: ' + (result.signal ?? result.status),
  );
  const report = {
    schema: 1,
    suite: 'chat',
    engine,
    configuration,
    runnerSha256,
    raw: JSON.parse(result.stdout),
  };
  return { ...report, summary: summarize(report) };
}

async function transcribe(args) {
  const { model, audio, reference } = options(args, [
    'model',
    'audio',
    'reference',
  ]);
  const sdk = require('@local-intelligence/sdk');
  const request = {
    op: 'transcribe',
    modelPath: resolve(model),
    audioPath: resolve(audio),
    language: 'en-US',
  };
  const expected = readFileSync(reference, 'utf8');
  const start = performance.now();
  const result = sdk.execute(request);
  const elapsedMs = performance.now() - start;
  return {
    host: host(),
    runtime: require('@local-intelligence/sdk/package.json').version,
    graphSha256: await hash(join(model, 'model_quantized.onnx')),
    vocabSha256: await hash(join(model, 'vocab.json')),
    audioSha256: await hash(audio),
    referenceSha256: await hash(reference),
    elapsedMs,
    ...transcriptionScore(expected, result.text),
  };
}

async function run([suite = 'retrieval', ...args]) {
  const base = { schema: 1, version, suite, started: new Date().toISOString() };
  if (suite === 'chat') return { ...base, ...(await chat(args)) };
  if (suite === 'compare') return { ...base, ...compare(args.map(json)) };
  if (suite === 'transcribe') return { ...base, ...(await transcribe(args)) };
  if (suite === 'retrieval' && !args.length) {
    const sdk = require('@local-intelligence/sdk');
    const scores = retrieval(sdk.execute);
    return {
      ...base,
      host: host(),
      sdk: require('@local-intelligence/sdk/package.json').version,
      peakRssBytes: process.resourceUsage().maxRSS * 1024,
      ...scores,
    };
  }
  if (suite === 'device' && args.length === 1) {
    const raw = json(args[0]);
    return { ...base, summary: device(raw), raw };
  }
  if (suite === 'size' && args.length === 1) {
    const stat = statSync(args[0]);
    check(
      stat.isFile() && stat.size > 0,
      'Expected a non-empty app binary or archive',
    );
    return { ...base, bytes: stat.size, sha256: await hash(args[0]) };
  }
  throw new Error(help);
}

try {
  const args = process.argv.slice(2);
  console.log(
    ['--help', '-h'].includes(args[0])
      ? help
      : JSON.stringify(await run(args), null, 2),
  );
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
