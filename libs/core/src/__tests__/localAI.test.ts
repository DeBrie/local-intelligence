import { createClient, type Transfer, type Run } from '../localAI';
import type { Request } from '../sdkTypes';

const root = { modelRoot: '/models' };
const compact = {
  id: 'small',
  operation: 'chat',
  isDefault: true,
  compatible: true,
  sizeBytes: 20,
};
const medium = { ...compact, id: 'medium', isDefault: false, sizeBytes: 40 };
const ready = {
  id: 'small',
  path: '/models/small',
  verified: true,
  state: 'ready',
  loaded: false,
} as const;

function fixture(options = {}) {
  const requests: Request[] = [];
  const installed = new Set<string>();
  const run = jest.fn(async (r: Request) => {
    requests.push(r);
    switch (r.op) {
      case 'model.compatibility':
        return { recommendedChat: 'medium', models: [compact, medium] };
      case 'model.prepare':
        return r.profile === 'both'
          ? [compact, medium]
          : [r.profile === 'medium' ? medium : compact];
      case 'model.status':
        return { state: installed.has(r.modelId) ? 'ready' : 'missing' };
      case 'model.verify':
        if (!installed.has(r.modelId)) throw new Error('missing');
        return ready;
      case 'chat':
        return 'Hello';
      default:
        throw new Error(r.op);
    }
  });
  const transfer = jest.fn<ReturnType<Transfer>, Parameters<Transfer>>(
    async (r, emit) => {
      emit('10');
      installed.add(r.modelId);
      return { ...ready, id: r.modelId, path: '/models/' + r.modelId };
    },
  );
  const ai = createClient(run as Run, transfer, { ...root, ...options });
  return { ai, transfer, installed, requests };
}

it('prefers the native memory recommendation and uses installed compact weights offline', async () => {
  const { ai, installed, transfer, requests } = fixture();
  expect(await ai.selectChat()).toBe('medium');
  await expect(ai.chat('question')).rejects.toThrow('missing');
  installed.add('small');
  expect(await ai.chat('question')).toBe('Hello');
  expect(requests.at(-1)).toMatchObject({
    modelPath: '/models/small',
    acceleration: 'auto',
  });
  expect(transfer).not.toHaveBeenCalled();
  installed.add('medium');
  expect(await ai.selectChat()).toBe('medium');
});

it('cancels from byte progress and recovers without repeating completed packages', async () => {
  const { ai, installed, transfer } = fixture({ offline: false });
  const controller = new AbortController();
  await expect(
    ai.setup('both', {
      signal: controller.signal,
      onProgress: (e) => {
        if (e.modelId === 'medium' && e.bytesDownloaded === 10)
          controller.abort();
      },
    }),
  ).rejects.toMatchObject({ name: 'AbortError' });
  expect([...installed]).toEqual(['small']);
  expect(await ai.setup('both')).toHaveLength(2);
  expect(transfer.mock.calls.map(([r]) => r.modelId)).toEqual([
    'small',
    'medium',
    'medium',
  ]);
});

it('rejects pre-cancelled and over-budget installs before transfer', async () => {
  const { ai, transfer } = fixture({ offline: false, maxDownloadBytes: 30 });
  const controller = new AbortController();
  controller.abort();
  await expect(
    ai.setup('small', { signal: controller.signal }),
  ).rejects.toMatchObject({ name: 'AbortError' });
  await expect(ai.setup('medium')).rejects.toThrow('maxDownloadBytes');
  expect(transfer).not.toHaveBeenCalled();
});
