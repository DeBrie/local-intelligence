import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import {
  runSentimentBenchmark,
  validateSentimentBenchmark,
} from '../../../benchmarks/sentiment_benchmark.ts';

const { execute } = createRequire(import.meta.url)(
  '../../target/debug/local_intelligence_sdk.node',
);
const modelRoot = fileURLToPath(
  new URL('../../../dist/benchmarks', import.meta.url),
);
const result = await runSentimentBenchmark(async (text) =>
  JSON.parse(execute(JSON.stringify({ op: 'sentiment', text, modelRoot }))),
);
console.log(result);
if (!validateSentimentBenchmark(result)) process.exitCode = 1;
