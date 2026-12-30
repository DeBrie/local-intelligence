import {
  executeLocal,
  type OnnxOptions,
  initialize,
  prepareDefaultModel,
} from '@local-intelligence/core';
import { Platform, TurboModuleRegistry, type TurboModule } from 'react-native';

export interface Transcript {
  text: string;
  /** Times in seconds, relative to the start of the recording. */
  segments: Array<{ text: string; start: number; end: number }>;
}

interface Transcription extends TurboModule {
  transcribe(
    path: string,
    language: string,
    modelPath: string,
  ): Promise<Transcript>;
}

export interface TranscriptionOptions {
  /** The default SDK model accepts en and en-US. */
  language?: string;
  /** Existing Android Vosk directories select the platform adapter by default. */
  modelPath?: string;
  provider?: 'sdk' | 'platform';
}

/** Transcribe a local recording offline. Use 16 kHz mono PCM16 WAV for portability. */
export async function transcribe(
  audioPath: string,
  { language = 'en-US', modelPath = '', provider }: TranscriptionOptions = {},
): Promise<Transcript> {
  if (!audioPath.startsWith('/'))
    throw new TypeError('Expected an absolute local audio path');
  if (!language.trim()) throw new TypeError('Expected a language tag');
  const english = /^(en|en-US)$/i.test(language);
  if (provider === 'sdk' || (!provider && english && !modelPath)) {
    if (!english && (!/^(es|es-ES|fr|fr-FR)$/i.test(language) || !modelPath))
      throw new TypeError(
        'The SDK requires English or a matching Spanish or French model path',
      );
    if (modelPath && !modelPath.startsWith('/'))
      throw new TypeError('Expected an absolute local model path');
    return executeLocal({
      op: 'transcribe',
      audioPath,
      language,
      modelPath: modelPath || (await prepareDefaultModel('transcribe')),
    });
  }
  if (Platform.OS === 'android' && !modelPath.startsWith('/'))
    throw new TypeError('Android requires a local Vosk model directory');
  await initialize();
  return TurboModuleRegistry.getEnforcing<Transcription>(
    'LocalIntelligenceTranscription',
  ).transcribe(audioPath, language, modelPath);
}

/** Group a local WAV into anonymous turns. Speaker IDs are local to one call. */
export async function diarize(
  audioPath: string,
  options: OnnxOptions & {
    modelPath: string;
    maxSpeakers?: number;
    minSimilarity?: number;
  },
) {
  if (!audioPath.startsWith('/') || !options.modelPath.startsWith('/'))
    throw new TypeError(
      'Expected absolute local audio and speaker model paths',
    );
  return executeLocal({ ...options, op: 'audio.diarize', audioPath });
}
