export {
  initialize,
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
export { createFeatureModel } from './featureModel';
