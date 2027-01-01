import { checkpoint, emit } from './runtime.mjs';

const context = 2048;
const active = new WeakSet();

// Only the template supplies ChatML delimiters. Tokenize message content
// with special-token parsing disabled, even for literal ChatML strings.
async function template(model, prompt, maxTokens, signal) {
  const turns =
    typeof prompt === 'string' ? [{ role: 'user', content: prompt }] : prompt;
  if (
    !Array.isArray(turns) ||
    turns.length > 128 ||
    turns.at(-1)?.role !== 'user'
  )
    throw new Error('Expected a conversation ending with a user message');
  const messages = turns.map(({ role, content }, i) => {
    if (
      !(
        role === 'user' ||
        role === 'assistant' ||
        (i === 0 && role === 'system')
      ) ||
      typeof content !== 'string' ||
      !content.trim() ||
      content.length > 65536
    )
      throw new Error('Invalid chat message');
    return { role, content };
  });
  if (messages[0].role !== 'system')
    messages.unshift({
      role: 'system',
      content:
        'You are a helpful AI assistant named SmolLM, trained by Hugging Face',
    });
  const ids = [1];
  for (const { role, content } of messages) {
    checkpoint(signal);
    const row = await model.tokenize(role + '\n' + content, false);
    if (ids.length + row.length + 3 + maxTokens > context)
      throw new Error('Context window exceeded');
    ids.push(...row, 2, 198, 1);
  }
  ids.push(...(await model.tokenize('assistant\n', false)));
  if (ids.length + maxTokens > context)
    throw new Error('Context window exceeded');
  return ids;
}

/** Take ownership of a fresh Wllama instance configured with local WASM. */
export async function openGgufChat(blob, model) {
  if (!(blob instanceof Blob) || !blob.size || blob.size > 256 * 1024 * 1024)
    throw new TypeError('Expected one local GGUF blob up to 256 MiB');
  if (active.has(model) || model.isModelLoaded())
    throw new Error('Expected an unused Wllama instance');
  active.add(model);
  const exit = async () => {
    try {
      await model.exit();
    } finally {
      active.delete(model);
    }
  };
  try {
    if ((await blob.slice(0, 4).text()) !== 'GGUF')
      throw new Error('Invalid GGUF header');
    await model.loadModel([blob], {
      n_ctx: context,
      n_batch: 64,
      n_threads: 1,
    });
    const { meta, hparams } = model.getModelMetadata();
    if (
      meta['general.basename'] !== 'smollm2' ||
      meta['general.file_type'] !== '15' ||
      hparams.nVocab !== 49152 ||
      hparams.nLayer !== 30 ||
      hparams.nCtxTrain < context ||
      (await model.lookupToken('<|im_start|>')) !== 1 ||
      (await model.lookupToken('<|im_end|>')) !== 2 ||
      (await model.lookupToken('\n')) !== 198
    )
      throw new Error('Expected SmolLM2 135M Q4_K_M with ChatML');
  } catch (error) {
    await exit();
    throw error;
  }
  let busy = false;
  let closed;
  return {
    provider: 'wasm',
    async generate(prompt, options = {}) {
      if (closed) throw new Error('Chat closed');
      if (busy) throw new Error('Chat busy');
      const { maxTokens = 64, signal } = options;
      if (!Number.isInteger(maxTokens) || maxTokens < 1 || maxTokens >= context)
        throw new Error('Invalid generation budget');
      checkpoint(signal);
      busy = true;
      try {
        const ids = await template(model, prompt, maxTokens, signal);
        checkpoint(signal);
        await model.kvClear();
        await model.samplingInit({ temp: 0 });
        await model.samplingAccept(ids);
        for (let i = 0; i < ids.length; i += 64) {
          checkpoint(signal);
          await model.decode(ids.slice(i, i + 64), {});
        }
        let text = '';
        let completionTokens = 0;
        const decoder = new TextDecoder();
        while (completionTokens < maxTokens) {
          checkpoint(signal);
          const { token, piece } = await model.samplingSample();
          checkpoint(signal);
          if (model.isTokenEOG(token) || token < 17) break;
          const part = decoder.decode(piece, { stream: true });
          await emit(part, options);
          text += part;
          completionTokens++;
          if (completionTokens < maxTokens) {
            await model.samplingAccept([token]);
            await model.decode([token], {});
          }
        }
        return {
          text,
          finishReason: completionTokens === maxTokens ? 'length' : 'stop',
          promptTokens: ids.length,
          completionTokens,
        };
      } finally {
        busy = false;
      }
    },
    async close() {
      if (busy) throw new Error('Chat busy');
      closed ??= exit();
      await closed;
    },
  };
}
