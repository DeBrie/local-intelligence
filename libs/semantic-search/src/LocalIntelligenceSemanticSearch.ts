import * as core from '@local-intelligence/core';
import { NativeModules, Platform } from 'react-native';
import type {
  SemanticSearchConfig,
  EmbeddingResult,
  BatchEmbeddingResult,
} from './types';

const LINKING_ERROR =
  `The package '@local-intelligence/semantic-search' doesn't seem to be linked. Make sure: \n\n` +
  Platform.select({ ios: "- You have run 'pod install'\n", default: '' }) +
  '- You rebuilt the app after installing the package\n' +
  '- You are not using Expo Go\n';

const NativeModule = NativeModules.LocalIntelligenceSemanticSearch;

const LocalIntelligenceSemanticSearchModule = NativeModule
  ? NativeModule
  : new Proxy(
      {},
      {
        get() {
          throw new Error(LINKING_ERROR);
        },
      },
    );

let isInitialized = false;
let currentConfig: SemanticSearchConfig = {};
let loading: Promise<boolean> | undefined;
let progress = 0;
const embeddings = new Set<EmbeddingEventCallback>();
const progressListeners = new Set<ProgressEventCallback>();
export const defaultDimensions = Platform.OS === 'ios' ? 512 : 384;

const DEFAULT_MODEL_ID = 'minilm-l6-v2';

export function getEmbeddingModelId(): string {
  return Platform.OS === 'ios'
    ? 'NLEmbedding.en'
    : currentConfig.modelId ?? DEFAULT_MODEL_ID;
}

export async function initialize(
  config: SemanticSearchConfig = {},
): Promise<boolean> {
  if (isInitialized) {
    if (loading) return loading;
    if ((await getModelStatus()).status === 'ready') return true;
    return preloadModel();
  }

  const nativeConfig = {
    databasePath: config.databasePath ?? '',
    tableName: config.tableName ?? 'semantic_index',
    embeddingDimensions: config.embeddingDimensions ?? defaultDimensions,
    modelId: config.modelId ?? DEFAULT_MODEL_ID,
  };

  const result = await LocalIntelligenceSemanticSearchModule.initialize(
    JSON.stringify(nativeConfig),
  );
  if (!result) return false;
  currentConfig = nativeConfig;
  isInitialized = true;
  if (Platform.OS === 'android') {
    try {
      return await preloadModel();
    } catch (error) {
      isInitialized = false;
      throw error;
    }
  }
  return true;
}

async function prepare(): Promise<boolean> {
  if (Platform.OS !== 'android')
    return LocalIntelligenceSemanticSearchModule.preloadModel();
  const id = currentConfig.modelId ?? DEFAULT_MODEL_ID;
  await core.initialize();
  const status = await core.getModelStatus(id);
  const path =
    status.state === 'ready'
      ? status.path
      : await core.downloadModel(id, (event: core.DownloadProgress) => {
          progress = event.progress * 100;
          progressListeners.forEach((listener) => listener(progress));
        });
  return LocalIntelligenceSemanticSearchModule.loadModelAtPath(id, path);
}

export async function generateEmbedding(
  text: string,
): Promise<EmbeddingResult> {
  if (!isInitialized) {
    throw new Error(
      '@local-intelligence/semantic-search is not initialized. Call initialize() first.',
    );
  }

  const resultJson =
    await LocalIntelligenceSemanticSearchModule.generateEmbedding(text);
  const result = JSON.parse(resultJson) as EmbeddingResult;
  embeddings.forEach((listener) => listener(result));
  return result;
}

export async function generateEmbeddingBatch(
  texts: string[],
): Promise<BatchEmbeddingResult> {
  if (!isInitialized) {
    throw new Error(
      '@local-intelligence/semantic-search is not initialized. Call initialize() first.',
    );
  }

  const resultJson =
    await LocalIntelligenceSemanticSearchModule.generateEmbeddingBatch(texts);
  const result = JSON.parse(resultJson) as BatchEmbeddingResult;
  result.embeddings.forEach((item) =>
    embeddings.forEach((listener) => listener(item)),
  );
  return result;
}

export async function getModelStatus(): Promise<{
  status: 'not_downloaded' | 'downloading' | 'ready' | 'error';
  progress?: number;
  error?: string;
}> {
  if (loading) return { status: 'downloading', progress };
  const resultJson =
    await LocalIntelligenceSemanticSearchModule.getModelStatus();
  return JSON.parse(resultJson);
}

export async function preloadModel(): Promise<boolean> {
  if (!isInitialized) return initialize();
  if (!loading) {
    progress = 0;
    loading = prepare().finally(() => {
      loading = undefined;
    });
  }
  return loading;
}

export async function unloadModel(): Promise<boolean> {
  if (!isInitialized) {
    return true;
  }
  await loading;
  return LocalIntelligenceSemanticSearchModule.unloadModel();
}

export type EmbeddingEventCallback = (result: EmbeddingResult) => void;
export type ProgressEventCallback = (progress: number) => void;

export function onEmbeddingGenerated(
  callback: EmbeddingEventCallback,
): () => void {
  embeddings.add(callback);
  return () => {
    embeddings.delete(callback);
  };
}

export function onModelDownloadProgress(
  callback: ProgressEventCallback,
): () => void {
  progressListeners.add(callback);
  return () => {
    progressListeners.delete(callback);
  };
}

export function isReady(): boolean {
  return isInitialized;
}

export function getConfig(): SemanticSearchConfig {
  return { ...currentConfig };
}

/**
 * Cleanup function to remove event listeners and reset state.
 * Call this when unmounting or when the module is no longer needed.
 */
export function cleanup(): void {
  embeddings.clear();
  progressListeners.clear();
  isInitialized = false;
  currentConfig = {};
}
