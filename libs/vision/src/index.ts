import {
  executeLocal,
  initialize,
  prepareDefaultModel,
  type ModelLocation,
  type OnnxOptions,
} from '@local-intelligence/core';
import { Platform, TurboModuleRegistry, type TurboModule } from 'react-native';

export interface ImageLabel {
  label: string;
  confidence: number;
}

export interface DetectedObject {
  labels: ImageLabel[];
  /** Normalized coordinates with the origin at top left. */
  bounds: { x: number; y: number; width: number; height: number };
}

interface Vision extends TurboModule {
  classifyImage(path: string): Promise<ImageLabel[]>;
  detectObjects(path: string, modelPath: string): Promise<DetectedObject[]>;
}

function validateImage(imagePath: string) {
  if (!imagePath.startsWith('/'))
    throw new TypeError('Expected an absolute local image path');
}

async function vision() {
  await initialize();
  return TurboModuleRegistry.getEnforcing<Vision>('LocalIntelligenceVision');
}

export type ImageEmbeddingOptions = ModelLocation & OnnxOptions;

function validateModel(options: ImageEmbeddingOptions) {
  if (!(options.modelPath ?? options.modelRoot)?.startsWith('/'))
    throw new TypeError('Expected an absolute local model path');
}

/** Encode an upright local JPEG or PNG as a unit-length CLIP vector. */
export async function embedImage(
  imagePath: string,
  options: ImageEmbeddingOptions,
): Promise<number[]> {
  validateImage(imagePath);
  validateModel(options);
  return executeLocal({ ...options, op: 'vision.embed', imagePath });
}

/** Encode a short search phrase in the same space as embedImage. */
export async function embedImageQuery(
  text: string,
  options: ImageEmbeddingOptions,
): Promise<number[]> {
  if (!text.trim()) throw new TypeError('Expected a non-empty image query');
  validateModel(options);
  return executeLocal({ ...options, op: 'vision.embed', text });
}

/** Classify a local image using MobileNet by default. */
export async function classifyImage(
  imagePath: string,
  { provider = 'sdk' }: { provider?: 'sdk' | 'platform' } = {},
): Promise<ImageLabel[]> {
  validateImage(imagePath);
  if (provider === 'sdk')
    return executeLocal({
      op: 'vision.classify',
      imagePath,
      modelPath: await prepareDefaultModel('vision.classify'),
    });
  return (await vision()).classifyImage(imagePath);
}

/** Supplying an existing Core ML detector selects the platform adapter. */
export async function detectObjects(
  imagePath: string,
  options: { modelPath?: string; provider?: 'sdk' | 'platform' } = {},
): Promise<DetectedObject[]> {
  validateImage(imagePath);
  const { modelPath = '', provider = modelPath ? 'platform' : 'sdk' } = options;
  if (provider === 'sdk') {
    if (modelPath && !modelPath.startsWith('/'))
      throw new TypeError('Expected an absolute local model path');
    return executeLocal({
      op: 'vision.detect',
      imagePath,
      modelPath: modelPath || (await prepareDefaultModel('vision.detect')),
    });
  }
  if (Platform.OS === 'ios' && !modelPath.startsWith('/'))
    throw new TypeError('iOS requires a local .mlmodelc detector path');
  return (await vision()).detectObjects(imagePath, modelPath);
}

/** A row-major 128×128 grid of zero-based ADE20K class IDs. */
export async function segmentImage(
  imagePath: string,
  options: OnnxOptions & { modelPath: string },
) {
  validateImage(imagePath);
  validateModel(options);
  return executeLocal({ ...options, op: 'vision.segment', imagePath });
}
