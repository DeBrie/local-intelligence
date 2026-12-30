import { diarize, transcribe } from '../index';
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

it.each(['es', 'es-ES', 'fr', 'fr-FR'])(
  'uses a supplied SDK model for %s',
  async (language) => {
    await transcribe('/test.wav', {
      provider: 'sdk',
      language,
      modelPath: '/local/xlsr',
    });
    expect(executeLocal).toHaveBeenCalledWith({
      op: 'transcribe',
      language,
      modelPath: '/local/xlsr',
      audioPath: '/test.wav',
    });
    expect(prepareDefaultModel).not.toHaveBeenCalled();
    expect(mockNative.transcribe).not.toHaveBeenCalled();
  },
);

it('does not download English for an unsupported or unconfigured SDK locale', async () => {
  for (const options of [
    { language: 'es' },
    { language: 'de', modelPath: '/local/xlsr' },
  ]) {
    await expect(
      transcribe('/test.wav', { provider: 'sdk', ...options }),
    ).rejects.toThrow('matching');
  }
  expect(executeLocal).not.toHaveBeenCalled();
  expect(prepareDefaultModel).not.toHaveBeenCalled();
});

it('uses only an explicit local speaker model', async () => {
  const options = { modelPath: '/models/ecapa', maxSpeakers: 3 };
  await diarize('/meeting.wav', options);
  expect(executeLocal).toHaveBeenCalledWith({
    op: 'audio.diarize',
    audioPath: '/meeting.wav',
    ...options,
  });
  await expect(diarize('remote', options)).rejects.toThrow('local');
  await expect(
    diarize('/meeting.wav', { modelPath: 'missing' }),
  ).rejects.toThrow('local');
  expect(mockNative.transcribe).not.toHaveBeenCalled();
  expect(prepareDefaultModel).not.toHaveBeenCalled();
});
