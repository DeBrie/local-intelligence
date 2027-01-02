import { hasManagedSession, releaseSessions } from './featureSessions';
import type {
  ModelInfoEntry,
  ManagedModel,
  ModelAction,
  ModelLocation,
  Request,
  Responses,
} from './sdkTypes';
import { NativeEventEmitter, NativeModules, Platform } from 'react-native';
import type {
  CoreConfig,
  DeviceCapabilities,
  ModelStatus,
  DownloadProgress,
  DownloadProgressCallback,
  ModelMetadata,
} from './types';
import {
  InitializationError,
  LocalIntelligenceError,
  ModelDownloadError,
  NetworkError,
} from './errors';

const LINKING_ERROR =
  `The package '@local-intelligence/core' doesn't seem to be linked. Make sure: \n\n` +
  Platform.select({ ios: "- You have run 'pod install'\n", default: '' }) +
  '- You rebuilt the app after installing the package\n' +
  '- You are not using Expo Go\n';

const NativeModule = NativeModules.LocalIntelligenceCore;

const LocalIntelligenceCoreModule = NativeModule
  ? NativeModule
  : new Proxy(
      {},
      {
        get() {
          throw new Error(LINKING_ERROR);
        },
      },
    );

/** Shared Rust SQLite transport, independent of model download initialization. */
export async function executeRetrieval<T>(request: object): Promise<T> {
  const response = await LocalIntelligenceCoreModule.executeRetrieval(
    JSON.stringify(request),
  );
  return JSON.parse(response);
}

const DEFAULT_CDN_BASE_URL = 'https://cdn.localintelligence.dev/models';

/** Model IDs used for local inference when a modelRoot is supplied. */
export const DEFAULT_MODELS = {
  chat: 'smollm2-135m-instruct-int8',
  'vision.classify': 'mobilenet-v2-12',
  'vision.detect': 'yolox',
  ocr: 'pp-ocrv4',
  transcribe: 'wav2vec2-base-960h-int8',
  translate: 'opus-mt-en-es-int8',
  speech: 'kokoro-82m-v1-int8',
} as const satisfies Partial<Record<Request['op'], string>>;

/** Reuse the installed model, or join a shared first-use download. */
export async function prepareDefaultModel(
  op: keyof typeof DEFAULT_MODELS,
): Promise<string> {
  const id = DEFAULT_MODELS[op];
  await initialize();
  const status = await getModelStatus(id);
  if (status.state === 'ready') return status.path;
  if (status.state === 'error')
    throw new ModelDownloadError(id, new Error(status.message));
  return downloadModel(id);
}

let isInitialized = false;
let currentConfig: CoreConfig = {};
let eventEmitter: NativeEventEmitter | null = null;

function getEventEmitter(): NativeEventEmitter {
  if (!eventEmitter) {
    eventEmitter = new NativeEventEmitter(NativeModules.LocalIntelligenceCore);
  }
  return eventEmitter;
}

/** Supply trusted app paths. Inference is offline. Downloads and Hugging Face plans use the network. */
export async function executeLocal<R extends Request>(
  request: R,
): Promise<Responses[R['op']]> {
  if (
    (request.op === 'model.delete' || request.op === 'model.unload') &&
    hasManagedSession(request.modelRoot)
  ) {
    // Resolve operation aliases (e.g. "pii") to the catalog ID.
    const { id } = await executeLocal({
      op: 'model.status',
      modelId: request.modelId,
      modelRoot: request.modelRoot,
    });
    await releaseSessions({ id, root: request.modelRoot });
  }
  const result = JSON.parse(
    await LocalIntelligenceCoreModule.executeLocal(JSON.stringify(request), ''),
  );
  if (request.op === 'unload') return (await releaseSessions()) || result;
  return result;
}

let streamId = 0;

/** React Native delivers fragments asynchronously. Returning false requests cancellation. */
export async function streamLocal<
  R extends Extract<
    Request,
    {
      op:
        | 'chat'
        | 'chat.completion'
        | 'vision.chat'
        | 'gguf.speculative'
        | 'rag.answer'
        | 'transcribe'
        | 'voice.turn';
    }
  > &
    ModelLocation,
>(
  request: R,
  onDelta: (delta: string) => boolean,
  signal?: AbortSignal,
): Promise<Responses[R['op']]> {
  const cancelled = () =>
    new LocalIntelligenceError('Generation cancelled', 'CANCELLED');
  if (signal?.aborted) throw cancelled();
  const id = String(++streamId);
  let stopped = false;
  let failure: unknown;
  const stop = (error: unknown) => {
    if (stopped) return;
    stopped = true;
    failure = error;
    LocalIntelligenceCoreModule.cancelLocal(id);
  };
  const abort = () => stop(cancelled());
  const subscription = getEventEmitter().addListener(
    'LocalIntelligenceDelta',
    (event: { id: string; delta: string }) => {
      if (event.id !== id || stopped) return;
      try {
        if (!onDelta(event.delta)) abort();
      } catch (error) {
        stop(error);
      }
    },
  );
  signal?.addEventListener('abort', abort);
  try {
    const raw = await LocalIntelligenceCoreModule.executeLocal(
      JSON.stringify(request),
      id,
    );
    if (stopped) throw failure;
    return JSON.parse(raw);
  } catch (error) {
    throw stopped ? failure : error;
  } finally {
    signal?.removeEventListener('abort', abort);
    subscription.remove();
  }
}

let initializing: Promise<void> | undefined;
export function initialize(config?: CoreConfig): Promise<void> {
  return (initializing ??= initializeOnce(config).finally(() => {
    initializing = undefined;
  }));
}

async function initializeOnce(config?: CoreConfig): Promise<void> {
  if (isInitialized) {
    return;
  }

  const mergedConfig = {
    cdnBaseUrl: DEFAULT_CDN_BASE_URL,
    enableLogging: typeof __DEV__ !== 'undefined' && __DEV__,
    ...config,
    maxConcurrentDownloads: config?.maxConcurrentDownloads ?? 2,
  };

  if (
    !Number.isSafeInteger(mergedConfig.maxConcurrentDownloads) ||
    mergedConfig.maxConcurrentDownloads < 1
  ) {
    throw new InitializationError(
      'maxConcurrentDownloads must be a positive integer',
    );
  }
  try {
    const configJson = JSON.stringify(mergedConfig);
    const success = await LocalIntelligenceCoreModule.initialize(configJson);

    if (!success) {
      throw new InitializationError(
        'Native module initialization returned false',
      );
    }

    currentConfig = mergedConfig;
    isInitialized = true;
  } catch (error) {
    throw new InitializationError(
      `Failed to initialize @local-intelligence/core: ${error instanceof Error ? error.message : String(error)}`,
    );
  }
}

export async function getDeviceCapabilities(): Promise<DeviceCapabilities> {
  ensureInitialized();

  const resultJson = await LocalIntelligenceCoreModule.getDeviceCapabilities();
  return JSON.parse(resultJson) as DeviceCapabilities;
}

export async function getModelStatus(modelId: string): Promise<ModelStatus> {
  validateModelId(modelId);
  ensureInitialized();

  if (waiting.has(modelId)) return { state: 'downloading', progress: 0 };
  const resultJson = await LocalIntelligenceCoreModule.getModelStatus(modelId);
  return JSON.parse(resultJson) as ModelStatus;
}

export interface DownloadOptions {
  onProgress?: DownloadProgressCallback;
  maxRetries?: number;
  retryDelayMs?: number;
}

/** Returns the installed file or directory to pass as modelPath. */
export async function downloadModel(
  modelId: string,
  optionsOrCallback?: DownloadOptions | DownloadProgressCallback,
): Promise<string> {
  validateModelId(modelId);
  ensureInitialized();

  // Support both old callback-only API and new options API
  const options: DownloadOptions =
    typeof optionsOrCallback === 'function'
      ? { onProgress: optionsOrCallback }
      : (optionsOrCallback ?? {});

  const { onProgress } = options;
  if (
    options.maxRetries !== undefined &&
    (!Number.isSafeInteger(options.maxRetries) || options.maxRetries < 0)
  )
    throw new Error('maxRetries must be a nonnegative integer');

  let subscription: { remove: () => void } | null = null;

  if (onProgress) {
    const emitter = getEventEmitter();
    subscription = emitter.addListener(
      'LocalIntelligenceDownloadProgress',
      (event: DownloadProgress) => {
        if (event.modelId === modelId) {
          onProgress(event);
        }
      },
    );
  }

  try {
    let transfer = downloads.get(modelId);
    if (!transfer) {
      const controller = new AbortController();
      const promise = scheduleDownload(
        modelId,
        options,
        controller.signal,
      ).finally(() => downloads.delete(modelId));
      transfer = { controller, promise };
      downloads.set(modelId, transfer);
    }
    return await transfer.promise;
  } finally {
    subscription?.remove();
  }
}

const downloads = new Map<
  string,
  { controller: AbortController; promise: Promise<string> }
>();

let active = 0;
const waiting = new Map<string, () => void>();

async function scheduleDownload(
  modelId: string,
  options: DownloadOptions,
  signal: AbortSignal,
) {
  if (active >= (currentConfig.maxConcurrentDownloads ?? 2)) {
    await new Promise<void>((resolve, reject) => {
      const cancel = () => {
        waiting.delete(modelId);
        reject(
          new ModelDownloadError(modelId, new Error('Download cancelled')),
        );
      };
      signal.addEventListener('abort', cancel);
      waiting.set(modelId, () => {
        waiting.delete(modelId);
        signal.removeEventListener('abort', cancel);
        resolve();
      });
    });
  } else {
    active++;
  }
  try {
    if (signal.aborted)
      throw new ModelDownloadError(modelId, new Error('Download cancelled'));
    return await runDownload(modelId, options, signal);
  } finally {
    // Hand the reserved slot directly to the oldest waiter.
    const next = waiting.values().next().value;
    if (next) next();
    else active--;
  }
}

async function runDownload(
  modelId: string,
  { maxRetries = 3, retryDelayMs = 1000 }: DownloadOptions,
  signal: AbortSignal,
): Promise<string> {
  let lastError: Error | null = null;

  for (let attempt = 0; attempt <= maxRetries; attempt++) {
    try {
      const resultJson =
        await LocalIntelligenceCoreModule.downloadModel(modelId);
      const result = JSON.parse(resultJson);
      if (!result?.path || typeof result.path !== 'string') {
        throw new Error(result?.error || 'Download returned no model path');
      }
      return result.path;
    } catch (error) {
      lastError = error instanceof Error ? error : new Error(String(error));

      // Check if it's a network error worth retrying
      const isRetryable = isNetworkError(lastError);

      if (signal.aborted || !isRetryable || attempt >= maxRetries) {
        break;
      }

      // Exponential backoff
      const delay = retryDelayMs * Math.pow(2, attempt);
      await new Promise<void>((resolve) => {
        const finish = () => {
          clearTimeout(timer);
          signal.removeEventListener('abort', finish);
          resolve();
        };
        const timer = setTimeout(finish, delay);
        signal.addEventListener('abort', finish);
      });
      if (signal.aborted) {
        lastError = new Error('Download cancelled');
        break;
      }
    }
  }

  throw new ModelDownloadError(
    modelId,
    lastError ?? new Error('Unknown error'),
  );
}

function isNetworkError(error: Error): boolean {
  const message = error.message.toLowerCase();
  return (
    message.includes('network') ||
    message.includes('timeout') ||
    message.includes('connection') ||
    message.includes('offline') ||
    message.includes('internet') ||
    message.includes('timed out') ||
    message.includes('could not connect')
  );
}

export async function cancelDownload(modelId: string): Promise<boolean> {
  validateModelId(modelId);
  ensureInitialized();
  const transfer = downloads.get(modelId);
  const queued = waiting.has(modelId);
  transfer?.controller.abort();
  const cancelled =
    queued || (await LocalIntelligenceCoreModule.cancelDownload(modelId));
  if (transfer) await transfer.promise.catch(() => undefined);
  return cancelled || !!transfer;
}

export async function deleteModel(modelId: string): Promise<boolean> {
  validateModelId(modelId);
  ensureInitialized();
  if (downloads.has(modelId)) await cancelDownload(modelId);
  await releaseSessions({ id: modelId });
  return LocalIntelligenceCoreModule.deleteModel(modelId);
}

export async function clearModelCache(): Promise<void> {
  ensureInitialized();
  await Promise.all([...downloads.keys()].map(cancelDownload));
  await releaseSessions({});
  await LocalIntelligenceCoreModule.clearModelCache();
}

export async function getCacheSize(): Promise<number> {
  ensureInitialized();
  return LocalIntelligenceCoreModule.getCacheSize();
}

export async function hasBundledModel(modelId: string): Promise<boolean> {
  validateModelId(modelId);
  return LocalIntelligenceCoreModule.hasBundledModel(modelId);
}

export function isReady(): boolean {
  return isInitialized;
}

export function getConfig(): CoreConfig {
  return { ...currentConfig };
}

export type ModelDownloadedCallback = (event: {
  modelId: string;
  path: string;
  format: string;
}) => void;

export function onModelDownloaded(
  callback: ModelDownloadedCallback,
): () => void {
  const subscription = getEventEmitter().addListener(
    'LocalIntelligenceModelDownloaded',
    callback,
  );
  return () => subscription.remove();
}

function validateModelId(modelId: string): void {
  if (!/^[a-zA-Z0-9_-][a-zA-Z0-9_.-]*$/.test(modelId))
    throw new Error('Invalid model identifier');
}

export async function getModelMetadata(
  modelId: string,
): Promise<ModelMetadata> {
  validateModelId(modelId);
  const cdnBaseUrl =
    currentConfig.cdnBaseUrl || 'https://cdn.localintelligence.dev/models';
  const metadataUrl = `${cdnBaseUrl}/${modelId}/latest/metadata.json`;

  try {
    const response = await fetch(metadataUrl);
    if (!response.ok) {
      throw new NetworkError(
        metadataUrl,
        `Failed to fetch metadata: ${response.status}`,
        response.status,
      );
    }
    const metadata = (await response.json()) as ModelMetadata & {
      model_id?: string;
    };
    return {
      ...metadata,
      id: metadata.id ?? metadata.model_id ?? modelId,
      name: metadata.name ?? modelId,
      version: metadata.version ?? 'unversioned',
      size_bytes:
        metadata.size_bytes ??
        Object.values(metadata.files ?? {}).reduce(
          (total, file) => total + file.size_bytes,
          0,
        ),
      format:
        metadata.format ?? (modelId === 'minilm-l6-v2' ? 'tflite' : undefined),
    };
  } catch (error) {
    if (error instanceof NetworkError) throw error;
    throw new NetworkError(
      metadataUrl,
      `Network error: ${error instanceof Error ? error.message : String(error)}`,
    );
  }
}

export async function checkForModelUpdate(modelId: string): Promise<{
  hasUpdate: boolean;
  currentVersion?: string;
  latestVersion: string;
  changelog?: string;
}> {
  ensureInitialized();

  // Fetch latest metadata from CDN
  const latestMetadata = await getModelMetadata(modelId);
  const status = await getModelStatus(modelId);

  // Check if we have a local version
  if (status.state !== 'ready') {
    return {
      hasUpdate: true,
      latestVersion: latestMetadata.version,
    };
  }

  // Read local metadata to compare versions
  try {
    const localMetadataJson =
      await LocalIntelligenceCoreModule.getLocalModelMetadata(modelId);
    const localMetadata = JSON.parse(localMetadataJson) as {
      version?: string;
    };

    const currentVersion = localMetadata.version || 'unversioned';
    const latestVersion = latestMetadata.version;

    // Compare semantic versions
    const hasUpdate =
      latestVersion !== 'unversioned' &&
      (currentVersion === 'unversioned' ||
        compareVersions(currentVersion, latestVersion) < 0);

    return {
      hasUpdate,
      currentVersion,
      latestVersion,
    };
  } catch {
    // No local metadata, assume update needed
    return {
      hasUpdate: true,
      latestVersion: latestMetadata.version,
    };
  }
}

/**
 * Compare two semantic version strings.
 * Returns: -1 if v1 < v2, 0 if v1 === v2, 1 if v1 > v2
 */
function compareVersions(v1: string, v2: string): number {
  const parts1 = v1.split('.').map((p) => parseInt(p, 10) || 0);
  const parts2 = v2.split('.').map((p) => parseInt(p, 10) || 0);

  const maxLen = Math.max(parts1.length, parts2.length);
  for (let i = 0; i < maxLen; i++) {
    const p1 = parts1[i] || 0;
    const p2 = parts2[i] || 0;
    if (p1 < p2) return -1;
    if (p1 > p2) return 1;
  }
  return 0;
}

/**
 * Update a model to the latest version.
 * Downloads the new version and replaces the existing one.
 */
export async function updateModel(
  modelId: string,
  onProgress?: DownloadProgressCallback,
): Promise<{ path: string; version: string }> {
  ensureInitialized();

  const updateInfo = await checkForModelUpdate(modelId);
  if (!updateInfo.hasUpdate) {
    const status = await getModelStatus(modelId);
    if (status.state === 'ready') {
      return {
        path: status.path,
        version: updateInfo.currentVersion ?? updateInfo.latestVersion,
      };
    }
  }

  // Download the latest version
  const path = await downloadModel(modelId, onProgress);
  return { path, version: updateInfo.latestVersion };
}

function ensureInitialized(): void {
  if (!isInitialized) {
    throw new InitializationError(
      '@local-intelligence/core is not initialized. Call initialize() first.',
    );
  }
}

/** Only download accesses the network. The root must be a trusted application directory. */
export function models(action: 'list'): Promise<ModelInfoEntry[]>;
export function models(
  action: ModelAction,
  modelId: string,
  modelRoot: string,
): Promise<ManagedModel>;
export function models(
  action: ModelAction | 'list',
  modelId = '',
  modelRoot = '',
) {
  if (action === 'list') return executeLocal({ op: 'model.list' });
  return executeLocal({ op: `model.${action}` as const, modelId, modelRoot });
}

/** Verify an existing native cache entry without replacing files or using the network. */
export async function verifyCachedModel(modelId: string): Promise<boolean> {
  const status = await getModelStatus(modelId);
  if (status.state !== 'ready') {
    throw new LocalIntelligenceError(
      'Model is not installed',
      'MODEL_NOT_FOUND',
    );
  }
  const suffix = '/' + modelId + '.model';
  const directory = status.path.endsWith(suffix)
    ? status.path
    : status.path.slice(0, status.path.lastIndexOf('/'));
  if (!directory.endsWith(suffix)) {
    throw new Error(
      'Verification needs a complete downloaded package. Re-download this legacy or bundled model.',
    );
  }
  return executeLocal({
    op: 'model.verifyCache',
    modelId,
    modelRoot: directory,
  });
}
