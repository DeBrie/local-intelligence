import { checkpoint, emit, openGraph, release, row } from './runtime.mjs';

const VOCAB = 49152;
const utf8 = new TextEncoder();

// ByteLevel BPE with the SmolLM2 digits pre-tokenizer. Reserved ChatML
// symbols are inserted by the template only, never by user-supplied text.
export function smolTokenizer(tokenizer) {
  const { vocab, merges } = tokenizer.model;
  if (
    Object.keys(vocab).length !== VOCAB ||
    vocab['<|im_start|>'] !== 1 ||
    vocab['<|im_end|>'] !== 2
  )
    throw new Error('Expected a SmolLM2 tokenizer');
  const alphabet = new Map();
  const ids = [];
  let extra = 256;
  for (let byte = 0; byte < 256; byte++) {
    const symbol = String.fromCodePoint(
      (byte >= 33 && byte <= 126) || (byte >= 161 && byte <= 172) || byte >= 174
        ? byte
        : extra++,
    );
    alphabet.set(symbol, byte);
    ids.push(vocab[symbol]);
  }
  const pieces = [];
  for (const [symbol, id] of Object.entries(vocab)) {
    if (!Number.isInteger(id) || id < 0 || id >= VOCAB || pieces[id] || !symbol)
      throw new Error('Invalid token id');
    pieces[id] = Uint8Array.from(symbol, (ch) => {
      if (!alphabet.has(ch)) throw new Error('Invalid token byte');
      return alphabet.get(ch);
    });
  }
  const pairs = new Map();
  merges.forEach((pair, i) => {
    const [left, right] = pair.split(' ');
    const id = vocab[left + right];
    if (
      id !== i + 252 ||
      !Object.hasOwn(vocab, left) ||
      !Object.hasOwn(vocab, right)
    )
      throw new Error('Invalid merge rank');
    pairs.set(vocab[left] * VOCAB + vocab[right], id);
  });

  function encode(text) {
    const result = [];
    const pattern =
      /'s|'t|'re|'ve|'m|'ll|'d| ?\p{L}+|\p{N}| ?[^\s\p{L}\p{N}]+|\s+(?=\p{N})|\s+(?!\S)|\s+/gu;
    for (const [part] of text.matchAll(pattern)) {
      const bytes = utf8.encode(part);
      if (bytes.length > 2048) throw new Error('Overlong BPE input piece');
      let tokens = Array.from(bytes, (byte) => {
        if (ids[byte] === undefined)
          throw new Error('Unsupported control character');
        return ids[byte];
      });
      while (tokens.length > 1) {
        let best = VOCAB;
        let target;
        for (let i = 1; i < tokens.length; i++) {
          const key = tokens[i - 1] * VOCAB + tokens[i];
          const rank = pairs.get(key);
          if (rank < best) {
            target = key;
            best = rank;
          }
        }
        if (target === undefined) break;
        const merged = [];
        for (let i = 0; i < tokens.length; i++) {
          if (tokens[i] * VOCAB + tokens[i + 1] === target) {
            merged.push(best);
            i++;
          } else merged.push(tokens[i]);
        }
        tokens = merged;
      }
      result.push(...tokens);
    }
    return result;
  }
  function template(prompt) {
    const messages =
      typeof prompt === 'string' ? [{ role: 'user', content: prompt }] : prompt;
    if (
      !Array.isArray(messages) ||
      !messages.length ||
      messages.length > 128 ||
      messages.at(-1)?.role !== 'user'
    )
      throw new Error('Expected a conversation ending with a user message');
    const turns =
      messages[0].role === 'system'
        ? messages
        : [
            {
              role: 'system',
              content:
                'You are a helpful AI assistant named SmolLM, trained by Hugging Face',
            },
            ...messages,
          ];
    const tokens = [1];
    for (const [i, { role, content }] of turns.entries()) {
      if (
        !(
          role === 'user' ||
          role === 'assistant' ||
          (role === 'system' && i === 0)
        ) ||
        typeof content !== 'string' ||
        !content.trim() ||
        content.length > 65536
      )
        throw new Error('Invalid chat message');
      const part = encode(role + '\n' + content);
      if (part.length > 8192) throw new Error('Context window exceeded');
      tokens.push(...part, 2, 198, 1);
      if (tokens.length > 8192) throw new Error('Context window exceeded');
    }
    return [...tokens, ...encode('assistant\n')];
  }
  return { pieces, encode, template };
}

export async function openChat(bytes, tokenizer, options) {
  const { pieces, template } = smolTokenizer(tokenizer);
  const graph = await openGraph(bytes, options);
  const layers = (graph.inputNames.length - 3) / 2;
  if (![30, 32].includes(layers)) {
    await graph.close();
    throw new Error('Expected a cached SmolLM2 graph');
  }
  const heads = layers === 30 ? 3 : 5;
  async function generate(prompt, options = {}) {
    const { maxTokens = 64, signal } = options;
    checkpoint(signal);
    if (!Number.isInteger(maxTokens) || maxTokens < 1 || maxTokens > 4096)
      throw new Error('Invalid generation budget');
    const tokens = template(prompt);
    if (tokens.length + maxTokens > 8192)
      throw new Error('Context window exceeded');
    let past = {};
    let length = 0;
    async function step(ids) {
      checkpoint(signal);
      const feeds = {
        ...past,
        input_ids: row(graph, ids),
        position_ids: row(
          graph,
          ids.map((_, i) => length + i),
        ),
        attention_mask: row(
          graph,
          new BigInt64Array(length + ids.length).fill(1n),
        ),
      };
      past = {};
      let outputs;
      try {
        outputs = await graph.run(feeds);
        checkpoint(signal);
        const logits = outputs.logits;
        if (logits?.dims.join() !== '1,' + ids.length + ',' + VOCAB)
          throw new Error('Invalid chat logits');
        const scores = logits.data.subarray(-VOCAB);
        let token = 0;
        for (let i = 0; i < scores.length; i++) {
          if (!Number.isFinite(scores[i])) throw new Error('Non-finite logits');
          if (scores[i] > scores[token]) token = i;
        }
        for (const name of Object.keys(outputs))
          if (name.startsWith('present.')) {
            past['past_key_values.' + name.slice(8)] = outputs[name];
            delete outputs[name];
          }
        if (Object.keys(past).length !== 2 * layers)
          throw new Error('Missing key/value cache');
        length += ids.length;
        return token;
      } finally {
        release(feeds);
        release(outputs);
      }
    }
    try {
      for (let i = 0; i < layers; i++)
        for (const kind of ['key', 'value']) {
          past['past_key_values.' + i + '.' + kind] = new graph.Tensor(
            'float32',
            new Float32Array(0),
            [1, heads, 0, 64],
          );
        }
      let token;
      for (let i = 0; i < tokens.length; i += 64)
        token = await step(tokens.slice(i, i + 64));
      let text = '';
      let generated = 0;
      const decoder = new TextDecoder('utf-8', { fatal: true });
      while (token >= 17 && generated < maxTokens) {
        const delta = decoder.decode(pieces[token], { stream: true });
        text += delta;
        generated++;
        await emit(delta, options);
        if (generated === maxTokens) break;
        // Allow UI cancellation even on single-threaded WASM.
        await new Promise((resolve) => setTimeout(resolve, 0));
        token = await step([token]);
      }
      return {
        text,
        finishReason: generated === maxTokens ? 'length' : 'stop',
        promptTokens: tokens.length,
        completionTokens: generated,
      };
    } finally {
      release(past);
    }
  }
  return {
    get provider() {
      return graph.provider;
    },
    generate,
    close: graph.close,
  };
}
