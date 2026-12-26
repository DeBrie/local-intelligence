import { initialize } from '@local-intelligence/core';
import { TurboModuleRegistry, type TurboModule } from 'react-native';

interface Speech extends TurboModule {
  speak(text: string, language: string): Promise<void>;
  stop(): Promise<boolean>;
}

function speech() {
  return TurboModuleRegistry.getEnforcing<Speech>('LocalIntelligenceSpeech');
}

/** Play through a local voice. Resolves at the end of playback. */
export async function speak(
  text: string,
  { language = 'en-US' }: { language?: string } = {},
): Promise<void> {
  if (!text.trim() || !language.trim())
    throw new TypeError('Expected text and a language tag');
  await initialize();
  return speech().speak(text, language);
}

/** Interrupt active playback. Its speak promise rejects with CANCELLED. */
export async function stop(): Promise<boolean> {
  return speech().stop();
}
