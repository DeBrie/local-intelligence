export type * from '../../libs/core/src/sdkTypes';
import type {
  ModelInfoEntry,
  ManagedModel,
  ModelAction,
  ModelLocation,
  Request,
  Responses,
} from '../../libs/core/src/sdkTypes';

type Listener = (delta: string) => boolean;
const target = `${process.platform}-${process.arch}`;
if (
  ![
    'linux-x64',
    'linux-arm64',
    'darwin-x64',
    'darwin-arm64',
    'win32-x64',
    'win32-arm64',
  ].includes(target)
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

export function stream<
  R extends Extract<
    Request,
    {
      op:
        | 'chat'
        | 'chat.completion'
        | 'vision.chat'
        | 'rag.answer'
        | 'transcribe'
        | 'voice.turn';
    }
  > &
    ModelLocation,
>(request: R, onDelta: Listener): Responses[R['op']] {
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
