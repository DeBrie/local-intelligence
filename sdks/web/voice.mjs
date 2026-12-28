import { checkpoint, emit, openGraph, release, row } from './runtime.mjs';

/** English Wav2Vec2 CTC. Feed mono floating point samples at 16 kHz. */
export async function openTranscriber(bytes, vocabulary, options) {
  const labels = [];
  for (const [text, id] of Object.entries(vocabulary)) {
    if (!Number.isInteger(id) || id < 0 || id >= 32 || labels[id] !== undefined)
      throw new Error('Invalid CTC vocabulary');
    labels[id] = text;
  }
  if (
    labels[0] !== '<pad>' ||
    labels[4] !== '|' ||
    Object.keys(labels).length !== 32
  )
    throw new Error('Expected English Wav2Vec2 labels');
  const graph = await openGraph(bytes, options);
  async function transcribe(samples, options = {}) {
    checkpoint(options.signal);
    if (
      !(samples instanceof Float32Array) ||
      samples.length < 400 ||
      samples.length > 16_000 * 30 ||
      !samples.every(Number.isFinite)
    )
      throw new Error('Expected 25 ms to 30 seconds of mono 16 kHz PCM');
    const mean = samples.reduce((sum, x) => sum + x, 0) / samples.length;
    const variance =
      samples.reduce((sum, x) => sum + (x - mean) ** 2, 0) / samples.length;
    const scale = Math.sqrt(variance + 1e-7);
    const normalized = samples.map((x) => (x - mean) / scale);
    const feeds = {
      input_values: new graph.Tensor('float32', normalized, [
        1,
        samples.length,
      ]),
    };
    let output;
    try {
      output = await graph.run(feeds);
      checkpoint(options.signal);
      const frames = 1 + Math.floor((samples.length - 400) / 320);
      const logits = output.logits;
      if (
        logits?.dims.join() !== '1,' + frames + ',32' ||
        !logits.data.every(Number.isFinite)
      )
        throw new Error('Expected Wav2Vec2 logits');
      const words = [];
      let previous = 0;
      let word;
      for (let frame = 0; frame < frames; frame++) {
        const start = frame * 32;
        let id = 0;
        for (let k = 1; k < 32; k++)
          if (logits.data[start + k] > logits.data[start + id]) id = k;
        if (id === 4) word = undefined;
        if (id > 4) {
          if (!word) {
            word = { text: '', start: frame * 0.02 };
            words.push(word);
          }
          if (id !== previous) word.text += labels[id];
          word.end = frame * 0.02 + 0.025;
        }
        previous = id;
      }
      for (const [i, word] of words.entries())
        await emit((i ? ' ' : '') + word.text, options);
      return { text: words.map((w) => w.text).join(' '), words };
    } finally {
      release(feeds);
      release(output);
    }
  }
  return {
    get provider() {
      return graph.provider;
    },
    transcribe,
    close: graph.close,
  };
}

/** Kokoro v1. Supply an offline English phonemizer and one local voice. */
export async function openKokoro(
  bytes,
  tokenizer,
  voice,
  { phonemize, ...options } = {},
) {
  const vocab = tokenizer.model.vocab;
  if (
    vocab.$ !== 0 ||
    vocab[' '] !== 16 ||
    !(voice instanceof Float32Array) ||
    voice.length !== 510 * 256 ||
    !voice.every(Number.isFinite)
  )
    throw new Error('Expected a Kokoro tokenizer and voice');
  if (typeof phonemize !== 'function')
    throw new Error('Supply a local English phonemizer');
  const graph = await openGraph(bytes, options);
  async function synthesize(text, { signal, speed = 1 } = {}) {
    checkpoint(signal);
    if (
      typeof text !== 'string' ||
      !text.trim() ||
      text.length > 4096 ||
      !Number.isFinite(speed) ||
      speed < 0.5 ||
      speed > 2
    )
      throw new Error('Invalid speech input');
    const phones = await phonemize(text, 'en-us');
    checkpoint(signal);
    // Convert common eSpeak diphthongs and affricates to Kokoro's alphabet.
    const ipa = (Array.isArray(phones) ? phones.join(' ') : phones)
      .replaceAll('tʃ', 'ʧ')
      .replaceAll('dʒ', 'ʤ')
      .replaceAll('oʊ', 'O')
      .replaceAll('aɪ', 'I')
      .replaceAll('aʊ', 'W')
      .replaceAll('ɔɪ', 'Y')
      .replaceAll('eɪ', 'A')
      .replaceAll('g', 'ɡ')
      .trim();
    const ids = Array.from(ipa, (symbol) => vocab[symbol]);
    if (
      !ids.length ||
      ids.length > 510 ||
      ids.some((id) => !Number.isInteger(id) || id < 1 || id >= 178)
    )
      throw new Error('Expected 1–510 supported Kokoro phonemes');
    const feeds = {
      input_ids: row(graph, [0, ...ids, 0]),
      style: new graph.Tensor(
        'float32',
        voice.slice((ids.length - 1) * 256, ids.length * 256),
        [1, 256],
      ),
      speed: new graph.Tensor('float32', Float32Array.of(speed), [1]),
    };
    let output;
    try {
      output = await graph.run(feeds);
      checkpoint(signal);
      const waveform = output.waveform?.data;
      if (!waveform?.length || !waveform.every(Number.isFinite))
        throw new Error('Invalid Kokoro waveform');
      const peak = waveform.reduce((p, s) => Math.max(p, Math.abs(s)), 1);
      return { samples: waveform.map((s) => s / peak), sampleRate: 24000 };
    } finally {
      release(feeds);
      release(output);
    }
  }
  return {
    get provider() {
      return graph.provider;
    },
    synthesize,
    close: graph.close,
  };
}
