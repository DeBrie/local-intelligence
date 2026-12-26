import { speak, stop } from '../index';
const mockNative = { speak: jest.fn(), stop: jest.fn() };
jest.mock('@local-intelligence/core', () => ({ initialize: jest.fn() }));
jest.mock('react-native', () => ({
  TurboModuleRegistry: { getEnforcing: () => mockNative },
}));

it('uses the requested voice and propagates interruptions', async () => {
  mockNative.stop.mockResolvedValue(true);
  mockNative.speak.mockRejectedValue(new Error('interrupted'));
  await expect(speak('   ')).rejects.toThrow('text');
  await expect(speak('hola', { language: 'es-ES' })).rejects.toThrow(
    'interrupted',
  );
  expect(mockNative.speak).toHaveBeenCalledWith('hola', 'es-ES');
  await expect(stop()).resolves.toBe(true);
});
