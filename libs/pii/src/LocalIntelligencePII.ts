import {
  createFeatureModel,
  executeLocal,
  type LocalRequest,
  InitializationError,
  validateIntraOpNumThreads,
} from '@local-intelligence/core';
import {
  PII_MODEL_ID,
  ML_REQUIRED_TYPES,
  DEFAULT_ENABLED_TYPES,
} from './constants';
import { NativeModules, NativeEventEmitter, Platform } from 'react-native';
import type {
  PIIConfig,
  PIIEntity,
  RedactionResult,
  PIIStats,
  CustomPattern,
} from './types';

const LINKING_ERROR =
  `The package '@local-intelligence/pii' doesn't seem to be linked. Make sure: \n\n` +
  Platform.select({ ios: "- You have run 'pod install'\n", default: '' }) +
  '- You rebuilt the app after installing the package\n' +
  '- You are not using Expo Go\n';

const NativeModule = NativeModules.LocalIntelligencePII;

const LocalIntelligencePIIModule = NativeModule
  ? NativeModule
  : new Proxy(
      {},
      {
        get() {
          throw new Error(LINKING_ERROR);
        },
      },
    );

let eventEmitter: NativeEventEmitter | null = null;
let isInitialized = false;
let currentConfig: PIIConfig = {};
const model = createFeatureModel(PII_MODEL_ID, LocalIntelligencePIIModule);

function getEventEmitter(): NativeEventEmitter {
  if (!eventEmitter) {
    eventEmitter = new NativeEventEmitter(LocalIntelligencePIIModule);
  }
  return eventEmitter;
}

let initializing: Promise<boolean> | undefined;
export function initialize(config: PIIConfig = {}): Promise<boolean> {
  return start(config, config.autoDownload ?? true);
}

function start(config: PIIConfig, autoDownload: boolean): Promise<boolean> {
  if (isInitialized) return Promise.resolve(true);
  return (initializing ??= configure(config, autoDownload).finally(() => {
    initializing = undefined;
  }));
}

async function configure(
  config: PIIConfig,
  autoDownload: boolean,
): Promise<boolean> {
  const nativeConfig = {
    intraOpNumThreads: validateIntraOpNumThreads(config.intraOpNumThreads),
    enabledTypes: [
      ...new Set(
        (config.enabledTypes ?? DEFAULT_ENABLED_TYPES).map((type) => {
          if (type === 'email') return 'email_address';
          if (type === 'phone') return 'phone_number';
          if (type === 'ssn') return 'us_ssn';
          return type;
        }),
      ),
    ],
    redactionChar: config.redactionChar ?? '*',
    minConfidence: config.minConfidence ?? 0.7,
    preserveLength: config.preserveLength ?? true,
  };

  const result = await LocalIntelligencePIIModule.initialize(
    JSON.stringify(nativeConfig),
  );
  if (!result) return false;
  for (const pattern of config.customPatterns ?? []) {
    if (
      !(await LocalIntelligencePIIModule.addCustomPattern(
        pattern.name,
        pattern.pattern,
        pattern.type,
      ))
    ) {
      throw new Error(`Unable to install pattern ${pattern.name}`);
    }
  }
  if (
    NativeModules.LocalIntelligenceCore &&
    ML_REQUIRED_TYPES.some((type) => nativeConfig.enabledTypes.includes(type))
  ) {
    await model.connect(autoDownload, config.modelRoot);
  }
  currentConfig = config;
  isInitialized = true;
  return true;
}

export async function detectEntities(text: string): Promise<PIIEntity[]> {
  if (!isInitialized) {
    throw new Error(
      '@local-intelligence/pii is not initialized. Call initialize() first.',
    );
  }

  const resultJson = await LocalIntelligencePIIModule.detectEntities(text);
  return JSON.parse(resultJson) as PIIEntity[];
}

type WithoutText<T> = T extends unknown ? Omit<T, 'op' | 'text'> : never;
export type RedactLocalOptions = WithoutText<
  Extract<LocalRequest, { op: 'pii' | 'pii.redact' }>
>;

/** One offline SDK call. Returns only masked text and a count, with no redaction event. */
export async function redactLocal(text: string, options: RedactLocalOptions) {
  if (!options?.modelRoot?.startsWith('/'))
    throw new TypeError('Expected an absolute local model root');
  return executeLocal({ ...options, op: 'pii.redact', text });
}

export async function redact(text: string): Promise<RedactionResult> {
  if (!isInitialized) {
    throw new Error(
      '@local-intelligence/pii is not initialized. Call initialize() first.',
    );
  }

  const resultJson = await LocalIntelligencePIIModule.redactText(text);
  return JSON.parse(resultJson) as RedactionResult;
}

export async function redactBatch(texts: string[]): Promise<RedactionResult[]> {
  if (!isInitialized) {
    throw new Error(
      '@local-intelligence/pii is not initialized. Call initialize() first.',
    );
  }

  const resultJson = await LocalIntelligencePIIModule.redactBatch(texts);
  return JSON.parse(resultJson) as RedactionResult[];
}

export async function addCustomPattern(
  pattern: CustomPattern,
): Promise<boolean> {
  if (!isInitialized) {
    throw new Error(
      '@local-intelligence/pii is not initialized. Call initialize() first.',
    );
  }

  return LocalIntelligencePIIModule.addCustomPattern(
    pattern.name,
    pattern.pattern,
    pattern.type,
  );
}

export async function removeCustomPattern(name: string): Promise<boolean> {
  if (!isInitialized) {
    throw new Error(
      '@local-intelligence/pii is not initialized. Call initialize() first.',
    );
  }

  return LocalIntelligencePIIModule.removeCustomPattern(name);
}

export async function getStats(): Promise<PIIStats> {
  if (!isInitialized) {
    throw new Error(
      '@local-intelligence/pii is not initialized. Call initialize() first.',
    );
  }

  const resultJson = await LocalIntelligencePIIModule.getStats();
  return JSON.parse(resultJson) as PIIStats;
}

export async function resetStats(): Promise<boolean> {
  if (!isInitialized) {
    throw new Error(
      '@local-intelligence/pii is not initialized. Call initialize() first.',
    );
  }

  return LocalIntelligencePIIModule.resetStats();
}

export type PIIEventCallback = (data: {
  text: string;
  entities: PIIEntity[];
}) => void;

export function onRedaction(callback: PIIEventCallback): () => void {
  const emitter = getEventEmitter();
  const subscription = emitter.addListener('onPIIRedaction', (event) => {
    callback({
      text: event.text,
      entities: JSON.parse(event.entities),
    });
  });

  return () => subscription.remove();
}

export function isReady(): boolean {
  return isInitialized;
}

/**
 * Get the current model status for the PII BERT model.
 */
export async function getModelStatus(): Promise<{
  status: 'not_ready' | 'downloading' | 'ready';
  modelId: string;
  isModelReady: boolean;
  isModelLoading?: boolean;
  /** Explicit override on the loaded session. Absent for automatic threading. */
  intraOpNumThreads?: number;
  error?: string;
}> {
  const resultJson = await LocalIntelligencePIIModule.getModelStatus();
  return JSON.parse(resultJson);
}

export const downloadModel = model.download;
export const waitForModel = model.waitForModel;
export const unloadModel = model.unload;

/** Explicitly prepare for inference. Reuse an installation and wait for the native session. */
export async function prepareModel(
  config: PIIConfig = {},
  onProgress?: (percent: number) => void,
): Promise<void> {
  if (!(await start(config, false)))
    throw new InitializationError('Unable to initialize PII');
  if (
    config.modelRoot !== undefined &&
    config.modelRoot !== currentConfig.modelRoot
  )
    throw new InitializationError(
      'Close the existing PII configuration before changing modelRoot',
    );
  const types = currentConfig.enabledTypes ?? DEFAULT_ENABLED_TYPES;
  if (!ML_REQUIRED_TYPES.some((type) => types.includes(type))) return;
  await model.prepare(config.autoDownload ?? true, onProgress);
}

export function getConfig(): PIIConfig {
  return { ...currentConfig };
}

/**
 * Cleanup function to remove event listeners and reset state.
 * Call this when unmounting or when the module is no longer needed.
 */
export function cleanup(): void {
  model.disconnect();
  isInitialized = false;
  currentConfig = {};
}
