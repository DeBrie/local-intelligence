import { prepareTranslation, translate } from '../index';
import { prepareDefaultModel, executeLocal } from '@local-intelligence/core';
const mockNative = { prepare: jest.fn(), translate: jest.fn() };
jest.mock('@local-intelligence/core', () => ({
  initialize: jest.fn(),
  prepareDefaultModel: jest.fn().mockResolvedValue('/cache/translate.model'),
  executeLocal: jest.fn(),
}));
jest.mock('react-native', () => ({
  TurboModuleRegistry: { getEnforcing: () => mockNative },
}));

beforeEach(() => jest.clearAllMocks());

it('uses the same cache for explicit setup and first use', async () => {
  const pair = { source: 'en', target: 'es' };
  jest.mocked(executeLocal).mockResolvedValueOnce('hola');
  await expect(translate('hello', pair)).resolves.toBe('hola');
  await prepareTranslation(pair);
  expect(prepareDefaultModel).toHaveBeenCalledTimes(2);
  expect(prepareDefaultModel).toHaveBeenCalledWith('translate');
  expect(executeLocal).toHaveBeenCalledWith({
    op: 'translate',
    text: 'hello',
    ...pair,
    modelPath: '/cache/translate.model',
  });
  expect(mockNative.prepare).not.toHaveBeenCalled();
  expect(mockNative.translate).not.toHaveBeenCalled();
});

it('preserves platform support for other pairs', async () => {
  await prepareTranslation({ source: 'es', target: 'en' });
  await translate('hola', { source: 'es', target: 'en' });
  expect(mockNative.prepare).toHaveBeenCalledWith('es', 'en');
  expect(mockNative.translate).toHaveBeenCalledWith('hola', 'es', 'en');
  expect(prepareDefaultModel).not.toHaveBeenCalled();
});

it('keeps platform downloads separate from offline inference', async () => {
  const pair = { source: 'en', target: 'es', provider: 'platform' } as const;
  mockNative.translate
    .mockRejectedValueOnce(new Error('missing model'))
    .mockResolvedValue('hola');
  await expect(translate('hello', pair)).rejects.toThrow('missing model');
  expect(mockNative.prepare).not.toHaveBeenCalled();
  await prepareTranslation(pair);
  expect(mockNative.prepare).toHaveBeenCalledWith('en', 'es');
  await expect(translate('hello', pair)).resolves.toBe('hola');
  await expect(
    translate('hello', { source: 'en', target: 'EN' }),
  ).rejects.toThrow('distinct');
});
