export * from '../../libs/core/src/sdkTypes';
import type { Request, Responses } from '../../libs/core/src/sdkTypes';

type Listener = (delta: string) => boolean;
const native: {
  execute(request: string): string;
  stream?(request: string, listener: Listener): string;
} = require('./local_intelligence_sdk.node');

export function execute<R extends Request>(request: R): Responses[R['op']] {
  return JSON.parse(native.execute(JSON.stringify(request)));
}

export function stream<
  R extends Extract<Request, { op: 'chat' | 'rag.answer' }> & {
    modelPath: string;
  },
>(request: R, onDelta: Listener): Responses[R['op']] {
  if (!native.stream)
    throw new Error('Streaming requires the chat build feature');
  return JSON.parse(native.stream(JSON.stringify(request), onDelta));
}
