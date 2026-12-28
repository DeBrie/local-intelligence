/** Load application-provided ONNX bytes. The SDK never fetches weights. */
export async function openGraph(bytes, { provider = 'auto', runtime } = {}) {
  if (!(bytes instanceof Uint8Array) || !bytes.length)
    throw new TypeError('Expected ONNX bytes');
  if (!['auto', 'wasm', 'webgpu'].includes(provider))
    throw new TypeError('Invalid provider');
  const ort = runtime ?? (await import('onnxruntime-web/webgpu'));
  let session;
  let selected = 'wasm';
  if (
    provider === 'webgpu' ||
    (provider === 'auto' && globalThis.navigator?.gpu)
  ) {
    try {
      session = await ort.InferenceSession.create(bytes, {
        executionProviders: ['webgpu'],
      });
      selected = 'webgpu';
    } catch (error) {
      if (provider === 'webgpu') throw error;
    }
  }
  session ??= await ort.InferenceSession.create(bytes, {
    executionProviders: ['wasm'],
  });
  // Retain weights only while automatic fallback is still possible.
  if (provider !== 'auto' || selected !== 'webgpu') bytes = null;
  let closed = false;
  return {
    get provider() {
      return selected;
    },
    inputNames: session.inputNames,
    Tensor: ort.Tensor,
    async run(feeds) {
      if (closed) throw new Error('Graph closed');
      try {
        return await session.run(feeds);
      } catch (error) {
        // Some WebGPU kernels compile lazily on their first invocation.
        if (provider !== 'auto' || selected !== 'webgpu' || closed) throw error;
        const fallback = await ort.InferenceSession.create(bytes, {
          executionProviders: ['wasm'],
        });
        bytes = null;
        const old = session;
        session = fallback;
        selected = 'wasm';
        await old.release();
        return session.run(feeds);
      }
    },
    async close() {
      if (!closed) {
        closed = true;
        bytes = null;
        await session.release();
      }
    },
  };
}

export function release(tensors) {
  if (tensors) for (const tensor of Object.values(tensors)) tensor.dispose();
}

export function checkpoint(signal) {
  if (signal?.aborted) throw new DOMException('Cancelled', 'AbortError');
}

export async function emit(delta, { signal, onDelta }) {
  checkpoint(signal);
  if (delta && (await onDelta?.(delta)) === false)
    throw new DOMException('Cancelled', 'AbortError');
  checkpoint(signal);
}

export function row(graph, values) {
  return new graph.Tensor('int64', BigInt64Array.from(values, BigInt), [
    1,
    values.length,
  ]);
}
