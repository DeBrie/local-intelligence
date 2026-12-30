import { createElement } from 'react';
import { streamLocal } from '@local-intelligence/core';
import { useChat } from '../index';

jest.mock('react-native', () => ({}));
jest.mock('@local-intelligence/core', () => ({
  streamLocal: jest.fn(),
  LocalIntelligenceError: jest.requireActual('../../../core/src/errors')
    .LocalIntelligenceError,
}));

const { act, create } = jest.requireActual('react-test-renderer');
const options = { modelPath: '/cache/model.gguf' };
let chat: ReturnType<typeof useChat>;
let unmount: () => void;

function Fixture() {
  chat = useChat();
  return null;
}

beforeEach(() => {
  jest.clearAllMocks();
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
  act(() => {
    unmount = create(createElement(Fixture)).unmount;
  });
});

afterEach(() => {
  act(() => unmount());
  Reflect.deleteProperty(globalThis, 'IS_REACT_ACT_ENVIRONMENT');
});

it('starts on demand, streams text, ignores double taps and flushes the last fragment', async () => {
  expect(chat.status).toBe('idle');
  expect(streamLocal).not.toHaveBeenCalled();
  let finish!: (value: string) => void;
  jest.mocked(streamLocal).mockImplementationOnce(async (_, emit) => {
    emit('hi');
    return new Promise<string>((resolve) => (finish = resolve));
  });
  let done!: Promise<void>;
  act(() => {
    done = chat.send('hello', options);
    void chat.send('again', options);
  });
  expect(streamLocal).toHaveBeenCalledTimes(1);
  expect(chat).toMatchObject({ status: 'generating', text: 'hi' });
  await act(async () => {
    finish('hi there');
    await done;
  });
  expect(chat).toMatchObject({ status: 'complete', text: 'hi there' });
});

it('preserves partial output on stop and ignores late output during a retry', async () => {
  let late!: () => void;
  let signal!: AbortSignal;
  jest.mocked(streamLocal).mockImplementationOnce(async (_, emit, abort) => {
    if (!abort) throw new Error('Missing cancellation signal');
    signal = abort;
    emit('partial');
    return new Promise<string>((resolve) => {
      late = () => {
        emit('old');
        resolve('partial old');
      };
    });
  });
  let first!: Promise<void>;
  act(() => {
    first = chat.send('first', options);
    chat.cancel();
  });
  expect(signal.aborted).toBe(true);
  expect(chat).toMatchObject({ status: 'cancelled', text: 'partial' });
  jest.mocked(streamLocal).mockImplementationOnce(async () => {
    late();
    await first;
    return 'new answer';
  });
  await act(() => chat.send('second', options));
  expect(chat).toMatchObject({
    status: 'complete',
    text: 'new answer',
    error: null,
  });
});

it('exposes an error and clears it on a successful retry', async () => {
  await act(() => chat.send(' ', options));
  expect(chat.status).toBe('error');
  expect(chat.error).toBeInstanceOf(TypeError);
  jest.mocked(streamLocal).mockResolvedValueOnce('ok');
  await act(() => chat.send('retry', options));
  expect(chat).toMatchObject({ status: 'complete', text: 'ok', error: null });
});

it('aborts on unmount and a retained send cannot restart generation', async () => {
  let signal!: AbortSignal;
  jest.mocked(streamLocal).mockImplementationOnce(async (_, __, abort) => {
    if (!abort) throw new Error('Missing cancellation signal');
    signal = abort;
    return new Promise<string>((resolve) => {
      signal.addEventListener('abort', () => resolve('late'));
    });
  });
  let first!: Promise<void>;
  act(() => {
    first = chat.send('first', options);
  });
  act(() => unmount());
  expect(signal.aborted).toBe(true);
  await first;
  await chat.send('after', options);
  expect(streamLocal).toHaveBeenCalledTimes(1);
});
