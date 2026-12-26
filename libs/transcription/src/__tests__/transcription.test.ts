import { transcribe } from '../index';
import { prepareDefaultModel, executeLocal } from '@local-intelligence/core';
const mockNative = { transcribe: jest.fn() };
jest.mock('@local-intelligence/core', () => ({
  initialize: jest.fn(),
  prepareDefaultModel: jest.fn().mockResolvedValue('/cache/transcribe.model'),
  executeLocal: jest.fn(),
}));
jest.mock('react-native', () => ({
  Platform: { OS: 'android' },
  TurboModuleRegistry: { getEnforcing: () => mockNative },
}));

beforeEach(() => jest.clearAllMocks());

it('uses Wav2Vec2 for en and en-US', async () => {
  await transcribe('/hi.wav');
  await transcribe('/hi.wav', { language: 'en' });
  expect(prepareDefaultModel).toHaveBeenCalledTimes(2);
  expect(prepareDefaultModel).toHaveBeenCalledWith('transcribe');
  for (const language of ['en-US', 'en']) {
    expect(executeLocal).toHaveBeenCalledWith({
      op: 'transcribe',
      language,
      audioPath: '/hi.wav',
      modelPath: '/cache/transcribe.model',
    });
  }
  expect(mockNative.transcribe).not.toHaveBeenCalled();
});

it('keeps the existing platform behavior for Android Vosk and other languages', async () => {
  const result = {
    text: 'hi',
    segments: [{ text: 'hi', start: 0.1, end: 0.2 }],
  };
  mockNative.transcribe.mockResolvedValue(result);
  await expect(transcribe('/hi.wav', { provider: 'platform' })).rejects.toThrow(
    'Vosk',
  );
  await expect(transcribe('/hi.wav', { language: 'fr' })).rejects.toThrow(
    'Vosk',
  );
  await expect(transcribe('https://example.org/hi.wav')).rejects.toThrow(
    'local audio',
  );
  await expect(transcribe('/hi.wav', { modelPath: '/model' })).resolves.toEqual(
    result,
  );
  expect(mockNative.transcribe).toHaveBeenCalledTimes(1);
  expect(mockNative.transcribe).toHaveBeenCalledWith(
    '/hi.wav',
    'en-US',
    '/model',
  );
  expect(prepareDefaultModel).not.toHaveBeenCalled();
});
