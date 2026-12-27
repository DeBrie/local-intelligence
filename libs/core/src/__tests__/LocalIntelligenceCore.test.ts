/**
 * Integration tests for @local-intelligence/core
 *
 * Note: These tests require mocking the native modules since they run in Node.js.
 * For full E2E testing, use Detox or similar frameworks.
 */

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { NativeModules, NativeEventEmitter } from 'react-native';

// Mock React Native modules
jest.mock('react-native', () => ({
  NativeModules: {
    LocalIntelligenceCore: {
      executeLocal: jest.fn(),
      cancelLocal: jest.fn(),
      initialize: jest.fn(),
      getDeviceCapabilities: jest.fn(),
      getModelStatus: jest.fn(),
      downloadModel: jest.fn(),
      cancelDownload: jest.fn(),
      deleteModel: jest.fn(),
      clearModelCache: jest.fn(),
      getCacheSize: jest.fn(),
    },
  },
  NativeEventEmitter: jest.fn().mockImplementation(() => ({
    addListener: jest.fn(() => ({ remove: jest.fn() })),
    removeAllListeners: jest.fn(),
  })),
  Platform: {
    select: jest.fn((obj) => obj.default || obj.ios),
  },
}));

let errors: typeof import('../errors');

describe('@local-intelligence/core', () => {
  let api: typeof import('../LocalIntelligenceCore');
  let features: typeof import('../featureModel');
  const mockNativeModule = NativeModules.LocalIntelligenceCore;

  beforeEach(() => {
    jest.clearAllMocks();
    jest.isolateModules(() => {
      api = require('../LocalIntelligenceCore');
      features = require('../featureModel');
      errors = require('../errors');
    });
  });

  describe('shared SDK', () => {
    const request = {
      op: 'chat',
      modelPath: '/models/chat',
      prompt: 'Hi',
    } as const;

    it('shares model operations without initializing the native download cache', async () => {
      mockNativeModule.executeLocal
        .mockResolvedValueOnce('[]')
        .mockResolvedValueOnce('{"state":"missing"}');
      await expect(api.models('list')).resolves.toEqual([]);
      await expect(api.models('status', 'chat', '/models')).resolves.toEqual({
        state: 'missing',
      });
      expect(
        mockNativeModule.executeLocal.mock.calls.map(([request]: string[]) =>
          JSON.parse(request),
        ),
      ).toEqual([
        { op: 'model.list' },
        { op: 'model.status', modelId: 'chat', modelRoot: '/models' },
      ]);
      expect(mockNativeModule.downloadModel).not.toHaveBeenCalled();
    });

    it.each(['', '/speech.onnx'])(
      'verifies renamed files and directory packages in place %s',
      async (suffix) => {
        mockNativeModule.initialize.mockResolvedValueOnce(true);
        await api.initialize();
        mockNativeModule.getModelStatus.mockResolvedValueOnce(
          JSON.stringify({
            state: 'ready',
            path: '/cache/speech.model' + suffix,
          }),
        );
        mockNativeModule.executeLocal.mockResolvedValueOnce('true');
        await expect(api.verifyCachedModel('speech')).resolves.toBe(true);
        expect(
          JSON.parse(mockNativeModule.executeLocal.mock.calls[0][0]),
        ).toEqual({
          op: 'model.verifyCache',
          modelId: 'speech',
          modelRoot: '/cache/speech.model',
        });
      },
    );

    it('uses the same default model IDs as the Rust SDK', () => {
      const defaults = resolve(
        __dirname,
        '../../../../rust/sdk/src/defaults.json',
      );
      expect(api.DEFAULT_MODELS).toEqual(
        JSON.parse(readFileSync(defaults, 'utf8')),
      );
    });

    it('forwards a model root for local and streaming generation', async () => {
      const input = {
        op: 'chat',
        modelRoot: '/models',
        prompt: 'Hi',
      } as const;
      mockNativeModule.executeLocal
        .mockResolvedValueOnce('"hello"')
        .mockResolvedValueOnce('"hello"');
      await expect(api.executeLocal(input)).resolves.toEqual('hello');
      await expect(api.streamLocal(input, () => true)).resolves.toEqual(
        'hello',
      );
      expect(mockNativeModule.executeLocal.mock.calls).toEqual([
        [JSON.stringify(input), ''],
        [JSON.stringify(input), '1'],
      ]);
    });

    it('can use local models before download initialization', async () => {
      const input = {
        op: 'embed',
        modelPath: '/models/mini',
        text: 'Hi',
      } as const;
      mockNativeModule.executeLocal.mockResolvedValueOnce('[0,1]');
      await expect(api.executeLocal(input)).resolves.toEqual([0, 1]);
      expect(mockNativeModule.executeLocal).toHaveBeenCalledWith(
        JSON.stringify(input),
        '',
      );
      expect(mockNativeModule.initialize).not.toHaveBeenCalled();
    });

    it('filters other streams and ignores queued events after cancellation', async () => {
      mockNativeModule.executeLocal.mockResolvedValueOnce('"late"');
      const listener = jest.fn(() => false);
      const result = api.streamLocal(request, listener);
      const id = mockNativeModule.executeLocal.mock.calls[0][1];
      const emitter = jest.mocked(NativeEventEmitter).mock.results[0].value;
      const emit = emitter.addListener.mock.calls[0][1];
      emit({ id: 'other', delta: 'unrelated' });
      emit({ id, delta: 'first' });
      emit({ id, delta: 'late' });
      await expect(result).rejects.toThrow('Generation cancelled');
      expect(listener.mock.calls).toEqual([['first']]);
      expect(mockNativeModule.cancelLocal).toHaveBeenCalledWith(id);
      expect(
        emitter.addListener.mock.results[0].value.remove,
      ).toHaveBeenCalledTimes(1);
    });

    it('can abort an active stream before its first fragment', async () => {
      const controller = new AbortController();
      mockNativeModule.executeLocal.mockImplementationOnce(async () => {
        controller.abort();
        throw new Error('native cancellation');
      });
      await expect(
        api.streamLocal(request, () => true, controller.signal),
      ).rejects.toMatchObject({ code: 'CANCELLED' });
      const id = mockNativeModule.executeLocal.mock.calls[0][1];
      expect(mockNativeModule.cancelLocal).toHaveBeenCalledWith(id);
    });

    it('keeps listener exceptions when native cancellation also fails', async () => {
      mockNativeModule.executeLocal.mockRejectedValueOnce(
        new Error('cancelled'),
      );
      const failure = new Error('render failed');
      const result = api.streamLocal(request, () => {
        throw failure;
      });
      const id = mockNativeModule.executeLocal.mock.calls[0][1];
      const emitter = jest.mocked(NativeEventEmitter).mock.results[0].value;
      emitter.addListener.mock.calls[0][1]({ id, delta: 'first' });
      await expect(result).rejects.toBe(failure);
      expect(mockNativeModule.cancelLocal).toHaveBeenCalledWith(id);
      expect(
        emitter.addListener.mock.results[0].value.remove,
      ).toHaveBeenCalledTimes(1);
    });
  });

  describe('initialize', () => {
    it('should initialize with default config', async () => {
      mockNativeModule.initialize.mockResolvedValue(true);

      await api.initialize();

      expect(mockNativeModule.initialize).toHaveBeenCalledWith(
        expect.stringContaining(
          '"cdnBaseUrl":"https://cdn.localintelligence.dev/models"',
        ),
      );
      expect(api.isReady()).toBe(true);
    });

    it('should initialize with custom config', async () => {
      mockNativeModule.initialize.mockResolvedValue(true);

      await api.initialize({
        cdnBaseUrl: 'https://custom.cdn.com/models',
        maxConcurrentDownloads: 4,
        enableLogging: true,
      });

      expect(mockNativeModule.initialize).toHaveBeenCalledWith(
        expect.stringContaining('"cdnBaseUrl":"https://custom.cdn.com/models"'),
      );
    });

    it('should throw InitializationError on failure', async () => {
      mockNativeModule.initialize.mockRejectedValue(new Error('Native error'));

      await expect(api.initialize()).rejects.toThrow(
        errors.InitializationError,
      );
    });

    it('should not reinitialize if already initialized', async () => {
      mockNativeModule.initialize.mockResolvedValue(true);

      await api.initialize();
      await api.initialize();

      expect(mockNativeModule.initialize).toHaveBeenCalledTimes(1);
    });
  });

  describe('getDeviceCapabilities', () => {
    beforeEach(async () => {
      mockNativeModule.initialize.mockResolvedValue(true);
      await api.initialize();
    });

    it('should return device capabilities', async () => {
      const mockCapabilities = {
        platform: 'android',
        osVersion: '14',
        hasNPU: true,
        hasGPU: true,
        ramGB: 8,
        supportsFoundationModels: false,
        supportedDelegates: ['cpu', 'gpu', 'nnapi'],
      };

      mockNativeModule.getDeviceCapabilities.mockResolvedValue(
        JSON.stringify(mockCapabilities),
      );

      const capabilities = await api.getDeviceCapabilities();

      expect(capabilities).toEqual(mockCapabilities);
      expect(capabilities.platform).toBe('android');
      expect(capabilities.hasNPU).toBe(true);
    });
  });

  describe('getModelStatus', () => {
    beforeEach(async () => {
      mockNativeModule.initialize.mockResolvedValue(true);
      await api.initialize();
    });

    it('should return not_downloaded status for new model', async () => {
      mockNativeModule.getModelStatus.mockResolvedValue(
        JSON.stringify({ state: 'not_downloaded' }),
      );

      const status = await api.getModelStatus('bert-small-pii');

      expect(status.state).toBe('not_downloaded');
    });

    it('should return ready status for downloaded model', async () => {
      mockNativeModule.getModelStatus.mockResolvedValue(
        JSON.stringify({
          state: 'ready',
          sizeBytes: 38000000,
          path: '/data/models/bert-small-pii.onnx',
        }),
      );

      const status = await api.getModelStatus('bert-small-pii');

      expect(status.state).toBe('ready');
      if (status.state === 'ready') {
        expect(status.sizeBytes).toBe(38000000);
        expect(status.path).toContain('bert-small-pii');
      }
    });
  });

  describe('downloadModel', () => {
    beforeEach(async () => {
      mockNativeModule.initialize.mockResolvedValue(true);
      await api.initialize();
    });

    it('passes the installed package directory unchanged to inference', async () => {
      const id = api.DEFAULT_MODELS.translate;
      const path = `/cache/${id}.model`;
      mockNativeModule.downloadModel.mockResolvedValueOnce(
        JSON.stringify({ path, format: 'onnx' }),
      );
      mockNativeModule.getModelStatus.mockResolvedValueOnce(
        JSON.stringify({ state: 'ready', sizeBytes: 127000000, path }),
      );
      const modelPath = await api.downloadModel(id);
      expect(mockNativeModule.downloadModel).toHaveBeenCalledWith(
        'opus-mt-en-es-int8',
      );
      expect(modelPath).toBe(path);
      expect(await api.getModelStatus(id)).toMatchObject({
        state: 'ready',
        path: modelPath,
      });
      mockNativeModule.executeLocal.mockResolvedValueOnce('"Hola"');
      const input = {
        op: 'translate',
        modelPath,
        text: 'Hello',
        source: 'en',
        target: 'es',
      } as const;
      await expect(api.executeLocal(input)).resolves.toEqual('Hola');
      expect(mockNativeModule.executeLocal).toHaveBeenCalledWith(
        JSON.stringify(input),
        '',
      );
    });

    it('preserves per-file checksums and totals a manifest without a top-level size', async () => {
      const files = {
        'det.onnx': { size_bytes: 4096, sha256: 'a'.repeat(64) },
        'rec.onnx': { size_bytes: 8192, sha256: 'b'.repeat(64) },
        'LICENSE.txt': { size_bytes: 150, sha256: 'c'.repeat(64) },
        'NOTICE.txt': { size_bytes: 50, sha256: 'd'.repeat(64) },
      };
      const modelId = api.DEFAULT_MODELS.ocr;
      const fetch = jest.spyOn(globalThis, 'fetch').mockResolvedValueOnce(
        Response.json({
          model_id: modelId,
          format: 'onnx',
          license: 'Apache-2.0',
          files,
        }),
      );
      try {
        expect(await api.getModelMetadata(modelId)).toMatchObject({
          id: modelId,
          license: 'Apache-2.0',
          size_bytes: 12488,
          files,
        });
      } finally {
        fetch.mockRestore();
      }
    });

    it('should download model and return path', async () => {
      mockNativeModule.downloadModel.mockResolvedValue(
        JSON.stringify({
          path: '/data/models/bert-small-pii.onnx',
          format: 'onnx',
        }),
      );

      const path = await api.downloadModel('bert-small-pii');

      expect(path).toBe('/data/models/bert-small-pii.onnx');
      expect(mockNativeModule.downloadModel).toHaveBeenCalledWith(
        'bert-small-pii',
      );
    });

    it('should throw ModelDownloadError on failure', async () => {
      mockNativeModule.downloadModel.mockResolvedValue(
        JSON.stringify({ error: 'Network error' }),
      );

      await expect(
        api.downloadModel('bert-small-pii', { maxRetries: 0 }),
      ).rejects.toThrow(errors.ModelDownloadError);
    });

    it('should call progress callback during download', async () => {
      mockNativeModule.downloadModel.mockResolvedValue(
        JSON.stringify({ path: '/data/models/bert-small-pii.onnx' }),
      );

      const onProgress = jest.fn();
      await api.downloadModel('bert-small-pii', onProgress);

      const mockEmitter = jest.mocked(NativeEventEmitter).mock.results[0].value;
      expect(mockEmitter.addListener).toHaveBeenCalledWith(
        'LocalIntelligenceDownloadProgress',
        expect.any(Function),
      );
    });
  });

  describe('shared transfers', () => {
    beforeEach(async () => {
      mockNativeModule.initialize.mockResolvedValue(true);
      await Promise.all([
        api.initialize({ cdnBaseUrl: 'https://test.example/models' }),
        api.initialize(),
      ]);
    });

    it('coalesces first use and reuses a complete model offline', async () => {
      const path = '/cache/chat.model';
      mockNativeModule.getModelStatus
        .mockResolvedValueOnce('{"state":"not_downloaded"}')
        .mockResolvedValueOnce('{"state":"downloading","progress":0.1}')
        .mockResolvedValueOnce(JSON.stringify({ state: 'ready', path }));
      mockNativeModule.downloadModel.mockResolvedValueOnce(
        JSON.stringify({ path }),
      );
      expect(
        await Promise.all([
          api.prepareDefaultModel('chat'),
          api.prepareDefaultModel('chat'),
        ]),
      ).toEqual([path, path]);
      expect(await api.prepareDefaultModel('chat')).toBe(path);
      expect(mockNativeModule.downloadModel).toHaveBeenCalledTimes(1);
      expect(mockNativeModule.downloadModel).toHaveBeenCalledWith(
        api.DEFAULT_MODELS.chat,
      );
      expect(mockNativeModule.getModelStatus).toHaveBeenCalledTimes(3);
    });

    it('propagates cache and verification errors without a fallback', async () => {
      mockNativeModule.getModelStatus
        .mockResolvedValueOnce('{"state":"error","message":"cache failure"}')
        .mockResolvedValueOnce('{"state":"not_downloaded"}');
      mockNativeModule.downloadModel.mockRejectedValueOnce(
        new Error('checksum failure'),
      );
      await expect(api.prepareDefaultModel('ocr')).rejects.toThrow(
        'cache failure',
      );
      await expect(api.prepareDefaultModel('ocr')).rejects.toThrow(
        'checksum failure',
      );
      expect(mockNativeModule.downloadModel).toHaveBeenCalledTimes(1);
    });

    it('coalesces first use and releases the feature before cache deletion', async () => {
      const id = 'distilbert-sst2';
      let ready = false;
      const native = {
        getModelStatus: async () => JSON.stringify({ isModelReady: ready }),
        notifyModelDownloaded: jest.fn(() => {
          ready = true;
        }),
        unloadModel: jest.fn(async () => {
          ready = false;
          return true;
        }),
      };
      const feature = features.createFeatureModel(id, native);
      mockNativeModule.getModelStatus.mockResolvedValue(
        '{"state":"not_downloaded"}',
      );
      mockNativeModule.downloadModel.mockResolvedValue(
        '{"path":"/cache/graph.onnx"}',
      );
      mockNativeModule.deleteModel.mockImplementationOnce(async () => {
        expect(ready).toBe(false);
        return true;
      });
      await feature.connect(false);
      await expect(feature.prepare(false)).rejects.toMatchObject({
        code: 'MODEL_NOT_FOUND',
      });
      expect(mockNativeModule.downloadModel).not.toHaveBeenCalled();
      await Promise.all([feature.prepare(true), feature.prepare(true)]);
      expect(ready).toBe(true);
      expect(native.notifyModelDownloaded).toHaveBeenCalledTimes(1);
      expect(mockNativeModule.downloadModel).toHaveBeenCalledTimes(1);
      await api.deleteModel(id);
      expect(native.unloadModel).toHaveBeenCalledTimes(1);
      feature.disconnect();
    });

    it('keeps an SDK folder separate and rejects corrupt graphs before native loading', async () => {
      const native = {
        getModelStatus: jest.fn(),
        notifyModelDownloaded: jest.fn(),
        unloadModel: jest.fn().mockResolvedValue(false),
      };
      const feature = features.createFeatureModel('bert-small-pii', native);
      mockNativeModule.executeLocal
        .mockResolvedValueOnce('{"state":"ready"}')
        .mockRejectedValueOnce(new Error('MODEL_INTEGRITY'));
      await expect(feature.connect(false, '/private/models')).rejects.toThrow(
        'MODEL_INTEGRITY',
      );
      expect(native.notifyModelDownloaded).not.toHaveBeenCalled();
      expect(mockNativeModule.downloadModel).not.toHaveBeenCalled();
      expect(mockNativeModule.getModelStatus).not.toHaveBeenCalled();
    });

    it('surfaces a native load failure without waiting for the timeout', async () => {
      const native = {
        getModelStatus: jest.fn().mockResolvedValue(
          JSON.stringify({
            isModelReady: false,
            error: 'Invalid ONNX graph',
          }),
        ),
        notifyModelDownloaded: jest.fn(),
      };
      const feature = features.createFeatureModel('bert-small-pii', native);
      await expect(feature.waitForModel(0)).rejects.toThrow(
        'Invalid ONNX graph',
      );
    });

    it('reloads a cached model after native memory eviction', async () => {
      const native = {
        getModelStatus: jest
          .fn()
          .mockResolvedValueOnce(
            JSON.stringify({ isModelReady: false, isModelLoading: false }),
          )
          .mockResolvedValue(JSON.stringify({ isModelReady: true })),
        notifyModelDownloaded: jest.fn(),
      };
      const feature = features.createFeatureModel('bert-small-pii', native);
      mockNativeModule.getModelStatus.mockResolvedValue(
        JSON.stringify({ state: 'ready', path: '/cache/pii' }),
      );
      await feature.connect(false);
      await feature.waitForModel(1000);
      expect(native.notifyModelDownloaded).toHaveBeenCalledTimes(2);
      feature.disconnect();
    });

    it('coalesces requests, filters progress and releases every listener', async () => {
      expect(mockNativeModule.initialize).toHaveBeenCalledTimes(1);
      expect(api.getConfig().cdnBaseUrl).toBe('https://test.example/models');
      mockNativeModule.downloadModel.mockResolvedValue(
        JSON.stringify({ path: '/cache/one' }),
      );
      const progress = jest.fn();
      const requests = [
        api.downloadModel('one', progress),
        api.downloadModel('one', jest.fn()),
      ];
      const emitter = jest.mocked(NativeEventEmitter).mock.results[0].value;
      const callback = emitter.addListener.mock.calls[0][1];
      callback({ modelId: 'other', progress: 0 });
      callback({ modelId: 'one', progress: 0.5 });
      expect(progress).toHaveBeenCalledTimes(1);
      expect(await Promise.all(requests)).toEqual(['/cache/one', '/cache/one']);
      expect(mockNativeModule.downloadModel).toHaveBeenCalledTimes(1);
      for (const listener of emitter.addListener.mock.results)
        expect(listener.value.remove).toHaveBeenCalledTimes(1);
    });

    it('limits concurrent requests and cancels queued models before native work', async () => {
      let release!: (value: string) => void;
      mockNativeModule.downloadModel
        .mockImplementationOnce(
          () =>
            new Promise((resolve) => {
              release = resolve;
            }),
        )
        .mockResolvedValue(JSON.stringify({ path: '/cache/ok' }));
      const first = api.downloadModel('first');
      const second = api.downloadModel('second');
      const third = api.downloadModel('third');
      const fourth = api.downloadModel('fourth');
      const rejected = expect(third).rejects.toThrow('cancelled');
      expect(mockNativeModule.downloadModel).toHaveBeenCalledTimes(2);
      const status = api.getModelStatus('third');
      await api.cancelDownload('third');
      expect(await status).toEqual({ state: 'downloading', progress: 0 });
      await rejected;
      expect(mockNativeModule.cancelDownload).not.toHaveBeenCalled();
      release(JSON.stringify({ path: '/cache/first' }));
      await Promise.all([first, second, fourth]);
      expect(
        mockNativeModule.downloadModel.mock.calls.map(([id]: string[]) => id),
      ).toEqual(['first', 'second', 'fourth']);
    });

    it('cancels the retry delay without restarting the transfer', async () => {
      mockNativeModule.downloadModel.mockRejectedValue(new Error('offline'));
      mockNativeModule.cancelDownload.mockResolvedValue(false);
      const pending = api.downloadModel('one', { retryDelayMs: 60000 });
      const rejected = expect(pending).rejects.toThrow('cancelled');
      await Promise.resolve();
      expect(await api.cancelDownload('one')).toBe(true);
      await rejected;
      expect(mockNativeModule.downloadModel).toHaveBeenCalledTimes(1);
    });

    it('rejects invalid IDs before reaching the filesystem', async () => {
      await expect(api.deleteModel('../invalid')).rejects.toThrow(
        'Invalid model identifier',
      );
      expect(mockNativeModule.deleteModel).not.toHaveBeenCalled();
    });

    it('removes a model completion subscription when its owner disconnects', () => {
      const stop = api.onModelDownloaded(jest.fn());
      const emitter = jest.mocked(NativeEventEmitter).mock.results[0].value;
      stop();
      expect(
        emitter.addListener.mock.results[0].value.remove,
      ).toHaveBeenCalledTimes(1);
    });
  });

  describe('cancelDownload', () => {
    beforeEach(async () => {
      mockNativeModule.initialize.mockResolvedValue(true);
      await api.initialize();
    });

    it('should cancel active download', async () => {
      mockNativeModule.cancelDownload.mockResolvedValue(true);

      const result = await api.cancelDownload('bert-small-pii');

      expect(result).toBe(true);
      expect(mockNativeModule.cancelDownload).toHaveBeenCalledWith(
        'bert-small-pii',
      );
    });

    it('should return false if no active download', async () => {
      mockNativeModule.cancelDownload.mockResolvedValue(false);

      const result = await api.cancelDownload('nonexistent-model');

      expect(result).toBe(false);
    });
  });

  describe('deleteModel', () => {
    beforeEach(async () => {
      mockNativeModule.initialize.mockResolvedValue(true);
      await api.initialize();
    });

    it('should delete downloaded model', async () => {
      mockNativeModule.deleteModel.mockResolvedValue(true);

      const result = await api.deleteModel('bert-small-pii');

      expect(result).toBe(true);
    });
  });

  describe('clearModelCache', () => {
    beforeEach(async () => {
      mockNativeModule.initialize.mockResolvedValue(true);
      await api.initialize();
    });

    it('should clear all cached models', async () => {
      mockNativeModule.clearModelCache.mockResolvedValue(undefined);

      await api.clearModelCache();

      expect(mockNativeModule.clearModelCache).toHaveBeenCalled();
    });
  });

  describe('getCacheSize', () => {
    beforeEach(async () => {
      mockNativeModule.initialize.mockResolvedValue(true);
      await api.initialize();
    });

    it('should return cache size in bytes', async () => {
      mockNativeModule.getCacheSize.mockResolvedValue(83000000);

      const size = await api.getCacheSize();

      expect(size).toBe(83000000);
    });
  });

  describe('getConfig', () => {
    it('should return current config', async () => {
      mockNativeModule.initialize.mockResolvedValue(true);

      await api.initialize({
        cdnBaseUrl: 'https://test.cdn.com',
        enableLogging: true,
      });

      const config = api.getConfig();

      expect(config.cdnBaseUrl).toBe('https://test.cdn.com');
      expect(config.enableLogging).toBe(true);
    });
  });
});
