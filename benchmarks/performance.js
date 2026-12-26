// Bundle this entry point only into the isolated benchmark app.
import { AppRegistry } from 'react-native';
import * as core from '@local-intelligence/core';
import * as pii from '@local-intelligence/pii';
import * as sentiment from '@local-intelligence/sentiment';
import * as search from '@local-intelligence/semantic-search';

AppRegistry.registerComponent('Playground', () => () => null);

const host = 'http://127.0.0.1:19873';
async function report(stage, payload = {}) {
  const response = await fetch(host + '/stage', {
    method: 'POST',
    body: JSON.stringify({ stage, ...payload }),
  });
  if (!response.ok) throw new Error('Benchmark controller rejected ' + stage);
}

// A fixed cycle of five inputs, including a paragraph and non-ASCII text.
const texts = [
  'John Smith works at Microsoft in Seattle.',
  'I loved the film, but the sound in the cinema was terrible.',
  '🌱 Maria Garcia flew from Madrid to London last Friday. Her team at the museum enjoyed the new exhibit.',
  'The package was delayed for a week. Alex called the store in San Francisco twice, waited on hold and finally received a refund. I would never buy from that company again.',
  'In the morning Sarah visited Paris with her family. ' +
    'We spent the day walking along the river, exploring the market and trying local food. The weather was perfect and the city was beautiful. '.repeat(
      6,
    ) +
    'We would gladly go back next year.',
];

const models = {
  pii: {
    id: 'bert-small-pii',
    async load(intraOpNumThreads) {
      await pii.initialize({
        intraOpNumThreads,
        autoDownload: false,
        enabledTypes: ['person', 'organization', 'location'],
        minConfidence: 0.7,
      });
      await pii.waitForModel(60000);
      return (await pii.getModelStatus()).intraOpNumThreads;
    },
    infer: pii.detectEntities,
    output: (spans) => spans.map((s) => [s.type, s.startIndex, s.endIndex]),
  },
  sentiment: {
    id: 'distilbert-sst2',
    async load(intraOpNumThreads) {
      await sentiment.initialize({
        intraOpNumThreads,
        enableCaching: false,
        maxCacheSize: 0,
      });
      await sentiment.waitForModel(60000);
      return (await sentiment.getModelStatus()).intraOpNumThreads;
    },
    infer: sentiment.analyze,
    output: (result) => result.label,
  },
  semantic: {
    id: 'minilm-l6-v2',
    load: () => search.initialize(),
    infer: search.generateEmbedding,
    output: ({ embedding }) => {
      if (embedding.length !== 384 || !embedding.every(Number.isFinite))
        throw new Error('Invalid MiniLM embedding');
      return embedding.slice(0, 8).map((value) => Number(value.toFixed(5)));
    },
  },
};

async function run() {
  const { model, samples, seed, intraOpNumThreads } = await (
    await fetch(host + '/config')
  ).json();
  const task = models[model];
  await core.initialize({ cdnBaseUrl: host });
  // Download only from the local fixture server in a separate process. Neither
  // transfer buffers nor unpacking work should contribute to measured RSS.
  const status = await core.getModelStatus(task.id);
  if (seed || status.state !== 'ready') {
    if (status.state === 'ready') await core.deleteModel(task.id);
    await core.downloadModel(task.id);
    await report('seeded');
    return;
  }
  await report('idle');
  const loadedThreads = await task.load(intraOpNumThreads ?? undefined);
  const start = performance.now();
  await task.infer(texts[0]);
  const firstMs = performance.now() - start;
  for (const text of texts) await task.infer(text);
  await report('warm');
  const latencyMs = [];
  const outputs = [];
  for (let i = 0; i < samples; i++) {
    const text = texts[i % texts.length];
    const before = performance.now();
    const result = await task.infer(text);
    latencyMs.push(performance.now() - before);
    if (i < texts.length) outputs.push(task.output(result));
  }
  if (model === 'pii' && !outputs.some((spans) => spans.length))
    throw new Error('No learned PII spans detected');
  await report('done', {
    latencyMs,
    firstMs,
    outputs,
    intraOpNumThreads: model === 'semantic' ? undefined : loadedThreads,
  });
}

run().catch((error) =>
  report('error', { error: String(error), stack: error.stack }),
);
