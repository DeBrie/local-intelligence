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

it('routes GGUF directly to the shared runtime with its template', async () => {
  jest.mocked(executeLocal).mockResolvedValueOnce('Paris');
  await generate('capital?', {
    modelPath: '/models/qwen.gguf',
    chatTemplate: 'chatml',
    ggufAcceleration: 'auto',
    maxTokens: 12,
  });
  expect(executeLocal).toHaveBeenCalledWith(
    expect.objectContaining({
      op: 'chat',
      modelPath: '/models/qwen.gguf',
      chatTemplate: 'chatml',
      ggufAcceleration: 'auto',
      maxTokens: 12,
    }),
  );
  expect(mockNative.generate).not.toHaveBeenCalled();
  expect(prepareDefaultModel).not.toHaveBeenCalled();
});

it('generates structured output and only invokes the selected registered tool', async () => {
  const { generateStructured, callTool } = await import('../index');
  const parameters = {
    type: 'object',
    properties: { city: { type: 'string', minLength: 1 } },
    required: ['city'],
  } as const;
  const args = { city: 'Paris' };
  jest.mocked(executeLocal).mockResolvedValueOnce(args);
  await expect(
    generateStructured('extract', parameters, { acceleration: 'auto' }),
  ).resolves.toEqual(args);
  expect(executeLocal).toHaveBeenCalledWith(
    expect.objectContaining({
      op: 'chat.structured',
      schema: parameters,
      acceleration: 'auto',
    }),
  );
  const run = jest.fn().mockResolvedValue(17);
  const unused = jest.fn();
  const tools = [
    { name: 'weather', parameters, run },
    { name: 'maps', parameters, run: unused },
  ];
  const call = { name: 'weather', arguments: args };
  jest.mocked(executeLocal).mockResolvedValueOnce(call);
  await expect(callTool('temperature?', tools)).resolves.toEqual({
    call,
    result: 17,
  });
  expect(run).toHaveBeenCalledWith(args);
  expect(unused).not.toHaveBeenCalled();
  const request = jest.mocked(executeLocal).mock.calls.at(-1)?.[0];
  expect(request?.op).toBe('chat.tools');
  if (request?.op === 'chat.tools')
    expect(request.tools[0]).not.toHaveProperty('run');
  jest
    .mocked(executeLocal)
    .mockResolvedValueOnce(null)
    .mockResolvedValueOnce({ ...call, name: 'unregistered' });
  await expect(callTool('other', tools)).resolves.toBeNull();
  await expect(callTool('other', tools)).rejects.toThrow('Unregistered tool');
  expect(run).toHaveBeenCalledTimes(1);
});

it('routes without downloading a chat model and never calls a handler on abstention', async () => {
  const { callTool } = await import('../index');
  const run = jest.fn().mockResolvedValue('found');
  const tools = [
    {
      name: 'hours',
      description: 'When is the store open?',
      parameters: { type: 'object', properties: {} },
      run,
    },
  ] as const;
  const toolRouting = {
    modelPath: '/models/minilm',
    minSimilarity: 0.7,
    minMargin: 0.1,
    examples: { hours: ['Opening hours'] },
    negativeExamples: ['How do I return my order?'],
  };
  const call = { name: 'hours', arguments: {} };
  jest
    .mocked(executeLocal)
    .mockResolvedValueOnce(null)
    .mockResolvedValueOnce(call);
  await expect(
    callTool('How do I return my order?', tools, { toolRouting }),
  ).resolves.toBeNull();
  expect(run).not.toHaveBeenCalled();
  await expect(
    callTool('Opening hours', tools, { toolRouting }),
  ).resolves.toEqual({ call, result: 'found' });
  expect(run).toHaveBeenCalledTimes(1);
  expect(executeLocal).toHaveBeenCalledWith(
    expect.objectContaining({ op: 'chat.tools', toolRouting }),
  );
  expect(prepareDefaultModel).not.toHaveBeenCalled();
  await expect(
    callTool('Opening hours', tools, {
      toolRouting: { modelPath: 'relative' },
    }),
  ).rejects.toThrow('encoder path');
});

it('routes GGUF adapters through the SDK without a download', async () => {
  const params = {
    modelPath: '/models/base.gguf',
    adapterPath: '/models/style.gguf',
    adapterScale: 0.4,
  };
  await generate('hello', params);
  expect(executeLocal).toHaveBeenCalledWith(expect.objectContaining(params));
  expect(prepareDefaultModel).not.toHaveBeenCalled();
  await expect(
    generate('hello', { ...params, provider: 'platform' }),
  ).rejects.toThrow('GGUF');
});

it('streams an image reply, flushes the final part and respects cancellation', async () => {
  const { describeImage } = await import('../index');
  const onDelta = jest.fn();
  const options = {
    modelPath: '/model.gguf',
    projectorPath: '/mmproj.gguf',
    onDelta,
  };
  jest.mocked(streamLocal).mockImplementationOnce(async (_, emit) => {
    emit('Do');
    return 'Dog.';
  });
  await expect(
    describeImage('/frame.jpg', 'Which animal?', options),
  ).resolves.toBe('Dog.');
  expect(onDelta.mock.calls).toEqual([['Do'], ['g.']]);
  const stop = new AbortController();
  stop.abort();
  await expect(
    describeImage('/frame.jpg', 'Describe', {
      ...options,
      signal: stop.signal,
    }),
  ).rejects.toMatchObject({ code: 'CANCELLED' });
  expect(streamLocal).toHaveBeenCalledTimes(1);
  expect(prepareDefaultModel).not.toHaveBeenCalled();
});
