import { AppRegistry } from 'react-native';
import * as core from '@local-intelligence/core';
import * as pii from '@local-intelligence/pii';
import * as sentiment from '@local-intelligence/sentiment';
import * as search from '@local-intelligence/semantic-search';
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
async function run() {
  await core.initialize({ cdnBaseUrl: host });
  // Only clear the dedicated benchmark application's model directory.
  await core.clearModelCache();
  await report({ device: await core.getDeviceCapabilities() });
  const { suite } = await (await fetch(host + '/config')).json();
  const selected = (name) => suite === 'all' || suite === name;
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
    await pii.initialize({
      autoDownload: false,
      enabledTypes: [...pii.DEFAULT_ENABLED_TYPES, 'ip_address', 'address'],
    });
    await pii.downloadModel();
    await pii.waitForModel();
    await report({
      status: await core.getModelStatus('bert-small-pii'),
      update: await core.checkForModelUpdate('bert-small-pii'),
    });
    const piiResults = await runPIIBenchmark(pii.detectEntities);
    await report({ pii: piiResults, passed: validatePIIBenchmark(piiResults) });
  }
  if (selected('sentiment')) {
    await sentiment.initialize();
    await sentiment.downloadModel();
    await sentiment.waitForModel();
    const sentimentResults = await runSentimentBenchmark(sentiment.analyze);
    await report({
      sentiment: sentimentResults,
      passed: validateSentimentBenchmark(sentimentResults),
    });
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
