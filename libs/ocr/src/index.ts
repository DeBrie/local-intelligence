import {
  executeLocal,
  initialize,
  prepareDefaultModel,
} from '@local-intelligence/core';
import { TurboModuleRegistry, type TurboModule } from 'react-native';

export interface TextLine {
  text: string;
  /** Normalized coordinates with the origin at top left. */
  bounds: { x: number; y: number; width: number; height: number };
}

export interface OcrResult {
  text: string;
  lines: TextLine[];
  /** Candidate grids of zero-based line indices, in reading order. */
  tables?: { rows: number[][] }[];
}

interface Ocr extends TurboModule {
  extractText(path: string): Promise<OcrResult>;
}

/** Recognize text in a local image or a rasterized document page. */
export async function extractText(
  imagePath: string,
  {
    provider = 'sdk',
    includeTables = false,
  }: {
    provider?: 'sdk' | 'platform';
    includeTables?: boolean;
  } = {},
): Promise<OcrResult> {
  if (!imagePath.startsWith('/'))
    throw new TypeError('Expected an absolute local image path');
  if (provider === 'sdk')
    return executeLocal({
      op: 'ocr',
      imagePath,
      ...(includeTables && { includeTables }),
      modelPath: await prepareDefaultModel('ocr'),
    });
  if (includeTables)
    throw new TypeError('Table detection requires the SDK provider');
  await initialize();
  return TurboModuleRegistry.getEnforcing<Ocr>(
    'LocalIntelligenceOcr',
  ).extractText(imagePath);
}
