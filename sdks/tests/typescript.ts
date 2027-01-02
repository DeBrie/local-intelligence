import assert = require('node:assert/strict');
import { readFileSync } from 'node:fs';
import { execute, models, stream, type Request } from '../typescript';

assert.ok(execute({ op: 'device' }).cpuThreads > 0);
assert.ok(models('list').some((entry) => entry.operation === 'chat'));
function checkRequestTypes() {
  const hub = {
    op: 'model.huggingface',
    repoId: 'Xenova/all-MiniLM-L6-v2',
    files: ['onnx/model_quantized.onnx', 'vocab.txt'],
  } as const;
  const plan = execute({ ...hub, mode: 'plan' });
  const pkg = execute({
    ...hub,
    mode: 'download',
    revision: plan.revision,
    modelRoot: '/models',
    maxDownloadBytes: plan.sizeBytes,
  });
  if (pkg.verified)
    execute({ op: 'embed', modelPath: pkg.modelPath, text: 'Hi' });
  // @ts-expect-error offline verification needs a pinned commit
  execute({ ...hub, mode: 'verify', modelRoot: '/models' });
  // @ts-expect-error a tokenizer always needs a vocabulary
  execute({ op: 'tokenize', text: 'Hello' });
  // @ts-expect-error a device request does not return tokens
  void execute({ op: 'device' }).inputIds;
  const benchmark = execute({
    op: 'acceleration.benchmark',
    workload: 'embed',
    modelPath: '/models/minilm/model_quantized.onnx',
    scratchPath: '/cache',
  });
  const imageModel = { op: 'vision.embed', modelRoot: '/models' } as const;
  const image: number[] = execute({ ...imageModel, imagePath: '/dog.jpg' });
  const phrase: number[] = execute({ ...imageModel, text: 'a dog' });
  assert.equal(image.length, phrase.length);
  // @ts-expect-error a CLIP request needs exactly one input
  execute(imageModel);
  // @ts-expect-error an image and a query are separate requests
  execute({ ...imageModel, imagePath: '/dog.jpg', text: 'a dog' });
  const embedding = { modelPath: '/models/minilm' };
  const query = {
    ...embedding,
    rerankerPath: '/models/ms-marco',
    minRerankScore: 0,
  };
  const databasePath = '/data/index.sqlite';
  execute({
    op: 'rag.retrieve',
    databasePath,
    question: 'Where?',
    hybrid: query,
    acceleration: benchmark.recommended,
  }).map((p) => p.rerankScore);
  const review = {
    op: 'rag.retrieve',
    databasePath,
    question: 'Where?',
    reviewSentences: true,
  } as const;
  void execute({ ...review, hybrid: query })[0]?.review?.quote;
  const score: number | undefined = execute({ ...review, hybrid: query })[0]
    ?.review?.supportScore;
  void score;
  const privateSpans = {
    modelRoot: '/models',
    piiEntityModelPath: '/models/spans.bin',
    piiEntityMode: 'highRecall' as const,
  };
  void execute({ op: 'pii.redact', text: 'note', ...privateSpans }).redactions;
  // @ts-expect-error sensitivity requires a private-span model
  execute({
    op: 'pii',
    text: 'note',
    modelRoot: '/models',
    piiEntityMode: 'highRecall',
  });
  // @ts-expect-error sentence review requires a cross-encoder
  execute({ ...review, hybrid: embedding });
  const ask = {
    op: 'rag.answer',
    databasePath,
    question: 'What time?',
  } as const;
  void execute({ ...ask, hybrid: query }).evidence?.reason;
  // @ts-expect-error sentence highlights are only available for retrieval
  execute({ ...ask, hybrid: query, reviewSentences: true });
  // @ts-expect-error a raw logit threshold requires a cross-encoder
  execute({ ...ask, hybrid: { ...embedding, minRerankScore: 0 } });
  const route = {
    op: 'chat.tools',
    tools: [],
    prompt: 'Help',
    toolRouting: embedding,
  } as const;
  void execute(route)?.name;
  // @ts-expect-error semantic routing must be able to abstain
  execute({ ...route, toolChoice: 'required', modelPath: '/models/chat' });
  const index = {
    op: 'rag.index',
    databasePath,
    id: 'ref',
    text: 'Here',
  } as const;
  // @ts-expect-error cross-encoder scoring is query-only
  execute({ ...index, hybrid: query });
  const file = {
    op: 'document.extract',
    filePath: '/data/scan.pdf',
    modelRoot: '/models',
  } as const;
  execute({
    ...file,
    pdfOcr: 'always',
    piiEntityModelPath: privateSpans.piiEntityModelPath,
    piiEntityMode: 'balanced',
    redactPII: true,
    redactTerms: ['Alex'],
    redactFields: ['Case ID'],
    piiProtection: 'enhanced',
  });
  // @ts-expect-error an entity model cannot be used on unmasked documents
  execute({ ...file, ...privateSpans, redactPII: false });
  // @ts-expect-error a masking policy cannot be silently disabled
  execute({ ...file, redactPII: false, redactTerms: ['Alex'] });
  // @ts-expect-error field redaction requires enabled masking
  execute({ ...file, redactPII: false, redactFields: ['Case ID'] });
  // @ts-expect-error protection cannot be requested when masking is disabled
  execute({ ...file, redactPII: false, piiProtection: 'enhanced' });
  const fields = { op: 'document.fields', fields: ['Total'] } as const;
  const source = { reviewedPages: ['Total: £25'] };
  const amount = execute({ ...fields, ...source }).fields[0];
  if (amount.status === 'found') {
    amount.value.toUpperCase();
    void amount.citations[0].page;
  }
  // @ts-expect-error approved pages cannot be combined with a raw file
  execute({ ...file, ...fields, ...source, redactPII: false });
  const personal = {
    text: 'test',
    redactFields: ['Reference'],
    modelRoot: '/models',
    piiProtection: 'enhanced',
  } as const;
  void execute({ ...personal, op: 'pii' })[0]?.source;
  void execute({ ...personal, op: 'pii.redact' }).redactedText;
  const modelPath = '/models/weights.gguf';
  const raw = {
    op: 'chat.completion',
    modelRoot: '/models',
    prompt: 'The capital of France is',
  } as const;
  void stream(raw, () => true).text;
  const cached = { ...raw, promptCacheKey: 'conversation' };
  const reused: number | undefined =
    execute(cached).usage.prompt_tokens_details?.cached_tokens;
  void reused;
  // @ts-expect-error a cache key must be a string
  execute({ ...raw, promptCacheKey: 123 });
  // @ts-expect-error prefix caching is only available on portable chat.completion
  execute({ ...cached, op: 'chat' });
  // @ts-expect-error the portable completion path cannot select a GGUF backend
  execute({ ...cached, ggufAcceleration: 'cpu' });
  // @ts-expect-error GGUF probes do not retain portable ONNX prompt state
  execute({ op: 'gguf.probe', modelPath, promptCacheKey: 'conversation' });
  // @ts-expect-error a completion accepts one raw prompt or a conversation
  execute({ ...raw, messages: [] });
  const clip = { audioPath: '/local/input.wav', modelRoot: '/models' };
  void stream({ op: 'transcribe', ...clip, windowSeconds: 2 }, () => true)
    .segments;
  const turn = {
    op: 'voice.turn',
    ...clip,
    outputPath: '/local/reply.wav',
  } as const;
  void stream(turn, () => true).reply;
  // @ts-expect-error a turn has a single source
  execute({ ...turn, transcript: 'Hello' });
  void execute({ op: 'gguf.probe', modelPath, ggufAcceleration: 'auto' })
    .offloadedLayers;
  void execute({ op: 'gguf.probe', modelPath, ggufAcceleration: 'vulkan' })
    .provider;
  // @ts-expect-error Core ML is an ONNX provider
  execute({ op: 'gguf.probe', modelPath, ggufAcceleration: 'coreml' });
}
void checkRequestTypes;

for (const line of readFileSync(0, 'utf8').trim().split('\n')) {
  const request: Request = JSON.parse(line);
  if (
    (request.op === 'chat' ||
      request.op === 'chat.completion' ||
      request.op === 'rag.answer') &&
    (request.modelPath || request.modelRoot)
  ) {
    const path = request.modelPath;
    assert.ok(path || request.modelRoot);
    const generation = path
      ? { ...request, modelPath: path, modelRoot: undefined }
      : {
          ...request,
          modelRoot: request.modelRoot ?? '',
          modelPath: undefined,
        };
    let text = '';
    const result = stream(generation, (part) => {
      text += part;
      return true;
    });
    assert.ok(text.length > 0);
    assert.equal(
      typeof result === 'string'
        ? result
        : 'text' in result
          ? result.text
          : result.answer,
      text,
    );
    if (
      generation.op === 'chat.completion' &&
      generation.promptCacheKey === undefined
    ) {
      assert.ok(typeof result !== 'string' && 'usage' in result);
      assert.equal(result.usage.prompt_tokens_details, undefined);
      for (const key of [' ', '🌊'.repeat(33)]) {
        assert.throws(
          () => execute({ ...generation, promptCacheKey: key }),
          /promptCacheKey/,
        );
      }
      const keyed = { ...generation, promptCacheKey: 'parity-session' };
      const cold = execute(keyed);
      const warm = stream(keyed, () => true);
      assert.equal(cold.usage.prompt_tokens_details?.cached_tokens, 0);
      const cached = warm.usage.prompt_tokens_details?.cached_tokens;
      assert.ok(cached && cached > 0 && cached <= cold.usage.prompt_tokens);
      assert.equal(warm.text, result.text);
      assert.equal(warm.usage.total_tokens, result.usage.total_tokens);
      assert.throws(() => stream(keyed, () => false), /cancelled/);
      assert.equal(
        execute(keyed).usage.prompt_tokens_details?.cached_tokens,
        0,
      );
    }
    assert.throws(() => stream(generation, () => false), /cancelled/);
    console.log(JSON.stringify(result));
  } else {
    console.log(JSON.stringify(execute(request)));
  }
}
