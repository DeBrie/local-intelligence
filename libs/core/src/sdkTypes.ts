export interface Device {
  platform: string;
  architecture: string;
  cpuThreads: number;
  simd: boolean;
  gguf?: boolean;
  ggufMetal?: boolean;
  ggufVulkan?: boolean;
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

/** Contract preserves explicitly labeled business dates for local review. */
export type PiiProtection = 'standard' | 'enhanced' | 'contract';

export interface Entity {
  /** Present for rule-augmented scans. Rule confidence is not a probability. */
  source?: 'model' | 'rule' | 'mixed';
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
  rerankScore?: number;
}

export interface RetrievalEvidence {
  minRerankScore: number;
  bestRerankScore: number | null;
  reason:
    | 'accepted'
    | 'no_candidates'
    | 'below_threshold'
    | 'context_too_small';
}

export type Answer = {
  evidence?: RetrievalEvidence;
  /** Present on strict answers, independently of any neural score cutoff. */
  grounding?: {
    reason:
      | 'supported'
      | 'insufficient_evidence'
      | 'masked'
      | 'context_too_small';
  };
} & (
  | { status: 'ok'; answer: string; sources: Passage[] }
  | { status: 'no_match'; answer: null; sources: [] }
);

export type OnnxProvider = 'cpu' | 'coreml' | 'nnapi' | 'cuda' | 'directml';
export type Acceleration = 'auto' | OnnxProvider;
export type GgufAcceleration = 'cpu' | 'auto' | 'metal' | 'vulkan';
export type ProviderBenchmark = {
  recommended: OnnxProvider;
  results: ({ provider: OnnxProvider } & (
    | { status: 'failed' }
    | {
        status: 'ok';
        loadMs: number;
        medianMs: number;
        cosine: number;
        kernels: Record<string, number>;
      }
  ))[];
};
type HybridIndex = {
  modelPath: string;
  rerank?: boolean;
  rerankerPath?: never;
  minRerankScore?: never;
};
export type HybridSearch =
  | HybridIndex
  | {
      modelPath: string;
      rerank?: true;
      /** Local cross-encoder directory used only when querying. */
      rerankerPath: string;
      /** Keep only complete passages passing this raw cross-encoder logit. */
      minRerankScore?: number;
    };
export type ChatTemplate =
  | 'chatml'
  | 'llama2'
  | 'llama3'
  | 'gemma'
  | 'phi3'
  | 'mistral-v1'
  | 'mistral-v3'
  | 'mistral-v3-tekken'
  | 'mistral-v7'
  | 'mistral-v7-tekken';

export interface ObjectSchema {
  type: 'object';
  description?: string;
  properties: Record<string, OutputSchema>;
  required?: readonly string[];
  additionalProperties?: false;
}
export type OutputSchema =
  | ObjectSchema
  | { type: 'array'; items: OutputSchema; description?: string }
  | {
      type: 'string';
      minLength?: number;
      maxLength?: number;
      enum?: readonly string[];
      description?: string;
    }
  | {
      type: 'integer' | 'number' | 'boolean' | 'null';
      enum?: readonly (number | boolean | null)[];
      description?: string;
    };
export type ToolDefinition = {
  name: string;
  description?: string;
  parameters: ObjectSchema;
};
export interface ToolRouting {
  /** Local MiniLM encoder directory. */
  modelPath: string;
  /** Minimum cosine similarity, defaults to 0.45. */
  minSimilarity?: number;
  /** Minimum lead over the next tool, defaults to 0.05. Ties abstain. */
  minMargin?: number;
}
export type ToolCall = { name: string; arguments: Record<string, unknown> };

type OnnxOptions = {
  /** CPU by default. Auto tries supported providers, then CPU on session startup failure. */
  acceleration?: Acceleration;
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
  OnnxOptions & { hybrid?: HybridSearch } & Search & {
    question: string;
    maxContextChars?: number;
  };
export type ModelLocation =
  | { modelPath: string; modelRoot?: never }
  | { modelRoot: string; modelPath?: never };
type Generate = OnnxOptions & ModelLocation & { maxTokens?: number };

type ChatGeneration = Generate & {
  chatTemplate?: ChatTemplate;
  ggufAcceleration?: GgufAcceleration;
};
type DocumentFile = { filePath: string; pdfOcr?: 'auto' | 'always' } & (
  | {
      redactPII: true;
      piiProtection?: PiiProtection;
      modelRoot: string;
      redactTerms?: readonly string[];
    }
  | {
      redactPII: false;
      piiProtection?: never;
      modelRoot?: string;
      redactTerms?: never;
    }
);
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
  | { op: 'model.prepare'; profile: string; mode: 'plan' }
  | {
      op: 'model.prepare';
      profile: string;
      mode: 'verify' | 'download';
      modelRoot: string;
    }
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
  | ({ op: 'sentiment' } & Inference)
  | ({
      op: 'pii' | 'pii.redact';
      piiProtection?: PiiProtection;
      redactTerms?: readonly string[];
    } & Inference)
  | ({ op: 'chat'; prompt: string } & ChatGeneration)
  | ({
      op: 'chat.structured';
      prompt: string;
      schema: ObjectSchema;
    } & ChatGeneration)
  | ({
      op: 'chat.tools';
      prompt: string;
      tools: readonly ToolDefinition[];
    } & (
      | (ChatGeneration & { toolChoice?: string; toolRouting?: never })
      | (Partial<ChatGeneration> & {
          toolChoice?: 'auto';
          toolRouting: ToolRouting;
        })
    ))
  | { op: 'gguf.probe'; modelPath: string; ggufAcceleration?: GgufAcceleration }
  | {
      op: 'acceleration.benchmark';
      modelPath: string;
      workload: 'embed' | 'vision.classify';
      scratchPath: string;
      intraOpNumThreads?: number;
    }
  | { op: 'acceleration.providers' }
  | ({ op: 'acceleration.probe'; modelPath: string } & OnnxOptions)
  | ({ op: 'document.extract' } & DocumentFile & OnnxOptions)
  | ({
      op: 'document.ingest';
      id: string;
      chunkSize?: number;
      hybrid?: HybridIndex;
    } & Database &
      OnnxOptions &
      (
        | (DocumentFile & { reviewedPages?: never })
        | {
            reviewedPages: string[];
            filePath?: never;
            redactPII?: never;
            piiProtection?: never;
            redactTerms?: never;
            pdfOcr?: never;
            modelRoot?: never;
          }
      ))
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
      hybrid?: HybridIndex;
    } & Database &
      OnnxOptions)
  | ({ op: 'rag.remove'; id: string } & Database)
  | ({ op: 'rag.retrieve' } & Question)
  | ({ op: 'rag.answer'; answerMode?: 'strict' } & Question &
      Partial<ChatGeneration>);

export interface Responses
  extends Record<`model.${ModelAction}`, ManagedModel> {
  'model.list': ModelInfoEntry[];
  'model.prepare': ModelInfoEntry[] | ManagedModel[];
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
  'pii.redact': { redactedText: string; redactions: number };
  chat: string;
  'chat.structured': Record<string, unknown>;
  'chat.tools': ToolCall | null;
  'gguf.probe': {
    provider: 'cpu' | 'metal' | 'vulkan';
    offloadedLayers: number;
    fallbackReason?:
      | 'metal-unavailable'
      | 'metal-load-failed'
      | 'vulkan-unavailable'
      | 'vulkan-load-failed';
  };
  'acceleration.benchmark': ProviderBenchmark;
  'acceleration.providers': OnnxProvider[];
  'acceleration.probe': { provider: OnnxProvider };
  'document.extract': { pages: string[]; redactions: number };
  'document.ingest': {
    id: string;
    pages: number;
    chunks: number;
    redactions: number;
  };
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
