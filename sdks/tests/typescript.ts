import assert = require('node:assert/strict');
import { readFileSync } from 'node:fs';
import { execute, models, stream, type Request } from '../typescript';

assert.ok(execute({ op: 'device' }).cpuThreads > 0);
assert.ok(models('list').some((entry) => entry.operation === 'chat'));
function checkRequestTypes() {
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
  const ask = {
    op: 'rag.answer',
    databasePath,
    question: 'What time?',
  } as const;
  void execute({ ...ask, hybrid: query }).evidence?.reason;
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
    redactPII: true,
    redactTerms: ['Alex'],
    piiProtection: 'enhanced',
  });
  // @ts-expect-error a masking policy cannot be silently disabled
  execute({ ...file, redactPII: false, redactTerms: ['Alex'] });
  // @ts-expect-error protection cannot be requested when masking is disabled
  execute({ ...file, redactPII: false, piiProtection: 'enhanced' });
  const personal = {
    text: 'test',
    modelRoot: '/models',
    piiProtection: 'enhanced',
  } as const;
  void execute({ ...personal, op: 'pii' })[0]?.source;
  void execute({ ...personal, op: 'pii.redact' }).redactedText;
  const modelPath = '/models/weights.gguf';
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
    (request.op === 'chat' || request.op === 'rag.answer') &&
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
    assert.equal(typeof result === 'string' ? result : result.answer, text);
    assert.throws(() => stream(generation, () => false), /cancelled/);
    console.log(JSON.stringify(result));
  } else {
    console.log(JSON.stringify(execute(request)));
  }
}
