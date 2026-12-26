import { generate } from '../index';
import {
  prepareDefaultModel,
  executeLocal,
  streamLocal,
} from '@local-intelligence/core';

type Delta = { id: string; delta: string };
let mockEmit: (event: Delta) => void;
const mockRemove = jest.fn();
const mockNative = { generate: jest.fn(), cancel: jest.fn() };

jest.mock('@local-intelligence/core', () => ({
  initialize: jest.fn(),
  prepareDefaultModel: jest.fn().mockResolvedValue('/cache/chat.model'),
  executeLocal: jest.fn(),
  streamLocal: jest.fn(),
  LocalIntelligenceError: jest.requireActual('../../../core/src/errors')
    .LocalIntelligenceError,
}));
jest.mock('react-native', () => ({
  Platform: { OS: 'android' },
  TurboModuleRegistry: { getEnforcing: () => mockNative },
  NativeEventEmitter: class {
    addListener(_: string, cb: typeof mockEmit) {
      mockEmit = cb;
      return { remove: mockRemove };
    }
  },
}));

beforeEach(() => jest.clearAllMocks());

it('uses the SDK by default and flushes missing final fragments', async () => {
  jest.mocked(streamLocal).mockImplementationOnce(async (_, emit) => {
    emit('hi');
    return 'hi there';
  });
  const onDelta = jest.fn();
  await expect(generate('greet me', { onDelta })).resolves.toBe('hi there');
  expect(prepareDefaultModel).toHaveBeenCalledWith('chat');
  expect(streamLocal).toHaveBeenCalledWith(
    { op: 'chat', prompt: 'greet me', modelPath: '/cache/chat.model' },
    expect.any(Function),
    undefined,
  );
  expect(onDelta.mock.calls).toEqual([['hi'], [' there']]);
  expect(mockNative.generate).not.toHaveBeenCalled();
});

it('does not start inference if aborted during preparation', async () => {
  const controller = new AbortController();
  jest.mocked(prepareDefaultModel).mockImplementationOnce(() => {
    controller.abort();
    return new Promise(() => undefined);
  });
  await expect(
    generate('hello', { signal: controller.signal }),
  ).rejects.toMatchObject({ code: 'CANCELLED' });
  expect(streamLocal).not.toHaveBeenCalled();
  expect(executeLocal).not.toHaveBeenCalled();
});

it('supports explicit SDK model directories and skips setup', async () => {
  jest.mocked(executeLocal).mockResolvedValueOnce('hi');
  await expect(
    generate('hi', { modelPath: '/models/chat', provider: 'sdk' }),
  ).resolves.toBe('hi');
  expect(prepareDefaultModel).not.toHaveBeenCalled();
  expect(executeLocal).toHaveBeenCalledWith({
    op: 'chat',
    prompt: 'hi',
    modelPath: '/models/chat',
  });
});

it('streams only this request and removes its subscription', async () => {
  mockNative.generate.mockImplementation(async (id: string) => {
    mockEmit({ id: 'stale', delta: 'wrong request' });
    mockEmit({ id, delta: 'hi' });
    mockEmit({ id, delta: '!' });
    return 'hi!';
  });
  const onDelta = jest.fn();
  await expect(
    generate('greet me', { modelPath: '/model', onDelta }),
  ).resolves.toBe('hi!');
  expect(onDelta.mock.calls).toEqual([['hi'], ['!']]);
  expect(mockRemove).toHaveBeenCalledTimes(1);
});

it('cancels the active request and ignores late events', async () => {
  const controller = new AbortController();
  const onDelta = jest.fn();
  mockNative.generate.mockImplementation(async (id: string) => {
    controller.abort();
    mockEmit({ id, delta: 'late' });
    return 'late';
  });
  await expect(
    generate('hi', { modelPath: '/model', onDelta, signal: controller.signal }),
  ).rejects.toMatchObject({ code: 'CANCELLED' });
  expect(mockNative.cancel).toHaveBeenCalledWith(
    mockNative.generate.mock.calls[0][0],
  );
  expect(onDelta).not.toHaveBeenCalled();
  expect(mockRemove).toHaveBeenCalledTimes(1);
});

it('surfaces a streaming callback exception after stopping the model', async () => {
  mockNative.generate.mockImplementation(async (id: string) => {
    mockEmit({ id, delta: 'test' });
    throw new Error('native cancellation');
  });
  await expect(
    generate('hi', {
      modelPath: '/model',
      onDelta: () => {
        throw new Error('callback failed');
      },
    }),
  ).rejects.toThrow('callback failed');
  expect(mockNative.cancel).toHaveBeenCalledTimes(1);
  expect(mockRemove).toHaveBeenCalledTimes(1);
});

it('does not start invalid requests', async () => {
  await expect(generate('hello', { provider: 'platform' })).rejects.toThrow(
    'local model',
  );
  const controller = new AbortController();
  controller.abort();
  await expect(
    generate('hello', { modelPath: '/model', signal: controller.signal }),
  ).rejects.toMatchObject({ code: 'CANCELLED' });
  expect(mockNative.generate).not.toHaveBeenCalled();
});

it('flushes the final fragment if native completion overtakes an event', async () => {
  mockNative.generate.mockImplementation(async (id: string) => {
    mockEmit({ id, delta: 'hi' });
    return 'hi there';
  });
  const onDelta = jest.fn();
  await generate('hi', { modelPath: '/model', onDelta });
  expect(onDelta.mock.calls).toEqual([['hi'], [' there']]);
});
