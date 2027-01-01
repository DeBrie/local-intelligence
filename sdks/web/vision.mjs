import { checkpoint, openGraph, release } from './runtime.mjs';

function validateImage(blob) {
  if (
    !(blob instanceof Blob) ||
    !/^image\/(jpeg|png|webp)$/.test(blob.type) ||
    blob.size > 16 * 1024 * 1024
  )
    throw new Error('Expected a local JPEG, PNG or WebP up to 16 MiB');
}

export async function openClassifier(bytes, labelsText, options) {
  const labels = labelsText.trim().split(/\r?\n/);
  if (labels.length !== 1000 || labels.some((label) => !label.trim()))
    throw new Error('Expected ImageNet labels');
  const graph = await openGraph(bytes, options);
  async function classify(blob, { limit = 5, signal } = {}) {
    checkpoint(signal);
    validateImage(blob);
    if (!Number.isInteger(limit) || limit < 1 || limit > 1000)
      throw new Error('Invalid result limit');
    const bitmap = await createImageBitmap(blob);
    const plane = 224 * 224;
    const pixels = new Float32Array(plane * 3);
    try {
      if (bitmap.width * bitmap.height > 24000000)
        throw new Error('Image exceeds 24 megapixels');
      const canvas = new OffscreenCanvas(224, 224);
      const ctx = canvas.getContext('2d');
      const side = Math.max(
        1,
        Math.floor((Math.min(bitmap.width, bitmap.height) * 224) / 256),
      );
      ctx.imageSmoothingQuality = 'high';
      ctx.drawImage(
        bitmap,
        Math.floor((bitmap.width - side) / 2),
        Math.floor((bitmap.height - side) / 2),
        side,
        side,
        0,
        0,
        224,
        224,
      );
      const { data } = ctx.getImageData(0, 0, 224, 224);
      for (let i = 0; i < plane; i++) {
        pixels[i] = (data[4 * i] / 255 - 0.485) / 0.229;
        pixels[i + plane] = (data[4 * i + 1] / 255 - 0.456) / 0.224;
        pixels[i + 2 * plane] = (data[4 * i + 2] / 255 - 0.406) / 0.225;
      }
    } finally {
      bitmap.close();
    }
    checkpoint(signal);
    const feeds = {
      [graph.inputNames[0]]: new graph.Tensor(
        'float32',
        pixels,
        [1, 3, 224, 224],
      ),
    };
    let output;
    try {
      output = await graph.run(feeds);
      checkpoint(signal);
      const [scores] = Object.values(output);
      if (
        scores?.dims.join() !== '1,1000' ||
        !scores.data.every(Number.isFinite)
      )
        throw new Error('Invalid image classification output');
      const max = Math.max(...scores.data);
      const probs = scores.data.map((s) => Math.exp(s - max));
      const total = probs.reduce((sum, p) => sum + p, 0);
      return labels
        .map((label, i) => ({ label, confidence: probs[i] / total }))
        .sort((a, b) => b.confidence - a.confidence)
        .slice(0, limit);
    } finally {
      release(feeds);
      release(output);
    }
  }
  return {
    get provider() {
      return graph.provider;
    },
    classify,
    close: graph.close,
  };
}

/** SmolVLM-256M, with an application-supplied local Transformers.js runtime. */
export async function openVisionLanguage(
  folder,
  { transformers, provider = 'wasm', onProgress } = {},
) {
  if (typeof folder !== 'string' || !/^\/(?:[\w-]+\/)*[\w-]+$/.test(folder))
    throw new Error('Expected an origin-relative local model folder');
  if (!['webgpu', 'wasm', 'auto'].includes(provider))
    throw new Error('Invalid provider');
  const {
    env,
    RawImage,
    AutoProcessor,
    AutoModelForVision2Seq,
    InterruptableStoppingCriteria,
  } = transformers;
  if (env.allowRemoteModels !== false || env.allowLocalModels !== true)
    throw new Error('Configure Transformers.js for local files only');
  const settings = { local_files_only: true };
  if (onProgress)
    settings.progress_callback = ({ status, file, loaded }) => {
      if (status === 'progress') onProgress(file, loaded);
    };
  const processor = await AutoProcessor.from_pretrained(folder, settings);
  let selected =
    provider === 'auto'
      ? globalThis.navigator?.gpu
        ? 'webgpu'
        : 'wasm'
      : provider;
  const load = () =>
    AutoModelForVision2Seq.from_pretrained(folder, {
      ...settings,
      dtype: 'q8',
      device: selected,
    });
  let model;
  try {
    model = await load();
  } catch (e) {
    if (provider !== 'auto' || selected !== 'webgpu') throw e;
    selected = 'wasm';
    model = await load();
  }
  let closed = false;
  async function ask(blob, question, { signal, maxTokens = 48 } = {}) {
    checkpoint(signal);
    if (closed) throw new Error('Graph closed');
    validateImage(blob);
    if (
      typeof question !== 'string' ||
      !question.trim() ||
      question.length > 2048 ||
      question.includes('<') ||
      !Number.isInteger(maxTokens) ||
      maxTokens < 1 ||
      maxTokens > 256
    )
      throw new Error('Invalid image question');
    const image = await RawImage.fromBlob(blob);
    if (image.width * image.height > 16000000)
      throw new Error('Image exceeds 16 megapixels');
    const prompt = processor.apply_chat_template(
      [
        {
          role: 'user',
          content: [{ type: 'image' }, { type: 'text', text: question }],
        },
      ],
      { add_generation_prompt: true, tokenize: false },
    );
    const inputs = await processor(prompt, image, {
      do_image_splitting: false,
    });
    const stop = new InterruptableStoppingCriteria();
    const interrupt = () => stop.interrupt();
    signal?.addEventListener('abort', interrupt, { once: true });
    let output;
    try {
      checkpoint(signal);
      output = await model.generate({
        ...inputs,
        max_new_tokens: maxTokens,
        do_sample: false,
        stopping_criteria: [stop],
      });
      checkpoint(signal);
      const ids = output.tolist()[0].slice(inputs.input_ids.dims[1]);
      return processor.tokenizer
        .decode(ids, { skip_special_tokens: true })
        .trim();
    } finally {
      signal?.removeEventListener('abort', interrupt);
      output?.dispose();
      for (const tensor of Object.values(inputs)) tensor?.dispose?.();
    }
  }
  return {
    provider: selected,
    ask,
    async close() {
      if (!closed) {
        closed = true;
        await model.dispose();
      }
    },
  };
}
