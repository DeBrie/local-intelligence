import {
  createFeatureModel,
  InitializationError,
  validateIntraOpNumThreads,
} from '@local-intelligence/core';
import { NativeModules, NativeEventEmitter, Platform } from 'react-native';
import type {
  SentimentConfig,
  SentimentResult,
  BatchSentimentResult,
  SentimentStats,
  SentimentLabel,
} from './types';

const LINKING_ERROR =
  `The package '@local-intelligence/sentiment' doesn't seem to be linked. Make sure: \n\n` +
  Platform.select({ ios: "- You have run 'pod install'\n", default: '' }) +
  '- You rebuilt the app after installing the package\n' +
  '- You are not using Expo Go\n';

const NativeModule = NativeModules.LocalIntelligenceSentiment;

const LocalIntelligenceSentimentModule = NativeModule
  ? NativeModule
  : new Proxy(
      {},
      {
        get() {
          throw new Error(LINKING_ERROR);
        },
      },
    );

export const SENTIMENT_MODEL_ID = 'distilbert-sst2';

const model = createFeatureModel(
  SENTIMENT_MODEL_ID,
  LocalIntelligenceSentimentModule,
);
let isInitialized = false;
let currentConfig: SentimentConfig = {};
let eventEmitter: NativeEventEmitter | null = null;

function getEventEmitter(): NativeEventEmitter {
  if (!eventEmitter) {
    eventEmitter = new NativeEventEmitter(LocalIntelligenceSentimentModule);
  }
  return eventEmitter;
}

let initializing: Promise<boolean> | undefined;
export function initialize(config: SentimentConfig = {}): Promise<boolean> {
  return start(config, config.autoDownload ?? false);
}

function start(
  config: SentimentConfig,
  autoDownload: boolean,
): Promise<boolean> {
  if (isInitialized) return Promise.resolve(true);
  return (initializing ??= configure(config, autoDownload).finally(() => {
    initializing = undefined;
  }));
}

async function configure(
  config: SentimentConfig,
  autoDownload: boolean,
): Promise<boolean> {
  const nativeConfig = {
    intraOpNumThreads: validateIntraOpNumThreads(config.intraOpNumThreads),
    minConfidence: config.minConfidence ?? 0.5,
    defaultLabel: config.defaultLabel ?? 'neutral',
    enableCaching: config.enableCaching ?? true,
    maxCacheSize: config.maxCacheSize ?? 100,
  };

  const result = await LocalIntelligenceSentimentModule.initialize(
    JSON.stringify(nativeConfig),
  );
  if (result) {
    if (NativeModules.LocalIntelligenceCore)
      await model.connect(autoDownload, config.modelRoot);
    isInitialized = true;
    currentConfig = config;
  }
  return result;
}

/**
 * Get the current model status for the sentiment ONNX model.
 */
export async function getModelStatus(): Promise<{
  status: 'not_downloaded' | 'downloading' | 'ready' | 'not_ready';
  modelId: string;
  isModelReady: boolean;
  isModelLoading?: boolean;
  /** Explicit override on the loaded session. Absent for automatic threading. */
  intraOpNumThreads?: number;
  error?: string;
}> {
  const resultJson = await LocalIntelligenceSentimentModule.getModelStatus();
  return JSON.parse(resultJson);
}

export const downloadModel = model.download;
export const waitForModel = model.waitForModel;
export const unloadModel = model.unload;

/** Explicitly prepare for inference. Reuse an installation and wait for the native session. */
export async function prepareModel(
  config: SentimentConfig = {},
  onProgress?: (percent: number) => void,
): Promise<void> {
  if (!(await start(config, false)))
    throw new InitializationError('Unable to initialize sentiment');
  if (
    config.modelRoot !== undefined &&
    config.modelRoot !== currentConfig.modelRoot
  )
    throw new InitializationError(
      'Close the existing sentiment configuration before changing modelRoot',
    );
  await model.prepare(config.autoDownload ?? true, onProgress);
}

export async function analyze(text: string): Promise<SentimentResult> {
  if (!isInitialized) {
    throw new Error(
      '@local-intelligence/sentiment is not initialized. Call initialize() first.',
    );
  }

  // The native module will throw if model is not ready - no silent fallback
  const resultJson = await LocalIntelligenceSentimentModule.analyze(text);
  return JSON.parse(resultJson) as SentimentResult;
}

export async function analyzeBatch(
  texts: string[],
): Promise<BatchSentimentResult> {
  if (!isInitialized) {
    throw new Error(
      '@local-intelligence/sentiment is not initialized. Call initialize() first.',
    );
  }

  if (!texts.length)
    return { results: [], totalProcessingTimeMs: 0, averageConfidence: 0 };
  const resultJson = await LocalIntelligenceSentimentModule.analyzeBatch(texts);
  return JSON.parse(resultJson) as BatchSentimentResult;
}

export async function getStats(): Promise<SentimentStats> {
  if (!isInitialized) {
    throw new Error(
      '@local-intelligence/sentiment is not initialized. Call initialize() first.',
    );
  }

  const resultJson = await LocalIntelligenceSentimentModule.getStats();
  return JSON.parse(resultJson) as SentimentStats;
}

export async function resetStats(): Promise<boolean> {
  if (!isInitialized) {
    throw new Error(
      '@local-intelligence/sentiment is not initialized. Call initialize() first.',
    );
  }

  return LocalIntelligenceSentimentModule.resetStats();
}

export async function clearCache(): Promise<boolean> {
  if (!isInitialized) {
    throw new Error(
      '@local-intelligence/sentiment is not initialized. Call initialize() first.',
    );
  }

  return LocalIntelligenceSentimentModule.clearCache();
}

/**
 * Clean up all subscriptions and reset state.
 * Call this when unmounting or when you want to reinitialize.
 */
export function destroy(): void {
  model.disconnect();
  isInitialized = false;
  currentConfig = {};
}

export type SentimentEventCallback = (result: SentimentResult) => void;

export function onAnalysis(callback: SentimentEventCallback): () => void {
  const emitter = getEventEmitter();
  const subscription = emitter.addListener('onSentimentAnalysis', (event) => {
    callback(JSON.parse(event.result));
  });

  return () => subscription.remove();
}

export function isReady(): boolean {
  return isInitialized;
}

export function getConfig(): SentimentConfig {
  return { ...currentConfig };
}

export function getLabelEmoji(label: SentimentLabel): string {
  switch (label) {
    case 'positive':
      return '😊';
    case 'negative':
      return '😞';
    case 'neutral':
      return '😐';
  }
}

export function getLabelColor(label: SentimentLabel): string {
  switch (label) {
    case 'positive':
      return '#4CAF50';
    case 'negative':
      return '#F44336';
    case 'neutral':
      return '#9E9E9E';
  }
}
