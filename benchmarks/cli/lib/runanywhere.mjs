// Separate process so RSS includes this SDK and its Node host only.
import { createHash } from 'node:crypto';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { check } from './chat.mjs';

const request = JSON.parse(readFileSync(0, 'utf8'));
const require = createRequire(resolve(request.sdkDir, 'package.json'));
const version = '0.20.31';
for (const name of [
  '@runanywhere/electron',
  '@runanywhere/electron-llamacpp',
]) {
  check(
    require(name + '/package.json').version === version,
    'Expected ' + name + '@' + version,
  );
}
const sdk = require('@runanywhere/electron');
require('@runanywhere/electron-llamacpp').LlamaCPP.register();
// The pinned Node build exposes the facade but keeps its addon loader in dist.
const { getAddon } = require(
  join(dirname(require.resolve('@runanywhere/electron')), 'bridge.js'),
);
const api = sdk.createRunAnywhere(new sdk.NativeBackend(getAddon()));

async function generate() {
  const start = performance.now();
  let firstMs, result;
  const stream = api.llm.generateStream(request.prompt, {
    temperature: 0,
    topK: 1,
    repetitionPenalty: 1,
    maxOutputTokens: request.maxTokens,
  });
  for await (const event of stream) {
    if (event.type === 'textDelta' && event.text)
      firstMs ??= performance.now() - start;
    if (event.type === 'completed') result = event.result;
    if (event.type === 'failed' || event.type === 'cancelled')
      throw new Error('Generation ' + event.type);
  }
  const elapsedMs = performance.now() - start;
  check(
    result?.text.trim() && firstMs && !result.usage.batchBuffered,
    'Missing streamed answer',
  );
  return {
    firstMs,
    elapsedMs,
    reportedTokens: result.outputTokens,
    inputTokens: result.inputTokens,
    outputSha256: createHash('sha256').update(result.text).digest('hex'),
  };
}

const baseDir = mkdtempSync(join(tmpdir(), 'li-runanywhere-'));
try {
  await api.initialize({ baseDir });
  const { model } = await api.models.import({
    sourcePath: request.modelPath,
    copyIntoManagedStorage: false,
    validateBeforeRegister: true,
    model: {
      id: 'li-benchmark',
      name: 'li-benchmark',
      category: sdk.categoryToProto('LANGUAGE'),
      framework: sdk.frameworkToProto('LLAMA_CPP'),
    },
  });
  const start = performance.now();
  const loaded = await api.models.load(model.id, {
    framework: 'LLAMA_CPP',
    useGpu: false,
    threads: request.threads,
  });
  const loadMs = performance.now() - start;
  check(
    loaded.actualBackend === 'LLAMA_CPP' && loaded.actualDevice === 'CPU',
    'Unexpected RunAnywhere placement',
  );
  const rows = [];
  for (let i = 0; i <= request.repetitions; i++) rows.push(await generate());
  console.log(
    JSON.stringify({
      engine: 'runanywhere',
      version,
      node: process.version,
      backend: loaded.actualBackend,
      provider: 'cpu',
      temperature: 0,
      threads: null,
      template: null,
      cache: null,
      loadMs,
      peakRssBytes: process.resourceUsage().maxRSS * 1024,
      rows,
    }),
  );
} finally {
  try {
    await api.reset();
  } finally {
    rmSync(baseDir, { recursive: true, force: true });
  }
}
