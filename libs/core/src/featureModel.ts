import {
  downloadModel,
  getModelStatus,
  initialize,
  onModelDownloaded,
  models,
} from './LocalIntelligenceCore';

import { trackSession } from './featureSessions';
import {
  ModelDownloadError,
  ModelNotFoundError,
  LocalIntelligenceError,
} from './errors';

interface FeatureModule {
  unloadModel?(): Promise<boolean>;
  getModelStatus(): Promise<string>;
  notifyModelDownloaded(modelId: string, path: string): void;
}

/** Reject invalid overrides before JSON serialization can turn NaN into null. */
export function validateIntraOpNumThreads(count?: number): number | undefined {
  if (count === undefined) return undefined;
  if (!Number.isInteger(count) || count < 1 || count > 256) {
    throw new RangeError('intraOpNumThreads must be an integer from 1 to 256');
  }
  return count;
}

/** Coordinate the core cache or a verified SDK directory with one feature session. */
export function createFeatureModel(id: string, native: FeatureModule) {
  let unsubscribe: (() => void) | undefined;
  let pending: Promise<string> | undefined;
  let loadRequested = false;
  let failure: Error | undefined;
  let root: string | undefined;
  let generation = 0;
  let loadedFrom: string | undefined;
  let preparing: Promise<void> | undefined;

  async function unload() {
    generation++;
    loadRequested = false;
    failure = undefined;
    preparing = undefined;
    if (!native.unloadModel) return false;
    return native.unloadModel();
  }

  function load(path: string) {
    if (loadRequested) return;
    loadRequested = true;
    failure = undefined;
    loadedFrom = root;
    native.notifyModelDownloaded(id, path);
    trackSession(id, { root, unload });
  }

  async function cached() {
    if (root === undefined) return getModelStatus(id);
    const status = await models('status', id, root);
    if (status.state === 'missing') return { state: 'not_downloaded' } as const;
    const verified = await models('verify', id, root);
    return { state: 'ready', path: verified.path + '/model.onnx' } as const;
  }

  async function download(onProgress?: (progress: number) => void) {
    const current = generation;
    if (root === undefined) await initialize();
    if (current !== generation) throw new Error('Model preparation cancelled');
    if (!pending) {
      failure = undefined;
      loadRequested = false;
    }
    const request =
      root === undefined
        ? downloadModel(
            id,
            onProgress && ((event) => onProgress(event.progress * 100)),
          )
        : (pending ??
          models('download', id, root).then(
            (model) => model.path + '/model.onnx',
          ));
    pending = request;
    try {
      const path = await request;
      if (current === generation) load(path);
      return path;
    } catch (error) {
      if (current === generation)
        failure = error instanceof Error ? error : new Error(String(error));
      throw error;
    } finally {
      if (pending === request) pending = undefined;
    }
  }

  async function connect(autoDownload: boolean, modelRoot?: string) {
    if (loadedFrom !== modelRoot) await unload();
    const current = generation;
    root = modelRoot;
    if (root === undefined) {
      await initialize();
      if (current !== generation) return;
      unsubscribe ??= onModelDownloaded((event) => {
        if (event.modelId === id && !pending) {
          loadRequested = false;
          load(event.path);
        }
      });
    }
    const status = await cached();
    if (current !== generation) return;
    if (status.state === 'ready') load(status.path);
    else if (status.state === 'error')
      throw new ModelDownloadError(id, new Error(status.message));
    else if (autoDownload && status.state === 'not_downloaded')
      void download().catch(() => {
        /* reported by waitForModel */
      });
  }

  function prepare(
    autoDownload: boolean,
    onProgress?: (progress: number) => void,
  ) {
    if (preparing) return preparing;
    const task = prepareOnce(autoDownload, onProgress).finally(() => {
      if (preparing === task) preparing = undefined;
    });
    preparing = task;
    return task;
  }

  async function prepareOnce(
    autoDownload: boolean,
    onProgress?: (progress: number) => void,
  ) {
    const current = generation;
    if (pending) await pending;
    else if (!loadRequested) {
      const state = JSON.parse(await native.getModelStatus());
      if (!state.isModelReady && !state.isModelLoading) {
        const status = await cached();
        if (current !== generation)
          throw new Error('Model preparation cancelled');
        if (status.state === 'ready') load(status.path);
        else if (status.state === 'error')
          throw new ModelDownloadError(id, new Error(status.message));
        else if (autoDownload) await download(onProgress);
        else if (status.state !== 'downloading')
          throw new ModelNotFoundError(id);
      }
    }
    if (current !== generation) throw new Error('Model preparation cancelled');
    await waitForModel();
  }

  async function waitForModel(timeoutMs = 30000): Promise<void> {
    const deadline = Date.now() + timeoutMs;
    const current = generation;
    let checkedCache = false;
    while (true) {
      const state = JSON.parse(await native.getModelStatus());
      if (current !== generation)
        throw new Error('Model preparation cancelled');
      if (state.isModelReady && !pending) {
        loadRequested = false;
        return;
      }
      if (failure) throw failure;
      if (state.error && !pending) {
        loadRequested = false;
        throw new LocalIntelligenceError(state.error, 'MODEL_ENGINE');
      }
      if (state.isModelLoading === false) loadRequested = false;
      if (!checkedCache && !pending && !loadRequested) {
        if (root === undefined) await initialize();
        const status = await cached();
        if (current !== generation)
          throw new Error('Model preparation cancelled');
        if (status.state === 'ready') load(status.path);
        checkedCache = status.state !== 'downloading';
      }
      const remaining = deadline - Date.now();
      if (remaining <= 0) {
        loadRequested = false;
        throw new LocalIntelligenceError(
          `${id} model loading timed out after ${timeoutMs}ms`,
          'MODEL_TIMEOUT',
        );
      }
      await new Promise((resolve) =>
        setTimeout(resolve, Math.min(100, remaining)),
      );
    }
  }

  function disconnect() {
    generation++;
    unsubscribe?.();
    unsubscribe = undefined;
    preparing = undefined;
    pending = undefined;
    root = undefined;
    loadRequested = false;
    failure = undefined;
  }
  return { connect, disconnect, download, waitForModel, prepare, unload };
}
