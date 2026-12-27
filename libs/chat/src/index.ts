import {
  type Acceleration,
  type GgufAcceleration,
  type ChatTemplate,
  type ToolCall,
  type ToolRouting,
  type ToolDefinition,
  type ObjectSchema,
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
  acceleration?: Acceleration;
  ggufAcceleration?: GgufAcceleration;
  chatTemplate?: ChatTemplate;
  maxTokens?: number;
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
  {
    modelPath = '',
    provider,
    onDelta,
    signal,
    acceleration,
    ggufAcceleration,
    chatTemplate,
    maxTokens,
  }: ChatOptions = {},
): Promise<string> {
  if (!prompt.trim()) throw new TypeError('Expected a non-empty prompt');
  if (signal?.aborted) throw cancelled();
  if (
    (provider ??
      (modelPath && !/\.gguf$/i.test(modelPath) ? 'platform' : 'sdk')) === 'sdk'
  ) {
    if (modelPath && !modelPath.startsWith('/'))
      throw new TypeError('Expected an absolute local model path');
    const request = {
      op: 'chat',
      prompt,
      acceleration,
      ggufAcceleration,
      chatTemplate,
      maxTokens,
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

/** These operations return a complete JSON value only after decoding succeeds. */
export type StructuredOptions = Pick<
  ChatOptions,
  | 'modelPath'
  | 'maxTokens'
  | 'acceleration'
  | 'chatTemplate'
  | 'ggufAcceleration'
>;

async function structuredRequest(prompt: string, options: StructuredOptions) {
  if (!prompt.trim()) throw new TypeError('Expected a non-empty prompt');
  const { modelPath, maxTokens, acceleration, chatTemplate, ggufAcceleration } =
    options;
  if (modelPath && !modelPath.startsWith('/'))
    throw new TypeError('Expected an absolute local model path');
  return {
    prompt,
    maxTokens,
    acceleration,
    ggufAcceleration,
    chatTemplate,
    modelPath: modelPath || (await prepareDefaultModel('chat')),
  };
}

export async function generateStructured(
  prompt: string,
  schema: ObjectSchema,
  options: StructuredOptions = {},
) {
  return executeLocal({
    op: 'chat.structured',
    schema,
    ...(await structuredRequest(prompt, options)),
  });
}

export type ToolOptions = StructuredOptions &
  (
    | { toolRouting?: never; toolChoice?: string }
    | { toolRouting: ToolRouting; toolChoice?: 'auto' }
  );

/** Returns a proposal only. The caller decides whether to execute it. */
export async function selectTool(
  prompt: string,
  tools: readonly ToolDefinition[],
  options: ToolOptions = {},
): Promise<ToolCall | null> {
  if (options.toolRouting !== undefined) {
    if (!prompt.trim()) throw new TypeError('Expected a non-empty prompt');
    if (!options.toolRouting?.modelPath?.startsWith('/'))
      throw new TypeError('Expected an absolute local encoder path');
    if (options.toolChoice !== undefined && options.toolChoice !== 'auto')
      throw new TypeError('Semantic routing requires automatic tool choice');
    if (options.modelPath && !options.modelPath.startsWith('/'))
      throw new TypeError('Expected an absolute local model path');
    // Keep semantic routing offline. Only a selected tool with fields needs
    // the caller-provided generator, and nothing is downloaded on abstention.
    return executeLocal({
      op: 'chat.tools',
      tools,
      prompt,
      toolChoice: options.toolChoice,
      toolRouting: options.toolRouting,
      modelPath: options.modelPath,
      maxTokens: options.maxTokens,
      acceleration: options.acceleration,
      ggufAcceleration: options.ggufAcceleration,
      chatTemplate: options.chatTemplate,
    });
  }
  return executeLocal({
    op: 'chat.tools',
    tools,
    toolChoice: options.toolChoice,
    ...(await structuredRequest(prompt, options)),
  });
}

/** Only pass handlers that the application authorizes for this request. */
export async function callTool<T>(
  prompt: string,
  tools: readonly (ToolDefinition & {
    run: (args: Record<string, unknown>) => T | Promise<T>;
  })[],
  options: ToolOptions = {},
) {
  const call = await selectTool(
    prompt,
    tools.map(({ name, description, parameters }) => ({
      name,
      description,
      parameters,
    })),
    options,
  );
  if (!call) return null;
  const tool = tools.find((t) => t.name === call.name);
  if (!tool) throw new Error('Unregistered tool');
  return { call, result: await tool.run(call.arguments) };
}
