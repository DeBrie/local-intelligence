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

/** Contract keeps agreement dates. Business also keeps selected schedules and currency terms. */
export type PiiProtection = 'standard' | 'enhanced' | 'contract' | 'business';

export interface Entity {
  /** Present for rule-augmented scans. Rule confidence is not a probability. */
  source?: 'model' | 'rule' | 'mixed';
  type: string;
  startIndex: number;
  endIndex: number;
  confidence: number;
}

/** Key material belongs in platform secure storage. Do not log requests. */
export interface EncryptedDatabase {
  encryptedPath: string;
  /** 32 cryptographically random bytes encoded as 64 hexadecimal digits. */
  keyHex: string;
  /** SQLite page budget in MiB, from 1 to 256. Defaults to 64. */
  maxSizeMiB?: number;
}

export type DatabasePath = string | EncryptedDatabase;

export interface Database {
  databasePath: DatabasePath;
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
  /** Search highlight only. UTF-16 offsets refer to this passage's text. */
  review?: {
    quote: string;
    startIndex: number;
    endIndex: number;
    score: number;
    /** Optional first-hit ranking hint. Neither field verifies the answer. */
    supportScore?: number;
    recommended?: boolean;
    /** Candidate inside the quote, with passage-relative UTF-16 offsets. */
    span?: {
      text: string;
      startIndex: number;
      endIndex: number;
      /** Raw logit difference over the no-answer position. */
      margin: number;
    };
  };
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

export type AnswerModeOptions =
  | { answerMode?: 'strict'; questionAliases?: never }
  | {
      /** Only emit matching source quotes. Never call the configured generator. */
      answerMode: 'strict';
      /** Whole-question templates using one {subject} from the supplied list. */
      questionAliases?: readonly {
        subjects: readonly string[];
        patterns: readonly string[];
        canonical: string;
      }[];
    };

export type Answer = {
  evidence?: RetrievalEvidence;
  /** Present on strict answers, independently of any neural score cutoff. */
  grounding?: {
    /** Canonical question when an application alias matched. */
    matchedQuestion?: string;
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

export type OnnxProvider =
  | 'cpu'
  | 'coreml'
  | 'nnapi'
  | 'cuda'
  | 'directml'
  | 'qnn';
export type Acceleration = 'auto' | 'measured' | OnnxProvider;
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
  /** Application-provided example requests, grouped by exact tool name. */
  examples?: Readonly<Record<string, readonly string[]>>;
  /** Requests to decline, including easily confused unsupported intents. */
  negativeExamples?: readonly string[];
  /** Minimum cosine similarity, defaults to 0.45. */
  minSimilarity?: number;
  /** Minimum lead over the next tool, defaults to 0.05. Ties abstain. */
  minMargin?: number;
}
export type ToolCall = { name: string; arguments: Record<string, unknown> };

export type OnnxOptions = {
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

type AdapterOptions = {
  adapterPath?: string;
  adapterScale?: number;
};
type ChatGeneration = Generate &
  AdapterOptions & {
    chatTemplate?: ChatTemplate;
    ggufAcceleration?: GgufAcceleration;
  };
/** Local private-span model used in addition to BERT. High recall can obscure more public text. */
type EntityOptions =
  | { piiEntityModelPath: string; piiEntityMode?: 'balanced' | 'highRecall' }
  | { piiEntityModelPath?: never; piiEntityMode?: never };
type DocumentFile = { filePath: string; pdfOcr?: 'auto' | 'always' } & (
  | (EntityOptions & {
      redactPII: true;
      piiProtection?: PiiProtection;
      modelRoot: string;
      redactTerms?: readonly string[];
      redactFields?: readonly string[];
    })
  | {
      redactPII: false;
      piiProtection?: never;
      piiEntityModelPath?: never;
      piiEntityMode?: never;
      modelRoot?: string;
      redactTerms?: never;
      redactFields?: never;
    }
);
type DocumentSource =
  | (DocumentFile & { reviewedPages?: never })
  | {
      reviewedPages: readonly string[];
      filePath?: never;
      redactPII?: never;
      piiProtection?: never;
      piiEntityModelPath?: never;
      piiEntityMode?: never;
      redactTerms?: never;
      redactFields?: never;
      pdfOcr?: never;
      modelRoot?: never;
    };
export type FieldCitation = {
  page: number;
  quote: string;
  startIndex: number;
  endIndex: number;
};
export type DocumentField = { label: string } & (
  | { status: 'found'; value: string; citations: [FieldCitation] }
  | {
      status: 'ambiguous';
      value: null;
      citations: [FieldCitation, FieldCitation];
    }
  | { status: 'missing' | 'redacted'; value: null; citations: [] }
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
  format: 'onnx' | 'tflite' | 'gguf';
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
  /** Single-file GGUF inference path inside the managed directory. */
  modelPath?: string;
  state: 'missing' | 'incomplete' | 'corrupt' | 'ready';
  loaded: boolean;
  verified: boolean;
}

export type Request =
  | { op: 'model.list' }
  | ({
      op: 'model.huggingface';
      repoId: string;
      maxDownloadBytes?: number;
    } & (
      | { mode: 'plan'; revision?: string; files?: readonly string[] }
      | {
          mode: 'download';
          revision?: string;
          modelRoot: string;
          files: readonly string[];
        }
      | {
          mode: 'verify';
          revision: string;
          modelRoot: string;
          files: readonly string[];
        }
    ))
  | { op: 'model.compatibility'; modelId?: string; maxDownloadBytes?: number }
  | ({
      op: 'vision.chat';
      modelPath: string;
      projectorPath: string;
      imagePath: string;
      prompt: string;
      maxTokens?: number;
      ggufAcceleration?: GgufAcceleration;
    } & AdapterOptions)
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
  | ({ op: 'vision.embed' } & ModelLocation &
      OnnxOptions &
      (
        | { imagePath: string; text?: never }
        | { text: string; imagePath?: never }
      ))
  | ({
      op: 'vision.segment';
      modelPath: string;
      imagePath: string;
    } & OnnxOptions)
  | ({ op: 'vision.classify' | 'vision.detect'; limit?: number } & ImageInput)
  | ({ op: 'ocr'; includeTables?: boolean } & ImageInput)
  | ({
      op: 'speech';
      text: string;
      outputPath: string;
      /** Kokoro only. MMS-TTS English weights are for non-commercial evaluation. */
      voice?: KokoroVoice;
    } & AudioInput)
  | ({
      op: 'audio.diarize';
      audioPath: string;
      modelPath: string;
      maxSpeakers?: number;
      minSimilarity?: number;
    } & OnnxOptions)
  | ({
      op: 'transcribe';
      audioPath: string;
      windowSeconds?: number;
    } & AudioInput)
  | ({
      op: 'voice.turn';
      modelRoot: string;
      modelPath?: never;
      outputPath: string;
      voice?: KokoroVoice;
      maxTokens?: number;
      language?: string;
    } & OnnxOptions &
      (
        | { audioPath: string; windowSeconds?: number; transcript?: never }
        | { transcript: string; audioPath?: never; windowSeconds?: never }
      ))
  | { op: 'device' | 'unload' }
  | { op: 'tokenize'; vocabPath: string; text: string; maxLength?: number }
  | ({ op: 'sentiment' } & Inference)
  | ({
      op: 'pii' | 'pii.redact';
      piiProtection?: PiiProtection;
      redactTerms?: readonly string[];
      redactFields?: readonly string[];
    } & EntityOptions &
      Inference)
  | ({ op: 'chat'; prompt: string } & ChatGeneration)
  | ({ op: 'chat.completion' } & Generate &
      (
        | { prompt: string; messages?: never }
        | {
            prompt?: never;
            messages: readonly {
              role: 'system' | 'developer' | 'user' | 'assistant';
              content: string;
            }[];
          }
      ))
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
  | ({
      op: 'gguf.speculative';
      modelPath: string;
      modelRoot?: never;
      acceleration?: never;
      intraOpNumThreads?: never;
      promptCacheKey?: never;
      prompt: string;
      /** Maximum output tokens (1–4096, default 128). */
      maxTokens?: number;
      /** Maximum draft tokens per round (1–8, default 4). */
      draftTokens?: number;
      chatTemplate?: ChatTemplate;
      ggufAcceleration?: GgufAcceleration;
    } & AdapterOptions)
  | ({ op: 'document.extract' } & DocumentFile & OnnxOptions)
  | ({ op: 'document.fields'; fields: readonly string[] } & DocumentSource &
      OnnxOptions)
  | ({
      op: 'document.ingest';
      id: string;
      chunkSize?: number;
      hybrid?: HybridIndex;
    } & Database &
      OnnxOptions &
      DocumentSource)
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
  | {
      op: 'rag.backup' | 'vector.backup';
      databasePath: DatabasePath;
      destination: EncryptedDatabase;
    }
  | ({ op: 'rag.stats' | 'rag.clear' } & Database)
  | ({ op: 'rag.remove'; id: string } & Database)
  | ({ op: 'rag.retrieve' } & Question &
      (
        | { reviewSentences?: never; reviewModelPath?: never }
        | {
            reviewSentences: true;
            /** Optional local SQuAD 2 reader for the first search result. */
            reviewModelPath?: string;
            hybrid: Extract<HybridSearch, { rerankerPath: string }>;
          }
      ))
  | ({
      op: 'rag.answer';
      reviewSentences?: never;
      reviewModelPath?: never;
    } & AnswerModeOptions &
      Question &
      Partial<ChatGeneration>);

export interface Responses
  extends Record<`model.${ModelAction}`, ManagedModel> {
  'model.list': ModelInfoEntry[];
  'model.huggingface': {
    repoId: string;
    revision: string;
    sizeBytes: number;
    files: {
      file: string;
      localName: string;
      sizeBytes: number;
      digest: string;
    }[];
  } & (
    | { verified: false }
    | { verified: true; path: string; modelPath: string }
  );
  'vision.chat': string;
  'model.compatibility': {
    device: Device;
    memoryMiB: number | null;
    recommendedChat: string | null;
    backends: {
      onnx: string[];
      gguf: string[];
      visionChat: boolean;
      lora: boolean;
    };
    models: (ModelInfoEntry & {
      compatible: boolean;
      reason:
        | 'android-tflite-only'
        | 'engine-not-built'
        | 'runtime-unavailable'
        | 'download-budget'
        | null;
    })[];
  };
  'model.prepare': ModelInfoEntry[] | ManagedModel[];
  'model.verifyCache': boolean;
  embed: number[];
  translate: string;
  /** Unit-length 512-dimensional CLIP vector for an image or text query. */
  'vision.embed': number[];
  'vision.segment': {
    width: number;
    height: number;
    labels: string[];
    mask: number[];
  };
  'vision.classify': ImageLabel[];
  'vision.detect': DetectedObject[];
  ocr: { text: string; lines: TextLine[]; tables?: { rows: number[][] }[] };
  speech: { outputPath: string; sampleRate: number; duration: number };
  'audio.diarize': Array<{
    start: number;
    end: number;
    speaker: number | null;
  }>;
  transcribe: { text: string; segments: TranscriptSegment[] };
  'voice.turn': {
    transcript: Responses['transcribe'];
    reply: string;
    audio: Responses['speech'];
  };
  device: Device;
  unload: boolean;
  tokenize: Tokens;
  sentiment: Sentiment;
  pii: Entity[];
  'pii.redact': { redactedText: string; redactions: number };
  chat: string;
  'chat.completion': {
    text: string;
    finishReason: 'stop' | 'length';
    usage: {
      prompt_tokens: number;
      completion_tokens: number;
      total_tokens: number;
    };
  };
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
  'gguf.speculative': {
    text: string;
    generated: number;
    proposed: number;
    accepted: number;
    rounds: number;
  };
  'acceleration.benchmark': ProviderBenchmark;
  'acceleration.providers': OnnxProvider[];
  'acceleration.probe': { provider: OnnxProvider };
  'document.extract': { pages: string[]; redactions: number };
  'document.fields': { fields: DocumentField[]; redactions: number };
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
  'rag.stats': { documents: number; chunks: number; tableName: string };
  'rag.clear': null;
  'rag.backup': null;
  'vector.backup': null;
  'rag.retrieve': Passage[];
  'rag.answer': Answer;
}
