import { createElement } from 'react';
import { executeLocal } from '@local-intelligence/core';
import { useTranscription } from '../index';
jest.mock('@local-intelligence/core', () => ({ executeLocal: jest.fn() }));
jest.mock('react-native', () => ({}));
const { act, create } = jest.requireActual('react-test-renderer');
let hook: ReturnType<typeof useTranscription>;
function Fixture() {
  hook = useTranscription();
  return null;
}

it('rejects bad input, ignores duplicates and discards late results after cancellation', async () => {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
  let unmount!: () => void;
  act(() => {
    unmount = create(createElement(Fixture)).unmount;
  });
  try {
    expect(hook.status).toBe('idle');
    await act(() => hook.transcribe('not-local'));
    expect(hook.status).toBe('error');
    let complete!: () => void;
    jest
      .mocked(executeLocal)
      .mockImplementationOnce(
        () =>
          new Promise((resolve) => {
            complete = () => resolve({ text: 'old', segments: [] });
          }),
      )
      .mockResolvedValueOnce({ text: 'new', segments: [] });
    const options = { provider: 'sdk', modelPath: '/model' } as const;
    let pending!: Promise<void>;
    act(() => {
      pending = hook.transcribe('/old.wav', options);
      void hook.transcribe('/dup.wav', options);
    });
    expect(executeLocal).toHaveBeenCalledTimes(1);
    act(() => hook.cancel());
    expect(hook.status).toBe('cancelled');
    await act(() => hook.transcribe('/new.wav', options));
    await act(async () => {
      complete();
      await pending;
    });
    expect(hook.transcript?.text).toBe('new');
  } finally {
    act(() => unmount());
    Reflect.deleteProperty(globalThis, 'IS_REACT_ACT_ENVIRONMENT');
  }
});
