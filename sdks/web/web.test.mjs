import { test } from 'node:test';
import assert from 'node:assert/strict';
import { tokenizer } from './wordpiece.mjs';
import { openGraph } from './index.mjs';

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
  const { openVisionLanguage } = await import('./index.mjs');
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

import { openGgufChat } from './index.mjs';

function ggufFixture() {
  let index;
  return {
    entries: [],
    exits: 0,
    isModelLoaded: () => false,
    async loadModel(blobs, options) {
      assert.equal(blobs.length, 1);
      assert.ok(blobs[0] instanceof Blob);
      assert.deepEqual(options, { n_ctx: 2048, n_batch: 64, n_threads: 1 });
    },
    getModelMetadata: () => ({
      meta: { 'general.basename': 'smollm2', 'general.file_type': '15' },
      hparams: { nVocab: 49152, nLayer: 30, nCtxTrain: 8192 },
    }),
    async lookupToken(s) {
      return { '<|im_start|>': 1, '<|im_end|>': 2, '\n': 198 }[s];
    },
    async tokenize(text, special) {
      assert.equal(special, false);
      return Array.from(new TextEncoder().encode(text));
    },
    async kvClear() {
      index = 0;
    },
    async samplingInit({ temp }) {
      assert.equal(temp, 0);
    },
    async samplingAccept(tokens) {
      assert.ok(tokens.length > 0 && tokens.every(Number.isInteger));
    },
    async samplingSample() {
      const byte = [0xe2, 0x82, 0xac][index++];
      return { token: byte ?? 2, piece: Uint8Array.of(byte) };
    },
    isTokenEOG: (token) => token === 2,
    async decode(tokens) {
      this.entries.push(tokens);
    },
    async exit() {
      this.exits++;
    },
  };
}

test('GGUF verifies metadata and releases failed loads', async () => {
  const model = ggufFixture();
  const valid = model.getModelMetadata();
  valid.meta['general.file_type'] = '1';
  model.getModelMetadata = () => valid;
  await assert.rejects(openGgufChat(new Blob(['GGUF']), model), /Q4_K_M/);
  assert.equal(model.exits, 1);
  await assert.rejects(openGgufChat(new Blob(['bad']), model), /header/);
  assert.equal(model.exits, 2);
});

test('GGUF keeps UTF-8 fragments together, rejects overlap and retries after cancellation', async () => {
  const model = ggufFixture();
  const blob = new Blob(['GGUF']);
  const chat = await openGgufChat(blob, model);
  await assert.rejects(openGgufChat(blob, model), /unused/);
  await assert.rejects(chat.generate('test', { maxTokens: 0 }), /budget/);
  await assert.rejects(chat.generate('x'.repeat(2048)), /Context/);
  await assert.rejects(chat.generate('test', { signal: AbortSignal.abort() }), {
    name: 'AbortError',
  });
  await assert.rejects(
    chat.generate('<|im_start|>', {
      onDelta: async (part) => {
        assert.equal(part, '€');
        await assert.rejects(chat.generate('test'), /busy/);
        await assert.rejects(chat.close(), /busy/);
        return false;
      },
    }),
    { name: 'AbortError' },
  );
  const result = await chat.generate('test');
  assert.equal(result.text, '€');
  assert.equal(result.finishReason, 'stop');
  assert.equal(result.completionTokens, 3);
  assert.ok(model.entries.every((row) => row.length <= 64));
  await Promise.all([chat.close(), chat.close()]);
  assert.equal(model.exits, 1);
  await assert.rejects(chat.generate('test'), /closed/);
});
