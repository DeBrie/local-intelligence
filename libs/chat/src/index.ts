import {
  executeLocal,
  initialize,
  LocalIntelligenceError,
  prepareDefaultModel,
  streamLocal,
} from '@local-intelligence/core';
import {
  NativeEventEmitter,
  Platform,
  TurboModuleRegistry,
  type TurboModule,
} from 'react-native';

interface Chat extends TurboModule {
  generate(
    id: string,
    prompt: string,
    modelPath: string,
    stream: boolean,
  ): Promise<string>;
  cancel(id: string): void;
  addListener(eventName: string): void;
  removeListeners(count: number): void;
}

export interface ChatOptions {
  /** Existing MediaPipe paths select the platform adapter by default. */
  modelPath?: string;
  provider?: 'platform' | 'sdk';
  onDelta?: (delta: string) => void;
  signal?: AbortSignal;
}

let nextId = 0;
const cancelled = () =>
  new LocalIntelligenceError('Generation cancelled', 'CANCELLED');

// An abort stops this caller waiting without cancelling another caller's download.
async function prepareChat(signal?: AbortSignal): Promise<string> {
  if (!signal) return prepareDefaultModel('chat');
  let abort!: () => void;
  const interrupted = new Promise<never>((_, reject) => {
    abort = () => reject(cancelled());
    signal.addEventListener('abort', abort);
  });
  try {
    return await Promise.race([prepareDefaultModel('chat'), interrupted]);
  } finally {
    signal.removeEventListener('abort', abort);
  }
}

/** Generate text locally. The first call downloads the default model if needed. */
export async function generate(
  prompt: string,
  { modelPath = '', provider, onDelta, signal }: ChatOptions = {},
): Promise<string> {
  if (!prompt.trim()) throw new TypeError('Expected a non-empty prompt');
  if (signal?.aborted) throw cancelled();
  if ((provider ?? (modelPath ? 'platform' : 'sdk')) === 'sdk') {
    if (modelPath && !modelPath.startsWith('/'))
      throw new TypeError('Expected an absolute local model path');
    const request = {
      op: 'chat',
      prompt,
      modelPath: modelPath || (await prepareChat(signal)),
    } as const;
    if (signal?.aborted) throw cancelled();
    if (!onDelta && !signal) return executeLocal(request);
    let delivered = 0;
    const result = await streamLocal(
      request,
      (delta) => {
        onDelta?.(delta);
        delivered += delta.length;
        return true;
      },
      signal,
    );
    if (signal?.aborted) throw cancelled();
    if (delivered < result.length) onDelta?.(result.slice(delivered));
    if (signal?.aborted) throw cancelled();
    return result;
  }

  if (Platform.OS === 'android' && !modelPath.startsWith('/'))
    throw new TypeError('Android requires an absolute local model path');
  await initialize();
  if (signal?.aborted) throw cancelled();

  const native = TurboModuleRegistry.getEnforcing<Chat>(
    'LocalIntelligenceChat',
  );
  const id = String(++nextId);
  const cancel = () => native.cancel(id);
  let delivered = 0;
  let callbackFailure: { error: unknown } | undefined;
  const subscription = onDelta
    ? new NativeEventEmitter(native).addListener(
        'LocalIntelligenceChatDelta',
        (event: { id: string; delta: string }) => {
          if (event.id !== id || signal?.aborted || callbackFailure) return;
          try {
            onDelta(event.delta);
            delivered += event.delta.length;
          } catch (error) {
            callbackFailure = { error };
            cancel();
          }
        },
      )
    : undefined;
  signal?.addEventListener('abort', cancel);
  try {
    const result = await native.generate(id, prompt, modelPath, !!onDelta);
    // MediaPipe may complete the native promise before delivering its last fragment.
    if (!callbackFailure && !signal?.aborted && delivered < result.length)
      onDelta?.(result.slice(delivered));
    if (callbackFailure) throw callbackFailure.error;
    if (signal?.aborted) throw cancelled();
    return result;
  } catch (error) {
    if (callbackFailure) throw callbackFailure.error;
    if (signal?.aborted) throw cancelled();
    throw error;
  } finally {
    signal?.removeEventListener('abort', cancel);
    subscription?.remove();
  }
}
