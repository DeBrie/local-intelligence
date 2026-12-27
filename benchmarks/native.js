import { AppRegistry, NativeModules } from 'react-native';
import * as core from '@local-intelligence/core';
import * as pii from '@local-intelligence/pii';
import * as sentiment from '@local-intelligence/sentiment';
import * as search from '@local-intelligence/semantic-search';
import { VectorStore } from '@local-intelligence/vector-store';
import { Rag } from '@local-intelligence/rag';
import { runPIIBenchmark, validatePIIBenchmark } from './pii_benchmark';
import {
  runSentimentBenchmark,
  validateSentimentBenchmark,
} from './sentiment_benchmark';
import {
  runSemanticBenchmark,
  validateSemanticBenchmark,
} from './semantic_benchmark';

AppRegistry.registerComponent('Playground', () => () => null);
const host = 'http://127.0.0.1:19872';
const report = (message) =>
  fetch(host + '/result', { method: 'POST', body: JSON.stringify(message) });

async function checkRetrieval() {
  const vectors = new VectorStore({
    databasePath: ':memory:',
    embeddingDimensions: 2,
    modelId: 'smoke',
  });
  await vectors.initialize();
  await vectors.upsert([
    { id: 'a', embedding: [1, 0] },
    { id: 'b', embedding: [0, 1] },
  ]);
  const nearest = await vectors.search([0, 1], { limit: 1 });
  if (nearest[0]?.id !== 'b') throw new Error('in-memory search mismatch');
  await vectors.close();
  await vectors.initialize();
  if ((await vectors.getStats()).totalEntries !== 0)
    throw new Error('in-memory index survived close');
  await vectors.close();

  const rag = new Rag({ databasePath: 'smoke.db' });
  await rag.initialize();
  await rag.index({
    id: 'guide',
    text: 'The museum opens on Saturday.',
    metadata: { page: 7 },
  });
  await rag.close();
  await rag.initialize();
  const answer = await rag.answer('museum');
  if (
    answer.status !== 'ok' ||
    answer.sources[0]?.metadata?.page !== 7 ||
    !answer.answer.includes('Saturday')
  )
    throw new Error('persistent RAG mismatch');
  await rag.remove('guide');
  if ((await rag.answer('museum')).status !== 'no_match')
    throw new Error('removed document still retrieved');
  await rag.close();
}

async function checkBertModel(feature, id) {
  await core.verifyCachedModel(id);
  if (
    !(await feature.unloadModel()) ||
    (await feature.getModelStatus()).isModelReady
  )
    throw new Error('Failed to release ' + id);
  await feature.prepareModel({ autoDownload: false });
  if (!(await feature.getModelStatus()).isModelReady)
    throw new Error('Failed to reopen ' + id + ' offline');
}

async function checkThreadOverrides() {
  // Both models are already cached and loaded with automatic threading.
  for (const native of [
    NativeModules.LocalIntelligencePII,
    NativeModules.LocalIntelligenceSentiment,
  ]) {
    for (const count of [0, -1, 1.5, 257, true, '2', null]) {
      const accepted = await native
        .initialize(JSON.stringify({ intraOpNumThreads: count }))
        .then(
          () => true,
          () => false,
        );
      if (accepted)
        throw new Error(`Native module accepted thread count ${count}`);
    }
  }
  async function check(piiCount, sentimentCount) {
    await Promise.all([pii.waitForModel(), sentiment.waitForModel()]);
    const p = await pii.getModelStatus();
    const s = await sentiment.getModelStatus();
    if (
      p.intraOpNumThreads !== piiCount ||
      s.intraOpNumThreads !== sentimentCount
    )
      throw new Error(
        `Incorrect loaded thread settings: ${JSON.stringify([p, s])}`,
      );
    const spans = await pii.detectEntities('John Smith works in Seattle.');
    const result = await sentiment.analyze('I loved this film!');
    if (
      !spans.some((span) => span.type === 'person') ||
      result.label !== 'positive'
    )
      throw new Error('Threading check returned unexpected predictions');
  }
  await check(undefined, undefined);
  for (const [piiCount, sentimentCount] of [
    [1, 2],
    [undefined, undefined],
  ]) {
    pii.cleanup();
    sentiment.destroy();
    await pii.initialize({ intraOpNumThreads: piiCount, autoDownload: false });
    await sentiment.initialize({
      intraOpNumThreads: sentimentCount,
      enableCaching: false,
    });
    await check(piiCount, sentimentCount);
  }
  await report({ threading: 'automatic, independent overrides, automatic' });
}

async function checkChatStream(request, expected) {
  let text = '';
  const result = await core.streamLocal(request, (delta) => {
    text += delta;
    return true;
  });
  if (!text || result !== text || result !== expected) {
    throw new Error('Chat stream differs from the completed response');
  }
  let stopped = false;
  try {
    await core.streamLocal(request, () => {
      stopped = true;
      return false;
    });
  } catch (error) {
    if (stopped && /cancelled/i.test(String(error))) return;
    throw error;
  }
  throw new Error('Chat cancellation did not reject');
}

async function run() {
  const { suite, requests, speechModel, cdnModels, bertRoot } = await (
    await fetch(host + '/config')
  ).json();
  if (suite === 'parity') {
    // Test the production model installer only when explicitly requested.
    const installed = {};
    if (cdnModels) {
      await core.initialize();
      // This separate benchmark app owns its model cache. Force a cold install.
      await core.clearModelCache();
      for (const [op, id] of Object.entries(cdnModels)) {
        if (core.DEFAULT_MODELS[op] !== id)
          throw new Error(`Unexpected default model for ${op}`);
        const path = await core.prepareDefaultModel(op);
        const status = await core.getModelStatus(id);
        if (status.state !== 'ready' || status.path !== path)
          throw new Error(`Incomplete installation of ${id}`);
        await core.verifyCachedModel(id);
        const targets = requests.filter(
          (r) =>
            r.op === op ||
            (op === 'chat' &&
              ['rag.answer', 'chat.structured', 'chat.tools'].includes(r.op) &&
              r.modelRoot),
        );
        if (!targets.length) throw new Error(`No requests for ${id}`);
        for (const request of targets) {
          delete request.modelRoot;
          request.modelPath = path;
        }
        installed[op] = id;
        await report({ installedModel: id });
      }
    } else if (speechModel) {
      await core.initialize();
      const modelPath = await core.downloadModel(speechModel);
      const status = await core.getModelStatus(speechModel);
      if (status.state !== 'ready' || status.path !== modelPath)
        throw new Error('Downloaded speech model is not ready');
      for (const request of requests) {
        if (request.op === 'speech') request.modelPath = modelPath;
      }
    }
    const responses = [];
    for (const request of requests) {
      try {
        const result = request.op.startsWith('model.')
          ? await core.models(
              request.op.slice(6),
              request.modelId,
              request.modelRoot,
            )
          : await core.executeLocal(request);
        if (request.op === 'chat') await checkChatStream(request, result);
        responses.push(result);
      } catch (error) {
        throw new Error(
          `Request ${responses.length + 1} (${request.op}) failed: ${error}`,
        );
      }
    }
    await report({ done: true, responses, speechModel, installed });
    return;
  }
  await core.initialize({ cdnBaseUrl: host });
  // Only clear the dedicated benchmark application's model directory.
  await core.clearModelCache();
  await report({ device: await core.getDeviceCapabilities() });
  const selected = (name) =>
    suite === 'all' ||
    suite === name ||
    (suite === 'rust' && name !== 'semantic');
  if (selected('pii')) {
    await pii.initialize({
      enabledTypes: ['email', 'phone', 'ssn'],
      customPatterns: [{ name: 'id', pattern: 'EMP-[0-9]+', type: 'custom' }],
      preserveLength: false,
    });
    const sample = '🌱 a@b.com EMP-42';
    const single = await pii.redact(sample);
    const batch = await pii.redactBatch([sample, 'ok']);
    if (
      single.redactedText !== '🌱 [EMAIL_ADDRESS] [CUSTOM]' ||
      single.entities[0].startIndex !== 3 ||
      batch[0].redactedText !== single.redactedText ||
      batch[1].redactedText !== 'ok'
    )
      throw new Error('redaction mismatch');
    pii.cleanup();
    await pii.prepareModel({
      enabledTypes: [...pii.DEFAULT_ENABLED_TYPES, 'ip_address', 'address'],
    });
    await checkBertModel(pii, pii.PII_MODEL_ID);
    const overflow = await pii.redact('hello '.repeat(511)).then(
      () => false,
      (error) => String(error).includes('510 WordPiece'),
    );
    if (!overflow) throw new Error('PII token overflow was not rejected');
    await report({
      status: await core.getModelStatus('bert-small-pii'),
      update: await core.checkForModelUpdate('bert-small-pii'),
    });
    const piiResults = await runPIIBenchmark(pii.detectEntities);
    await report({ pii: piiResults, passed: validatePIIBenchmark(piiResults) });
  }
  if (selected('sentiment')) {
    await sentiment.prepareModel();
    await checkBertModel(sentiment, sentiment.SENTIMENT_MODEL_ID);
    const sentimentResults = await runSentimentBenchmark(sentiment.analyze);
    await report({
      sentiment: sentimentResults,
      passed: validateSentimentBenchmark(sentimentResults),
    });
  }
  if (selected('pii') && selected('sentiment')) await checkThreadOverrides();
  if (bertRoot) {
    for (const feature of [pii, sentiment]) {
      feature.cleanup();
      await feature.prepareModel({ modelRoot: bertRoot, autoDownload: false });
    }
    const matches = await pii.detectEntities('John Smith works in Seattle.');
    const analysis = await sentiment.analyze('I loved this film!');
    if (
      !matches.some((m) => m.type === 'person') ||
      analysis.label !== 'positive'
    )
      throw new Error('SDK folder inference failed');
    await core.models('unload', 'pii', bertRoot);
    if (
      (await pii.getModelStatus()).isModelReady ||
      !(await sentiment.getModelStatus()).isModelReady
    )
      throw new Error('Targeted unload did not isolate the requested model');
    await core.executeLocal({ op: 'unload' });
    if ((await sentiment.getModelStatus()).isModelReady)
      throw new Error('Sentiment stayed loaded');
    await report({ sharedBertModels: true });
  }
  if (selected('retrieval') || selected('semantic')) {
    await checkRetrieval();
    if (!selected('semantic')) await report({ retrieval: true, passed: true });
  }
  if (selected('semantic')) {
    await search.initialize();
    const semanticResults = await runSemanticBenchmark(
      async (text) => (await search.generateEmbedding(text)).embedding,
    );
    await report({
      semantic: semanticResults,
      passed: validateSemanticBenchmark(semanticResults),
    });
    const db = new search.SemanticIndex({ databasePath: 'smoke.db' });
    await db.initialize();
    await db.clear();
    await db.addBatch([
      { id: 'one', text: 'I love apples' },
      { id: 'two', text: 'I like books' },
    ]);
    await db.add('one', 'I enjoy movies');
    const results = await db.search('I enjoy movies', { limit: 1 });
    if (results[0]?.id !== 'one') throw new Error('search mismatch');
    await db.close();
    await search.unloadModel();
    if ((await search.getModelStatus()).status === 'ready')
      throw new Error('unload failed');
  }
  await report({ done: true });
}
run().catch((error) => report({ error: String(error), stack: error.stack }));
