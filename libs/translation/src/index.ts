import {
  executeLocal,
  initialize,
  prepareDefaultModel,
} from '@local-intelligence/core';
import { TurboModuleRegistry, type TurboModule } from 'react-native';

export interface LanguagePair {
  source: string;
  target: string;
  provider?: 'sdk' | 'platform';
}

interface Translation extends TurboModule {
  prepare(source: string, target: string): Promise<void>;
  translate(text: string, source: string, target: string): Promise<string>;
}

function useDefault({ source, target, provider }: LanguagePair) {
  if (
    !source.trim() ||
    !target.trim() ||
    source.toLowerCase() === target.toLowerCase()
  ) {
    throw new TypeError('Choose distinct source and target languages');
  }
  const supported =
    source.toLowerCase() === 'en' && target.toLowerCase() === 'es';
  if (provider === 'sdk' && !supported)
    throw new TypeError('The default SDK model translates en to es');
  return supported && provider !== 'platform';
}

async function translation() {
  await initialize();
  return TurboModuleRegistry.getEnforcing<Translation>(
    'LocalIntelligenceTranslation',
  );
}

/** Install the SDK model, or prepare the platform language packs. */
export async function prepareTranslation(pair: LanguagePair): Promise<void> {
  if (useDefault(pair)) {
    await prepareDefaultModel('translate');
    return;
  }
  return (await translation()).prepare(pair.source, pair.target);
}

/** Translate locally. The SDK installs the model on first use if needed. */
export async function translate(
  text: string,
  pair: LanguagePair,
): Promise<string> {
  if (!text.trim()) throw new TypeError('Expected non-empty text');
  if (useDefault(pair))
    return executeLocal({
      op: 'translate',
      text,
      source: pair.source,
      target: pair.target,
      modelPath: await prepareDefaultModel('translate'),
    });
  return (await translation()).translate(text, pair.source, pair.target);
}
