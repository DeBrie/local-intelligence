import { runToolLoop, type ToolLoopCall } from '../index';
import {
  prepareDefaultModel,
  executeLocal,
  streamLocal,
} from '@local-intelligence/core';

jest.mock('@local-intelligence/core', () => ({
  prepareDefaultModel: jest.fn().mockResolvedValue('/cache/chat.model'),
  executeLocal: jest.fn(),
  streamLocal: jest.fn(),
  LocalIntelligenceError: jest.requireActual('../../../core/src/errors')
    .LocalIntelligenceError,
}));
jest.mock('react-native', () => ({}));

const select = jest.mocked(executeLocal);
const parameters = {
  type: 'object',
  properties: { city: { type: 'string' } },
  required: ['city'],
} as const;
const proposal = { name: 'weather', arguments: { city: 'Paris' } };
const run = jest.fn((call: ToolLoopCall) => String(call.arguments.city));
const tools = [{ name: 'weather', parameters, run }];
const authorize = jest.fn(async () => true);
const options = { authorize, modelPath: '/models/chat' };

beforeEach(() => {
  jest.clearAllMocks();
  select.mockReset();
});

it('correlates immutable per-call approval, execution and results across turns', async () => {
  select
    .mockResolvedValueOnce(proposal)
    .mockResolvedValueOnce({ ...proposal, arguments: { city: 'London' } })
    .mockResolvedValueOnce(null)
    .mockResolvedValueOnce('Two cities');
  const result = await runToolLoop('Compare', tools, options);
  expect(result.reason).toBe('complete');
  expect(result.answer).toBe('Two cities');
  expect(result.steps.map((s) => s.result)).toEqual(['Paris', 'London']);
  const [first, second] = result.steps.map((s) => s.call);
  expect(first.id).toBeTruthy();
  expect(first.id).not.toBe(second.id);
  expect(Object.isFrozen(first)).toBe(true);
  expect(Object.isFrozen(first.arguments)).toBe(true);
  expect(authorize.mock.calls).toEqual([
    [first, undefined],
    [second, undefined],
  ]);
  expect(run.mock.calls).toEqual(authorize.mock.calls);
  const requests = select.mock.calls.map(([request]) => request);
  expect(requests[0]).toEqual({
    op: 'chat.tools',
    prompt: 'Compare',
    modelPath: options.modelPath,
    tools: [{ name: 'weather', parameters }],
  });
  expect(requests[1]).toMatchObject({
    op: 'chat.tools',
    prompt: expect.stringContaining(JSON.stringify(result.steps[0])),
  });
  expect(requests[3]).toMatchObject({
    op: 'chat',
    prompt: expect.stringContaining(JSON.stringify(result.steps)),
  });
  expect(requests[3]).not.toHaveProperty('tools');
  expect(prepareDefaultModel).not.toHaveBeenCalled();
});

it('denies a second proposal without explicit true and stops all inference', async () => {
  select
    .mockResolvedValueOnce(proposal)
    .mockResolvedValueOnce({ ...proposal, arguments: { city: 'London' } });
  const approve = jest
    .fn()
    .mockResolvedValueOnce(true)
    .mockResolvedValueOnce('yes');
  const result = await runToolLoop('Compare', tools, { authorize: approve });
  expect(result).toMatchObject({
    reason: 'denied',
    answer: null,
    denied: approve.mock.calls[1][0],
  });
  expect(run).toHaveBeenCalledTimes(1);
  expect(prepareDefaultModel).toHaveBeenCalledTimes(1);
  expect(select).toHaveBeenCalledTimes(2);
});

it('stops duplicate proposals across nested key permutations', async () => {
  select
    .mockResolvedValueOnce({
      name: 'weather',
      arguments: { city: [{ a: 1, b: 2 }] },
    })
    .mockResolvedValueOnce({
      name: 'weather',
      arguments: { city: [{ b: 2, a: 1 }] },
    })
    .mockResolvedValueOnce('Done');
  await expect(runToolLoop('Compare', tools, options)).resolves.toMatchObject({
    reason: 'duplicate',
    answer: 'Done',
  });
  expect(authorize).toHaveBeenCalledTimes(1);
  expect(run).toHaveBeenCalledTimes(1);
  expect(
    Object.isFrozen((run.mock.calls[0][0].arguments.city as unknown[])[0]),
  ).toBe(true);
});

it('switches to a tool-free answer at the exact call budget', async () => {
  select.mockResolvedValueOnce(proposal).mockResolvedValueOnce('Done');
  await expect(
    runToolLoop('Compare', tools, { ...options, maxCalls: 1 }),
  ).resolves.toMatchObject({ reason: 'limit', answer: 'Done' });
  expect(select.mock.calls.map(([request]) => request.op)).toEqual([
    'chat.tools',
    'chat',
  ]);
  expect(run).toHaveBeenCalledTimes(1);
});

it('answers directly on abstention and never runs an unregistered handler', async () => {
  select
    .mockResolvedValueOnce(null)
    .mockResolvedValueOnce('Hello')
    .mockResolvedValueOnce({ ...proposal, name: 'unknown' });
  await expect(runToolLoop('Hi', tools, options)).resolves.toEqual({
    reason: 'complete',
    answer: 'Hello',
    steps: [],
  });
  await expect(runToolLoop('Hi', tools, options)).rejects.toThrow(
    'Unregistered',
  );
  expect(authorize).not.toHaveBeenCalled();
  expect(run).not.toHaveBeenCalled();
});

it('rejects missing authorization, duplicate names and invalid budgets up front', async () => {
  await expect(
    // @ts-expect-error JavaScript callers can omit the required callback.
    runToolLoop('Hi', tools, {}),
  ).rejects.toThrow('authorize');
  await expect(
    runToolLoop('Hi', [...tools, ...tools], options),
  ).rejects.toThrow('Duplicate');
  for (const maxCalls of [0, 9, NaN, 1.5]) {
    await expect(
      runToolLoop('Hi', tools, { authorize, maxCalls }),
    ).rejects.toThrow('maxCalls');
  }
  expect(prepareDefaultModel).not.toHaveBeenCalled();
  expect(select).not.toHaveBeenCalled();
});

it('does not repeat failed actions or feed oversized tool output to the model', async () => {
  select.mockResolvedValueOnce(proposal).mockResolvedValueOnce(proposal);
  run
    .mockImplementationOnce(() => {
      throw new Error('Action failed');
    })
    .mockReturnValueOnce('x'.repeat(4097));
  await expect(runToolLoop('Hi', tools, options)).rejects.toThrow(
    'Action failed',
  );
  await expect(runToolLoop('Hi', tools, options)).rejects.toThrow('4096');
  expect(select).toHaveBeenCalledTimes(2);
});

it.each(['preparation', 'selection', 'authorization', 'handler'])(
  'cancels during pending %s and never starts the next step',
  async (phase) => {
    const controller = new AbortController();
    const signal = controller.signal;
    const stop = () => {
      controller.abort();
      return new Promise<never>(() => {
        // Stay pending so only cancellation can end this step.
      });
    };
    if (phase === 'preparation')
      jest.mocked(prepareDefaultModel).mockImplementationOnce(stop);
    if (phase === 'selection') select.mockImplementationOnce(stop);
    else select.mockResolvedValueOnce(proposal);
    if (phase === 'authorization') authorize.mockImplementationOnce(stop);
    const handler = jest.fn(stop);
    await expect(
      runToolLoop('Hi', [{ ...tools[0], run: handler }], { authorize, signal }),
    ).rejects.toMatchObject({ code: 'CANCELLED' });
    expect(select).toHaveBeenCalledTimes(phase === 'preparation' ? 0 : 1);
    expect(handler).toHaveBeenCalledTimes(phase === 'handler' ? 1 : 0);
    if (phase === 'handler')
      expect(handler).toHaveBeenCalledWith(
        expect.objectContaining(proposal),
        signal,
      );
    expect(streamLocal).not.toHaveBeenCalled();
  },
);
