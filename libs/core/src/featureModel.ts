import {
  downloadModel,
  getModelStatus,
  initialize,
  onModelDownloaded,
} from './LocalIntelligenceCore';

interface FeatureModule {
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

/** Coordinate core's disk cache with a feature's native inference session. */
export function createFeatureModel(id: string, native: FeatureModule) {
  let unsubscribe: (() => void) | undefined;
  let pending: Promise<string> | undefined;
  let loadRequested = false;
  let failure: Error | undefined;

  function load(path: string) {
    if (loadRequested) return;
    loadRequested = true;
    native.notifyModelDownloaded(id, path);
  }

  async function download(onProgress?: (progress: number) => void) {
    await initialize();
    if (!pending) {
      failure = undefined;
      loadRequested = false;
    }
    const request = downloadModel(
      id,
      onProgress && ((event) => onProgress(event.progress * 100)),
    );
    pending = request;
    try {
      const path = await request;
      load(path);
      return path;
    } catch (error) {
      failure = error instanceof Error ? error : new Error(String(error));
      throw failure;
    } finally {
      if (pending === request) pending = undefined;
    }
  }

  async function connect(autoDownload: boolean) {
    await initialize();
    unsubscribe ??= onModelDownloaded((event) => {
      if (event.modelId === id) {
        if (!pending) loadRequested = false;
        failure = undefined;
        load(event.path);
      }
    });
    const status = await getModelStatus(id);
    if (status.state === 'ready') load(status.path);
    else if (autoDownload && status.state === 'not_downloaded')
      void download().catch(() => {
        /* reported by waitForModel */
      });
  }

  async function waitForModel(timeoutMs = 30000): Promise<void> {
    const deadline = Date.now() + timeoutMs;
    let checkedCache = false;
    while (true) {
      const state = JSON.parse(await native.getModelStatus());
      if (state.isModelReady && !pending) {
        loadRequested = false;
        return;
      }
      if (failure) throw failure;
      if (state.error && !pending) {
        loadRequested = false;
        throw new Error(state.error);
      }
      if (state.isModelLoading === false) loadRequested = false;
      if (!checkedCache && !pending && !loadRequested) {
        await initialize();
        const status = await getModelStatus(id);
        if (status.state === 'ready') load(status.path);
        checkedCache = status.state !== 'downloading';
      }
      const remaining = deadline - Date.now();
      if (remaining <= 0) {
        loadRequested = false;
        throw new Error(`${id} model loading timed out after ${timeoutMs}ms`);
      }
      await new Promise((resolve) =>
        setTimeout(resolve, Math.min(100, remaining)),
      );
    }
  }

  function disconnect() {
    unsubscribe?.();
    unsubscribe = undefined;
    loadRequested = false;
    failure = undefined;
  }
  return { connect, disconnect, download, waitForModel };
}
