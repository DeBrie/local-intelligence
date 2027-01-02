import { Worker } from 'node:worker_threads';
import { resolve } from 'node:path';
import { randomUUID } from 'node:crypto';
import { createClient, type LocalAIOptions } from '../../libs/core/src/localAI';

export type * from '../../libs/core/src/sdkTypes';
import type {
  ModelInfoEntry,
  ManagedModel,
  ModelAction,
  StreamRequest,
  Request,
  Responses,
} from '../../libs/core/src/sdkTypes';

type Listener = (delta: string) => boolean;
const target = `${process.platform}-${process.arch}`;
if (
  !['linux-x64', 'linux-arm64', 'darwin-x64', 'darwin-arm64'].includes(target)
) {
  throw new Error(`@local-intelligence/sdk does not support ${target}`);
}
const native: {
  execute(request: string): string;
  stream?(request: string, listener: Listener): string;
} = require(`./local_intelligence_sdk.${target}.node`);

export function execute<R extends Request>(request: R): Responses[R['op']] {
  return JSON.parse(native.execute(JSON.stringify(request)));
}

export function stream<R extends StreamRequest>(
  request: R,
  onDelta: Listener,
): Responses[R['op']] {
  if (!native.stream)
    throw new Error('Streaming requires chat or audio support');
  return JSON.parse(native.stream(JSON.stringify(request), onDelta));
}

/** Only download accesses the network. The root must be a trusted application directory. */
export function models(action: 'list'): ModelInfoEntry[];
export function models(
  action: ModelAction,
  modelId: string,
  modelRoot: string,
): ManagedModel;
export function models(
  action: ModelAction | 'list',
  modelId = '',
  modelRoot = '',
) {
  if (action === 'list') return execute({ op: 'model.list' });
  return execute({ op: `model.${action}` as const, modelId, modelRoot });
}

export type {
  LocalAIClient,
  LocalAIOptions,
  InstallOptions,
  ReviewOptions,
} from '../../libs/core/src/localAI';

function background<R extends Request>(
  request: R,
  progress?: (value: string) => boolean,
  signal?: AbortSignal,
): Promise<Responses[R['op']]> {
  return new Promise((accept, reject) => {
    signal?.throwIfAborted();
    const flag = new Int32Array(new SharedArrayBuffer(4));
    const worker = new Worker(require.resolve('./worker'), {
      workerData: { request, flag },
    });
    const cancel = () => Atomics.store(flag, 0, 1);
    signal?.addEventListener('abort', cancel, { once: true });
    let failure: unknown;
    worker.on('message', (message) => {
      if (Atomics.load(flag, 0)) return;
      if ('bytes' in message) {
        try {
          progress?.(message.bytes);
        } catch (error) {
          failure = error;
          cancel();
        }
      } else accept(message.result);
    });
    worker.once('error', (error) => {
      failure ??= error;
    });
    worker.once('exit', (code) => {
      signal?.removeEventListener('abort', cancel);
      reject(
        signal?.reason ??
          failure ??
          new Error('SDK worker exited without a result (' + code + ')'),
      );
    });
  });
}

/** Create a local client. Inference and setup run in worker threads. */
export const LocalAI = {
  async create(options: Partial<LocalAIOptions> = {}) {
    return createClient(
      background,
      background,
      {
        ...options,
        modelRoot: resolve(options.modelRoot ?? 'models'),
        databasePath:
          options.databasePath ?? resolve('local-intelligence.sqlite'),
      },
      randomUUID,
    );
  },
};
