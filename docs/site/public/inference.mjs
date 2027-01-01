import * as sdk from './sdk/index.mjs';
import { allocatedBytes } from './heap.mjs';
import { createEnglishPhonemizer } from './english-phonemizer.mjs';
import sizes from './sizes.mjs';

let session;
let voice;
let history = [];
const send = (type, detail = {}) => postMessage({ type, ...detail });

async function bytes(file) {
  const response = await fetch(new URL(file, import.meta.url));
  if (!response.ok)
    throw new Error('Model download failed. Check your connection and retry.');
  const reader = response.body.getReader();
  const data = new Uint8Array(sizes[file]);
  let loaded = 0;
  while (true) {
    const { value, done } = await reader.read();
    if (done) break;
    data.set(value, loaded);
    loaded += value.length;
    send('progress', { file, loaded });
  }
  if (loaded !== data.length)
    throw new Error('Incomplete model. Download again.');
  return data;
}
const text = async (file) => new TextDecoder().decode(await bytes(file));
const json = async (file) => JSON.parse(await text(file));

async function load(mode, provider) {
  if (mode === 'vision') {
    const transformers = await import('./transformers/transformers.min.js');
    const { env } = transformers;
    env.allowLocalModels = true;
    env.allowRemoteModels = false;
    env.useBrowserCache = false;
    env.backends.onnx.wasm.wasmPaths = new URL(
      './transformers/',
      import.meta.url,
    ).href;
    env.backends.onnx.wasm.numThreads = 1;
    return sdk.openVisionLanguage(
      new URL('./SmolVLM', import.meta.url).pathname,
      {
        transformers,
        provider,
        onProgress: (file, loaded) =>
          send('progress', { file: 'SmolVLM/' + file, loaded }),
      },
    );
  }

  const runtime = await import('./ort/ort.webgpu.min.mjs');
  runtime.env.wasm.numThreads = 1;
  runtime.env.wasm.wasmPaths = new URL('./ort/', import.meta.url).href;
  const options = { runtime, provider };
  if (mode === 'documents' || mode === 'benchmark')
    return sdk.openMiniLM(
      await bytes('minilm/model_quantized.onnx'),
      await text('minilm/vocab.txt'),
      options,
    );

  const chat = await sdk.openChat(
    await bytes('chat/model_quantized.onnx'),
    await json('chat/tokenizer.json'),
    options,
  );
  if (mode === 'voice') {
    const { Language } = await import('./headtts/modules/language-en-us.mjs');
    const phonemize = createEnglishPhonemizer(
      Language,
      await text('headtts/dictionaries/en-us.txt'),
    );
    const transcriber = await sdk.openTranscriber(
      await bytes('transcribe/model_quantized.onnx'),
      await json('transcribe/vocab.json'),
      options,
    );
    const speech = await sdk.openKokoro(
      await bytes('speech/model.onnx'),
      await json('speech/tokenizer.json'),
      new Float32Array((await bytes('speech/af_heart.bin')).buffer),
      { ...options, phonemize },
    );
    voice = { transcriber, speech, chat };
  }
  return chat;
}

const elapsed = (start) => performance.now() - start;
const rate = (n, ms) => ((1000 * n) / ms).toFixed(1);
const onDelta = (delta) => send('delta', { delta });

async function benchmark() {
  const sample =
    'A passenger can take a bicycle on the weekend train for free.';
  await session.embed(sample);
  const times = [];
  for (let i = 0; i < 20; i++) {
    const start = performance.now();
    await session.embed(sample);
    times.push(elapsed(start));
    send('trial', { count: times.length });
  }
  times.sort((a, b) => a - b);
  const total = times.reduce((a, b) => a + b);
  return {
    speed: rate(times.length, total) + ' embeds/s',
    median: (times[9] + times[10]) / 2,
    p95: times[18],
    total,
  };
}

async function run({ mode, prompt, image, samples, reviewed }) {
  const start = performance.now();
  if (mode === 'benchmark') return benchmark();
  if (mode === 'documents') {
    session.clear();
    try {
      const passages = sdk.documentPassages(reviewed);
      for (const { id, text } of passages) {
        await session.upsert(id, text);
        send('indexing', { id, total: passages.length });
      }
      const result = await session.answer(prompt, { limit: 2, minScore: 0.35 });
      return {
        sources: result.sources,
        speed: rate(passages.length + 1, elapsed(start)) + ' embeds/s',
      };
    } finally {
      session.clear();
    }
  }
  if (mode === 'vision') {
    const answer = await session.ask(image, prompt, { maxTokens: 48 });
    return { answer, speed: (elapsed(start) / 1000).toFixed(2) + ' s/answer' };
  }
  if (mode === 'voice') {
    const { transcript, reply, audio } = await sdk.voiceTurn(voice, samples, {
      maxTokens: 32,
      onDelta,
    });
    return {
      transcript: transcript.text,
      answer: reply.text,
      audio,
      speed: (elapsed(start) / 1000).toFixed(2) + ' s/turn',
    };
  }
  const messages = [...history, { role: 'user', content: prompt }];
  const reply = await session.generate(messages, { maxTokens: 96, onDelta });
  if (reply.text.trim())
    history = [...messages, { role: 'assistant', content: reply.text }].slice(
      -4,
    );
  return {
    answer: reply.text,
    speed: rate(reply.completionTokens, elapsed(start)) + ' tokens/s',
  };
}

self.onmessage = async ({ data }) => {
  try {
    if (data.type === 'load') {
      session = await load(data.mode, data.provider);
      send('ready', { heap: allocatedBytes(), provider: session.provider });
    } else if (data.type === 'clear') {
      history = [];
    } else {
      const result = await run(data);
      send('result', {
        ...result,
        heap: allocatedBytes(),
        provider: session.provider,
      });
    }
  } catch (error) {
    send('error', {
      message: error.message || 'This browser could not run the model.',
    });
  }
};
