// Only serve the known model fixtures, test runtime and SDK modules on loopback.
const { createServer } = require('node:http');
const { existsSync, createReadStream, statSync } = require('node:fs');
const { join, resolve, dirname } = require('node:path');
const assert = require('node:assert/strict');
const localBrowsers = join(__dirname, 'node_modules/.browsers');
if (existsSync(localBrowsers))
  process.env.PLAYWRIGHT_BROWSERS_PATH ??= localBrowsers;
const playwright = require('playwright-core');
const assets = resolve(__dirname, '../../dist/parity');
const sdk = resolve(process.env.SDK_WEB_DIR || __dirname);
const dist = dirname(
  require.resolve('onnxruntime-web/webgpu', { paths: [sdk] }),
);
const extras = resolve(
  process.env.WEB_EXTRAS || join(__dirname, 'node_modules/.tests'),
);
const routes = new Map();
for (const mod of require('./package.json').files.filter((name) =>
  name.endsWith('.mjs'),
))
  routes.set('/' + mod, join(sdk, mod));
for (const name of [
  'language/minilm/model_quantized.onnx',
  'language/minilm/vocab.txt',
  'chat/model_quantized.onnx',
  'chat/tokenizer.json',
  'vision/dog.jpg',
  'vision/mobilenet.onnx',
  'vision/imagenet.txt',
  'audio/asr/model_quantized.onnx',
  'audio/asr/vocab.json',
  'audio/jfk.wav',
  'audio/kokoro-82m-v1-int8/model.onnx',
  'audio/kokoro-82m-v1-int8/tokenizer.json',
  'audio/kokoro-82m-v1-int8/af_heart.bin',
]) {
  // The SDK parity job uses catalog IDs. Standalone model fixtures use
  // profile-relative folders. Images, recordings and MiniLM are shared.
  const managed = name
    .replace(/^chat\//, 'defaults/smollm2-135m-instruct-int8/')
    .replace(/^vision\/(?=imagenet|mobilenet)/, 'defaults/mobilenet-v2-12/')
    .replace(/^audio\/asr\//, 'defaults/wav2vec2-base-960h-int8/')
    .replace(/^audio\/kokoro-/, 'defaults/kokoro-');
  const path = join(assets, managed);
  routes.set('/' + name, existsSync(path) ? path : join(assets, name));
}
routes.set(
  '/english-phonemizer.mjs',
  resolve(__dirname, '../../docs/site/public/english-phonemizer.mjs'),
);
for (const name of [
  'modules/language-en-us.mjs',
  'modules/language.mjs',
  'modules/utils.mjs',
  'dictionaries/en-us.txt',
])
  routes.set('/headtts/' + name, join(extras, 'headtts', name));
for (const name of [
  'transformers.min.js',
  'ort-wasm-simd-threaded.jsep.mjs',
  'ort-wasm-simd-threaded.jsep.wasm',
]) {
  routes.set('/tf/' + name, join(extras, 'transformers/dist', name));
}
for (const name of [
  'tokenizer.json',
  'config.json',
  'generation_config.json',
  'processor_config.json',
  'preprocessor_config.json',
  'tokenizer_config.json',
  'chat_template.json',
  'onnx/vision_encoder_quantized.onnx',
  'onnx/decoder_model_merged_quantized.onnx',
  'onnx/embed_tokens_quantized.onnx',
]) {
  routes.set('/SmolVLM/' + name, join(extras, 'SmolVLM', name));
}

async function exercise({ task, provider }) {
  const sdk = await import('/index.mjs');
  const get = async (path) => {
    const response = await fetch('/' + path);
    if (!response.ok) throw new Error('Missing fixture ' + path);
    return response;
  };
  const bytes = async (path) =>
    new Uint8Array(await (await get(path)).arrayBuffer());
  const json = async (path) => (await get(path)).json();
  const text = async (path) => (await get(path)).text();
  const offline = () => {
    globalThis.fetch = () => {
      throw new Error('Unexpected network during inference');
    };
  };
  if (task === 'vlm') {
    const transformers = await import('/tf/transformers.min.js');
    transformers.env.allowLocalModels = true;
    transformers.env.allowRemoteModels = false;
    transformers.env.useBrowserCache = false;
    transformers.env.backends.onnx.wasm.wasmPaths = location.origin + '/tf/';
    transformers.env.backends.onnx.wasm.numThreads = 1;
    const image = await (await get('vision/dog.jpg')).blob();
    const vlm = await sdk.openVisionLanguage('/SmolVLM', {
      transformers,
      provider,
    });
    offline();
    try {
      return {
        provider: vlm.provider,
        answer: await vlm.ask(image, 'What animal is in the image?', {
          maxTokens: 18,
        }),
      };
    } finally {
      await vlm.close();
    }
  }
  const runtime = await import('/ort.webgpu.min.mjs');
  runtime.env.wasm.numThreads = 1;
  const options = { provider, runtime };
  let gpuAttempts = 0;
  if (task === 'fallback') {
    // Exercise auto on real WASM graphs even when the host has a working GPU.
    options.provider = 'auto';
    options.runtime = {
      Tensor: runtime.Tensor,
      InferenceSession: {
        create(model, config) {
          if (config.executionProviders[0] === 'webgpu') {
            gpuAttempts++;
            throw new Error('Test GPU unavailable');
          }
          return runtime.InferenceSession.create(model, config);
        },
      },
    };
  }
  if (['search', 'chat', 'fallback'].includes(task)) {
    const index = await sdk.openMiniLM(
      await bytes('language/minilm/model_quantized.onnx'),
      await text('language/minilm/vocab.txt'),
      options,
    );
    const chat =
      task !== 'search'
        ? await sdk.openChat(
            await bytes('chat/model_quantized.onnx'),
            await json('chat/tokenizer.json'),
            options,
          )
        : null;
    offline();
    try {
      const sample = 'A cat is looking out of the window.';
      const vector = await index.embed(sample);
      await index.upsert('pet', sample);
      await index.upsert('fruit', 'Apples and oranges');
      const [hit] = await index.search('A kitten near the window');
      const { answer, sources } = await index.answer(sample, {
        minScore: 0.99,
      });
      index.remove('pet');
      const missing = await index.answer(sample, { minScore: 0.99 });
      const result = {
        provider: index.provider,
        first: vector[0],
        norm: Math.hypot(...vector),
        id: hit.id,
        cited: answer === '[1] ' + sample && sources[0].id === 'pet',
        missing: missing.status,
      };
      if (chat) {
        const question = 'What is the capital of France?';
        const deltas = [];
        const reply = await chat.generate(question, {
          maxTokens: 7,
          onDelta: (part) => deltas.push(part),
        });
        await index.upsert('guide', 'The capital of France is Paris.');
        const settings = { chat, limit: 1, minScore: 0.1, maxTokens: 10 };
        const controller = new AbortController();
        let cancelled = false;
        let emitted = 0;
        try {
          await index.answer(question, {
            ...settings,
            signal: controller.signal,
            onDelta: () => {
              emitted++;
              controller.abort();
            },
          });
        } catch (e) {
          if (e.name !== 'AbortError') throw e;
          cancelled = true;
        }
        const events = [];
        const rag = await index.answer(question, {
          ...settings,
          onCitation: ({ marker, id }) => events.push(marker + ' ' + id),
          onDelta: (delta) => events.push(delta),
        });
        Object.assign(result, {
          reply: reply.text,
          stream: deltas.join(''),
          cancelled,
          emitted,
          citation: events.shift(),
          ragStream: events.join(''),
          chunks: events.length,
          chatProvider: chat.provider,
          gpuAttempts,
          gpuExposed: Boolean(navigator.gpu),
          rag: rag.answer,
          source: rag.sources[0]?.id,
          evidence: rag.evidence,
        });
      }
      return result;
    } finally {
      await chat?.close();
      await index.close();
    }
  }
  if (task === 'vision') {
    const image = await (await get('vision/dog.jpg')).blob();
    const classifier = await sdk.openClassifier(
      await bytes('vision/mobilenet.onnx'),
      await text('vision/imagenet.txt'),
      options,
    );
    offline();
    try {
      return {
        provider: classifier.provider,
        best: (await classifier.classify(image))[0],
      };
    } finally {
      await classifier.close();
    }
  }
  if (task === 'asr') {
    const wav = await bytes('audio/jfk.wav');
    const decoder = new OfflineAudioContext(1, 16000, 16000);
    const audio = await decoder.decodeAudioData(wav.buffer);
    const asr = await sdk.openTranscriber(
      await bytes('audio/asr/model_quantized.onnx'),
      await json('audio/asr/vocab.json'),
      options,
    );
    offline();
    try {
      const result = await asr.transcribe(audio.getChannelData(0));
      return {
        provider: asr.provider,
        text: result.text,
        count: result.words.length,
      };
    } finally {
      await asr.close();
    }
  }
  if (task === 'speech' || task === 'turn') {
    const { Language } = await import('/headtts/modules/language-en-us.mjs');
    const { createEnglishPhonemizer } = await import('/english-phonemizer.mjs');
    const phonemize = createEnglishPhonemizer(
      Language,
      await text('headtts/dictionaries/en-us.txt'),
    );
    const prefix = 'audio/kokoro-82m-v1-int8/';
    const tts = await sdk.openKokoro(
      await bytes(prefix + 'model.onnx'),
      await json(prefix + 'tokenizer.json'),
      new Float32Array((await bytes(prefix + 'af_heart.bin')).buffer),
      { ...options, phonemize },
    );
    if (task === 'turn') {
      const chat = await sdk.openChat(
        await bytes('chat/model_quantized.onnx'),
        await json('chat/tokenizer.json'),
        options,
      );
      const transcriber = await sdk.openTranscriber(
        await bytes('audio/asr/model_quantized.onnx'),
        await json('audio/asr/vocab.json'),
        options,
      );
      offline();
      try {
        const as16k = async (samples) => {
          const decoder = new OfflineAudioContext(
            1,
            Math.ceil((samples.length * 2) / 3),
            16000,
          );
          const source = decoder.createBufferSource();
          source.buffer = decoder.createBuffer(1, samples.length, 24000);
          source.buffer.copyToChannel(samples, 0);
          source.connect(decoder.destination);
          source.start();
          return (await decoder.startRendering()).getChannelData(0);
        };
        const { samples } = await tts.synthesize(
          'What is the capital of France?',
        );
        const input = await as16k(samples);
        // Synthesize a numeric value and initialism, then use the real local
        // recognizer to check they survived the phonemizer and TTS path.
        const units = await tts.synthesize('The AI saved £42.');
        const unitTranscript = await transcriber.transcribe(
          await as16k(units.samples),
        );
        const deltas = [];
        const { transcript, reply, audio } = await sdk.voiceTurn(
          { transcriber, chat, speech: tts },
          input,
          { maxTokens: 14, onDelta: (delta) => deltas.push(delta) },
        );
        return {
          provider: tts.provider,
          transcript: transcript.text,
          unitTranscript: unitTranscript.text,
          text: reply.text,
          stream: deltas.join(''),
          peak: audio.samples.reduce(
            (peak, v) => Math.max(peak, Math.abs(v)),
            0,
          ),
        };
      } finally {
        await chat.close();
        await transcriber.close();
        await tts.close();
      }
    }
    offline();
    try {
      const { sampleRate, samples } = await tts.synthesize(
        'Please open the front door.',
      );
      return {
        provider: tts.provider,
        sampleRate,
        duration: samples.length / sampleRate,
        peak: samples.reduce((max, s) => Math.max(max, Math.abs(s)), 0),
      };
    } finally {
      await tts.close();
    }
  }
  throw new Error('Unknown test ' + task);
}

async function main() {
  const server = createServer((req, res) => {
    if (process.env.VERBOSE) console.log(req.url);
    if (req.url === '/') {
      res.setHeader('Content-Type', 'text/html');
      return res.end('<!doctype html><title>Local inference</title>');
    }
    const path =
      routes.get(req.url) ||
      (/^\/ort[-.][\w.-]+\.(mjs|wasm)$/.test(req.url)
        ? join(dist, req.url.slice(1))
        : null);
    if (!path || !existsSync(path)) return res.writeHead(404).end();
    res.setHeader(
      'Content-Type',
      /\.m?js$/.test(path)
        ? 'text/javascript'
        : path.endsWith('.wasm')
          ? 'application/wasm'
          : path.endsWith('.jpg')
            ? 'image/jpeg'
            : 'application/octet-stream',
    );
    res.setHeader('Content-Length', statSync(path).size);
    res.setHeader('Cache-Control', 'no-store');
    createReadStream(path).pipe(res);
  });
  await new Promise((resolve, reject) =>
    server.once('error', reject).listen(0, '127.0.0.1', resolve),
  );
  const origin = 'http://127.0.0.1:' + server.address().port;
  try {
    for (const name of (process.env.BROWSERS || 'chrome').split(',')) {
      const browser = await (
        name === 'chrome' ? playwright.chromium : playwright[name]
      ).launch({
        ...(name === 'chrome' ? { channel: 'chrome' } : {}),
        headless: true,
      });
      try {
        for (const task of (
          process.env.TASKS || 'search,chat,vision,asr'
        ).split(',')) {
          const provider = process.env.PROVIDER || 'wasm';
          const page = await browser.newPage();
          const external = [];
          await page.route('**/*', (route) => {
            if (new URL(route.request().url()).origin === origin)
              return route.continue();
            external.push(route.request().url());
            return route.abort();
          });
          page.on('pageerror', (error) =>
            console.error(error.message, error.stack),
          );
          if (process.env.VERBOSE)
            page.on('console', (msg) => console.log(msg.text().slice(0, 200)));
          try {
            await page.goto(origin);
            let timer;
            const timeout = new Promise((_, reject) => {
              timer = setTimeout(
                () => reject(new Error(name + ' ' + task + ' timed out')),
                600000,
              );
            });
            const result = await Promise.race([
              page.evaluate(exercise, { task, provider }),
              timeout,
            ]).finally(() => clearTimeout(timer));
            console.log(name, task, JSON.stringify(result));
            assert.deepEqual(external, []);
            if (task === 'fallback') {
              assert.equal(result.provider, 'wasm');
              assert.equal(result.chatProvider, 'wasm');
              assert.equal(result.gpuAttempts, result.gpuExposed ? 2 : 0);
            } else if (provider !== 'auto')
              assert.equal(result.provider, provider);
            if (['search', 'chat', 'fallback'].includes(task)) {
              assert.ok(
                Math.abs(result.first - 0.1158344) < 0.02 &&
                  Math.abs(result.norm - 1) < 1e-5,
              );
              assert.equal(result.id, 'pet');
              assert.equal(result.cited, true);
              assert.equal(result.missing, 'no_match');
            }
            if (task === 'chat' || task === 'fallback') {
              assert.match(result.reply, /Paris/i);
              assert.equal(result.stream, result.reply);
              assert.equal(result.cancelled, true);
              assert.equal(result.emitted, 1);
              assert.equal(result.citation, '[1] guide');
              assert.equal(result.ragStream, result.rag);
              assert.ok(result.chunks > 1);
              assert.equal(result.source, 'guide');
              assert.match(
                result.evidence,
                /^\[1\] The capital of France is Paris\./,
              );
              assert.match(result.rag, /Paris/i);
            }
            if (task === 'vision') assert.equal(result.best.label, 'Samoyed');
            if (task === 'asr') {
              assert.match(result.text, /YOUR COUNTRY/);
              assert.ok(result.count >= 12);
            }
            if (task === 'speech') {
              assert.equal(result.sampleRate, 24000);
              assert.ok(
                result.duration > 0.5 &&
                  result.duration < 5 &&
                  result.peak > 0.05,
              );
            }
            if (task === 'turn') {
              assert.match(result.transcript, /FRANCE/);
              assert.match(result.unitTranscript, /\bA ?I\b.*FORTY TWO POUNDS/);
              assert.ok(
                result.text &&
                  result.stream === result.text &&
                  result.peak > 0.05,
              );
            }
            if (task === 'vlm')
              assert.match(result.answer, /dog|samoyed|puppy/i);
          } finally {
            await page.close();
          }
        }
      } finally {
        await browser.close();
      }
    }
  } finally {
    server.close();
    server.closeAllConnections();
  }
}
main().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
