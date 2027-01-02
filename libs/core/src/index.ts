import { createClient, type LocalAIOptions } from './localAI';
import { executeLocal, streamLocal } from './LocalIntelligenceCore';

export {
  DEFAULT_MODELS,
  models,
  verifyCachedModel,
  prepareDefaultModel,
  initialize,
  executeLocal,
  streamLocal,
  getDeviceCapabilities,
  getModelStatus,
  downloadModel,
  cancelDownload,
  deleteModel,
  clearModelCache,
  getCacheSize,
  isReady,
  getConfig,
  checkForModelUpdate,
  updateModel,
  getModelMetadata,
  hasBundledModel,
  onModelDownloaded,
} from './LocalIntelligenceCore';

export type {
  CoreConfig,
  DeviceCapabilities,
  ModelStatus,
  ModelStatusNotDownloaded,
  ModelStatusDownloading,
  ModelStatusReady,
  ModelStatusError,
  ModelState,
  ModelInfo,
  ModelMetadata,
  DownloadProgress,
  DownloadProgressCallback,
} from './types';

export {
  LocalIntelligenceError,
  ModelNotFoundError,
  ModelDownloadError,
  HardwareNotSupportedError,
  InferenceError,
  InitializationError,
} from './errors';

export type {
  DownloadOptions,
  ModelDownloadedCallback,
} from './LocalIntelligenceCore';
export { createFeatureModel, validateIntraOpNumThreads } from './featureModel';
export * from './vectorIndex';
export type {
  Acceleration,
  OnnxProvider,
  OnnxOptions,
  DatabasePath,
  EncryptedDatabase,
  GgufAcceleration,
  ProviderBenchmark,
  HybridSearch,
  AnswerModeOptions,
  RetrievalEvidence,
  ToolRouting,
  PiiProtection,
  ObjectSchema,
  OutputSchema,
  ToolDefinition,
  ToolCall,
  ChatTemplate,
  KokoroVoice,
  ModelInfoEntry,
  ManagedModel,
  ModelAction,
  ModelLocation,
  Request as LocalRequest,
  Responses as LocalResponses,
} from './sdkTypes';

export type {
  LocalAIOptions,
  LocalAIClient,
  InstallOptions,
  ReviewOptions,
} from './localAI';

/** Create an offline-first mobile client using app-owned absolute paths. */
export const LocalAI = {
  async create(options: LocalAIOptions) {
    if (!options.modelRoot.startsWith('/'))
      throw new TypeError('Expected an absolute local model directory');
    return createClient(executeLocal, streamLocal, options);
  },
};

export { useDocument } from './useDocument';
