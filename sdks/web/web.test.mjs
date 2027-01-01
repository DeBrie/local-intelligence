import { test } from 'node:test';
import assert from 'node:assert/strict';
import { tokenizer } from './wordpiece.mjs';
import {
  openGraph,
  detectPII,
  redactPII,
  reviewDocument,
  documentPassages,
  openVisionLanguage,
} from './index.mjs';

test('strict WordPiece boundaries and rollback', () => {
  const encode = tokenizer('[PAD]\n[UNK]\n[CLS]\n[SEP]\nword\n##s\n!');
  assert.deepEqual(encode('Words! wordz'), [2, 4, 5, 6, 1, 3]);
  assert.throws(() => encode('word '.repeat(255)), /256/);
  assert.throws(() => encode(' '), /empty/);
  const expanded = tokenizer('[PAD]\n[CLS]\n[SEP]\n[UNK]\ni\n##̇\n##i');
  assert.deepEqual(expanded('İ'.repeat(101)), [1, 3, 2]);
});

test('explicit GPU failure does not retry and closed sessions reject calls', async () => {
  const bytes = new Uint8Array([1]);
  let releases = 0;
  const runtime = {
    InferenceSession: {
      create: async (_, { executionProviders: [provider] }) => {
        if (provider === 'webgpu') throw new Error('GPU unavailable');
        return {
          release() {
            releases++;
          },
        };
      },
    },
  };
  await assert.rejects(
    openGraph(bytes, { runtime, provider: 'webgpu' }),
    /GPU unavailable/,
  );
  const graph = await openGraph(bytes, { runtime, provider: 'wasm' });
  await graph.close();
  await graph.close();
  assert.equal(releases, 1);
  await assert.rejects(graph.run({}), /closed/);
});

test('auto retries lazy GPU compilation failures once and releases both sessions', async () => {
  const original = Object.getOwnPropertyDescriptor(globalThis, 'navigator');
  Object.defineProperty(globalThis, 'navigator', {
    value: { gpu: {} },
    configurable: true,
  });
  try {
    const releases = [];
    const runtime = {
      InferenceSession: {
        async create(_, { executionProviders: [provider] }) {
          return {
            run() {
              if (provider === 'webgpu') throw Error('Unsupported kernel');
              return { ok: true };
            },
            release() {
              releases.push(provider);
            },
          };
        },
      },
    };
    const graph = await openGraph(Uint8Array.of(1), { runtime });
    assert.equal(graph.provider, 'webgpu');
    assert.deepEqual(await graph.run({}), { ok: true });
    assert.equal(graph.provider, 'wasm');
    await graph.close();
    assert.deepEqual(releases, ['webgpu', 'wasm']);
  } finally {
    if (original) Object.defineProperty(globalThis, 'navigator', original);
    else delete globalThis.navigator;
  }
});

test('cancelled voice turns stop before inference and reject empty input', async () => {
  const { voiceTurn } = await import('./index.mjs');
  await assert.rejects(voiceTurn({}, null, { signal: AbortSignal.abort() }), {
    name: 'AbortError',
  });
  await assert.rejects(
    voiceTurn({ transcriber: { transcribe: () => ({ text: ' ' }) } }, null),
    /No speech/,
  );
});

test('vision language requires local paths and disabled remote loading', async () => {
  for (const path of [
    'http://example.test/model',
    '//example.test/model',
    '/../model',
    'model',
  ])
    await assert.rejects(openVisionLanguage(path), /origin-relative/);
  await assert.rejects(
    openVisionLanguage('/SmolVLM', {
      transformers: { env: { allowRemoteModels: true } },
    }),
    /local files/,
  );
});

test('citation events precede text, cannot edit evidence and can cancel generation', async () => {
  const { openMiniLM } = await import('./index.mjs');
  // Deterministic embeddings isolate citation callback behavior from ranking.
  let tensors = 0;
  let released = false;
  class Tensor {
    constructor(type, data, dims) {
      tensors++;
      this.type = type;
      this.data = data;
      this.dims = dims;
    }
    dispose() {
      tensors--;
    }
  }
  const runtime = {
    Tensor,
    InferenceSession: {
      create: async () => ({
        run({ input_ids }) {
          const count = input_ids.dims[1];
          return {
            last_hidden_state: new Tensor(
              'float32',
              new Float32Array(count * 384).fill(1),
              [1, count, 384],
            ),
          };
        },
        release() {
          released = true;
        },
      }),
    },
  };
  const index = await openMiniLM(
    Uint8Array.of(1),
    '[PAD]\n[UNK]\n[CLS]\n[SEP]',
    { runtime, provider: 'wasm' },
  );
  try {
    const log = [];
    const callbacks = {
      onCitation(source) {
        log.push(source.marker + ' ' + source.id);
        source.text = 'tampered';
      },
      onDelta(text) {
        log.push(text);
      },
    };
    const empty = await index.answer('query', callbacks);
    assert.equal(empty.status, 'no_match');
    assert.deepEqual(log, []);
    await index.upsert('page1', 'first');
    await index.upsert('page2', 'second');
    const answer = await index.answer('query', callbacks);
    assert.deepEqual(log, ['[1] page1', '[2] page2', '[1] first\n[2] second']);
    assert.equal(answer.sources[0].text, 'first');
    await assert.rejects(
      index.answer('query', {
        chat: { generate: () => assert.fail('cancelled before generation') },
        onCitation: () => false,
      }),
      { name: 'AbortError' },
    );
  } finally {
    await index.close();
  }
  assert.equal(tensors, 0);
  assert.ok(released);
});

test('redactions preserve surrounding Unicode and expose only offsets and kinds', () => {
  const input =
    '🚲 a+b@example.org, (415) 555-0198, +44 7700 900123, 123-45-6789, 192.0.2.1, 4111 1111 1111 1111.';
  const { text, findings } = redactPII(input);
  assert.equal(text, '🚲 [EMAIL], [PHONE], [PHONE], [SSN], [IPV4], [CARD].');
  assert.deepEqual(findings[0], { start: 3, end: 18, type: 'email' });
  assert.deepEqual(
    detectPII('2026-03-05 and 999.999.999.999 or 4111111111111112'),
    [],
  );
  assert.equal(redactPII('1-800-555-1234').text, '[PHONE]');
  assert.throws(() => detectPII('x'.repeat(65537)));
});

test('file review rejects binary, malformed UTF-8, oversized and empty documents', async () => {
  for (const content of ['\0', Uint8Array.of(255), 'x'.repeat(65537), '  '])
    await assert.rejects(reviewDocument(new Blob([content])));
  const { source, text } = await reviewDocument(
    new Blob(['Contact hi@example.org.\n\nPay by Friday.']),
  );
  assert.match(source, /hi@/);
  assert.deepEqual(documentPassages(text.replace('Friday', 'Monday')), [
    { id: '1', text: 'Contact [EMAIL].' },
    { id: '2', text: 'Pay by Monday.' },
  ]);
  assert.throws(() => documentPassages('  '));
});

test('expanded redaction drafts can be approved without relaxing input limits', async () => {
  const input = 'a@b.co '.repeat(9000);
  const { text } = await reviewDocument(new Blob([input]));
  assert.equal(text.length, 72000);
  const passages = documentPassages(text);
  assert.deepEqual(
    passages
      .map((p) => p.text)
      .join(' ')
      .split(/\s+/),
    Array(9000).fill('[EMAIL]'),
  );
  assert.throws(() => detectPII(text));
  assert.throws(() => documentPassages('x'.repeat(131073)));
  assert.throws(() => documentPassages('valid\0text'));
});

test('long passages fit MiniLM even across surrogate pairs and expanding characters', () => {
  const text = '!'.repeat(253) + '🚲' + 'İ'.repeat(420);
  const passages = documentPassages(text);
  assert.equal(passages.map((p) => p.text).join(''), text);
  for (const p of passages) {
    assert.ok(p.text.toLowerCase().length <= 254);
    assert.ok(p.text.isWellFormed());
  }
});

test('vision reports file bytes for both processor and model loading', async () => {
  const progress = [];
  function loader(file) {
    return {
      async from_pretrained(folder, options) {
        assert.equal(folder, '/local/SmolVLM');
        assert.equal(options.local_files_only, true);
        options.progress_callback({ status: 'initiate', file });
        options.progress_callback({ status: 'progress', file, loaded: 32 });
        return { dispose: () => undefined };
      },
    };
  }
  const session = await openVisionLanguage('/local/SmolVLM', {
    transformers: {
      env: { allowLocalModels: true, allowRemoteModels: false },
      AutoProcessor: loader('config.json'),
      AutoModelForVision2Seq: loader('model.onnx'),
    },
    onProgress: (file, bytes) => progress.push([file, bytes]),
  });
  assert.deepEqual(progress, [
    ['config.json', 32],
    ['model.onnx', 32],
  ]);
  await session.close();
});
