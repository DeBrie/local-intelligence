export interface Device {
  platform: string;
  architecture: string;
  cpuThreads: number;
  simd: boolean;
}

export interface Tokens {
  inputIds: number[];
  attentionMask: number[];
  tokenToCharStart: number[];
  tokenToCharEnd: number[];
  tokenCount: number;
  truncated: boolean;
}

export interface Sentiment {
  label: 'positive' | 'negative' | 'neutral';
  confidence: number;
  positive: number;
  negative: number;
  truncated: boolean;
}

export interface Entity {
  type: string;
  startIndex: number;
  endIndex: number;
  confidence: number;
}

export interface Database {
  databasePath: string;
  tableName?: string;
}

export interface VectorIndex extends Database {
  modelId: string;
  embeddingDimensions: number;
  revision?: string;
  preprocessing?: string;
}

export interface Entry {
  id: string;
  embedding: number[];
  text?: string;
  metadata?: unknown;
}

export interface Match {
  id: string;
  text: string;
  similarity: number;
  metadata?: unknown;
}

export interface Passage extends Match {
  chunk: number;
}

export type Answer =
  | { status: 'ok'; answer: string; sources: Passage[] }
  | { status: 'no_match'; answer: null; sources: [] };

type OnnxOptions = {
  /** ONNX Runtime intra-op thread count (1–256). Automatic by default on mobile. */
  intraOpNumThreads?: number;
};

type Inference = OnnxOptions & {
  modelRoot: string;
  text: string;
  revision?: string;
  minConfidence?: number;
};

type Search = { limit?: number; minSimilarity?: number };
type Question = Database &
  Search & { question: string; maxContextChars?: number };
export type ModelLocation =
  | { modelPath: string; modelRoot?: never }
  | { modelRoot: string; modelPath?: never };
type Generate = OnnxOptions & ModelLocation & { maxTokens?: number };

export type Bounds = { x: number; y: number; width: number; height: number };
export type ImageLabel = { label: string; confidence: number };
export type TextLine = { text: string; bounds: Bounds };
export type DetectedObject = { labels: ImageLabel[]; bounds: Bounds };
export type TranscriptSegment = { text: string; start: number; end: number };

type ImageInput = OnnxOptions &
  ModelLocation & {
    imagePath: string;
    minConfidence?: number;
  };
type AudioInput = OnnxOptions & ModelLocation & { language?: string };

export type KokoroVoice = 'af_heart' | 'af_bella' | 'am_michael' | 'am_fenrir';

export interface ModelInfoEntry {
  id: string;
  name: string;
  operation: string;
  sizeBytes: number;
  format: 'onnx' | 'tflite';
  platform: 'portable' | 'android';
  source: 'cdn' | 'huggingface';
  isDefault: boolean;
}

export type ModelAction =
  | 'status'
  | 'download'
  | 'verify'
  | 'load'
  | 'unload'
  | 'delete';
export interface ManagedModel {
  id: string;
  path: string;
  state: 'missing' | 'incomplete' | 'corrupt' | 'ready';
  loaded: boolean;
  verified: boolean;
}

export type Request =
  | { op: 'model.list' }
  | {
      op: `model.${ModelAction}` | 'model.verifyCache';
      modelId: string;
      modelRoot: string;
    }
  | ({ op: 'embed'; text: string } & ModelLocation & OnnxOptions)
  | ({
      op: 'translate';
      text: string;
      source: string;
      target: string;
    } & Generate)
  | ({ op: 'vision.classify' | 'vision.detect'; limit?: number } & ImageInput)
  | ({ op: 'ocr' } & ImageInput)
  | ({
      op: 'speech';
      text: string;
      outputPath: string;
      /** Kokoro only. MMS-TTS English weights are for non-commercial evaluation. */
      voice?: KokoroVoice;
    } & AudioInput)
  | ({ op: 'transcribe'; audioPath: string } & AudioInput)
  | { op: 'device' | 'unload' }
  | { op: 'tokenize'; vocabPath: string; text: string; maxLength?: number }
  | ({ op: 'sentiment' | 'pii' } & Inference)
  | ({ op: 'chat'; prompt: string } & Generate)
  | ({
      op: 'vector.upsert';
      entries: Entry[];
      skipDuplicates?: boolean;
    } & VectorIndex)
  | ({ op: 'vector.get'; id: string; includeEmbedding?: boolean } & VectorIndex)
  | ({ op: 'vector.remove'; id: string } & VectorIndex)
  | ({
      op: 'vector.search';
      embedding: number[];
      includeMetadata?: boolean;
    } & VectorIndex &
      Search)
  | ({ op: 'vector.clear' | 'vector.stats' } & VectorIndex)
  | ({
      op: 'rag.index';
      id: string;
      text: string;
      metadata?: unknown;
      chunkSize?: number;
    } & Database)
  | ({ op: 'rag.remove'; id: string } & Database)
  | ({ op: 'rag.retrieve' } & Question)
  | ({ op: 'rag.answer' } & Question & Partial<Generate>);

export interface Responses
  extends Record<`model.${ModelAction}`, ManagedModel> {
  'model.list': ModelInfoEntry[];
  'model.verifyCache': boolean;
  embed: number[];
  translate: string;
  'vision.classify': ImageLabel[];
  'vision.detect': DetectedObject[];
  ocr: { text: string; lines: TextLine[] };
  speech: { outputPath: string; sampleRate: number; duration: number };
  transcribe: { text: string; segments: TranscriptSegment[] };
  device: Device;
  unload: boolean;
  tokenize: Tokens;
  sentiment: Sentiment;
  pii: Entity[];
  chat: string;
  'vector.upsert': { added: number; skipped: number };
  'vector.get':
    | (Omit<Entry, 'embedding'> & { embedding?: number[]; createdAt?: number })
    | null;
  'vector.remove': boolean;
  'vector.search': Match[];
  'vector.clear': null;
  'vector.stats': {
    totalEntries: number;
    databaseSizeBytes: number;
    tableName: string;
    embeddingDimensions: number;
  };
  'rag.index': { chunks: number };
  'rag.remove': boolean;
  'rag.retrieve': Passage[];
  'rag.answer': Answer;
}
