import type { InferenceSession, Tensor } from 'onnxruntime-web';

export type Provider = 'wasm' | 'webgpu';
export interface Options {
  provider?: Provider | 'auto';
  runtime?: Pick<
    typeof import('onnxruntime-web'),
    'InferenceSession' | 'Tensor'
  >;
}
export interface Session {
  readonly provider: Provider;
  close(): Promise<void>;
}
export interface Stream {
  signal?: AbortSignal;
  onDelta?: (text: string) => void | boolean | Promise<void | boolean>;
}
export interface Generation extends Stream {
  maxTokens?: number;
}
export interface Graph extends Session {
  readonly inputNames: readonly string[];
  Tensor: typeof Tensor;
  run(feeds: InferenceSession.FeedsType): Promise<InferenceSession.ReturnType>;
}
export function openGraph(bytes: Uint8Array, options?: Options): Promise<Graph>;
export interface Message {
  role: 'system' | 'user' | 'assistant';
  content: string;
}
export interface Completion {
  text: string;
  finishReason: 'length' | 'stop';
  promptTokens: number;
  completionTokens: number;
}
export interface Chat extends Session {
  generate(
    prompt: string | readonly Message[],
    options?: Generation,
  ): Promise<Completion>;
}
export function openChat(
  bytes: Uint8Array,
  tokenizer: unknown,
  options?: Options,
): Promise<Chat>;
export interface Passage {
  id: string;
  text: string;
  score: number;
}
export interface Citation extends Passage {
  marker: string;
}
export interface AnswerOptions extends Search, Generation {
  chat?: Chat;
  onCitation?: (citation: Citation) => void | boolean | Promise<void | boolean>;
}
export interface Search {
  limit?: number;
  minScore?: number;
}
export type Answer =
  | { status: 'no_match'; answer: null; sources: [] }
  | { status: 'ok'; answer: string; sources: Passage[]; evidence?: string };
export interface MiniLM extends Session {
  embed(text: string): Promise<Float32Array>;
  upsert(id: string, text: string): Promise<void>;
  search(query: string, options?: Search): Promise<Passage[]>;
  remove(id: string): boolean;
  clear(): void;
  answer(question: string, options?: AnswerOptions): Promise<Answer>;
}
export function openMiniLM(
  bytes: Uint8Array,
  vocabulary: string,
  options?: Options,
): Promise<MiniLM>;
export interface Transcript {
  text: string;
  words: { text: string; start: number; end: number }[];
}
export interface Transcriber extends Session {
  transcribe(samples: Float32Array, options?: Stream): Promise<Transcript>;
}
export function openTranscriber(
  bytes: Uint8Array,
  vocabulary: Record<string, number>,
  options?: Options,
): Promise<Transcriber>;
export interface Waveform {
  samples: Float32Array;
  sampleRate: 24000;
}
export interface Speech extends Session {
  synthesize(
    text: string,
    options?: { signal?: AbortSignal; speed?: number },
  ): Promise<Waveform>;
}
export function openKokoro(
  bytes: Uint8Array,
  tokenizer: unknown,
  voice: Float32Array,
  options: Options & {
    phonemize: (
      text: string,
      language: 'en-us',
    ) => string | string[] | Promise<string | string[]>;
  },
): Promise<Speech>;
export function voiceTurn(
  models: { transcriber: Transcriber; chat: Chat; speech: Speech },
  samples: Float32Array,
  options?: Generation,
): Promise<{ transcript: Transcript; reply: Completion; audio: Waveform }>;
export interface Classifier extends Session {
  classify(
    blob: Blob,
    options?: { limit?: number; signal?: AbortSignal },
  ): Promise<{ label: string; confidence: number }[]>;
}
export function openClassifier(
  bytes: Uint8Array,
  labels: string,
  options?: Options,
): Promise<Classifier>;
export interface VisionLanguage extends Session {
  ask(
    image: Blob,
    question: string,
    options?: { signal?: AbortSignal; maxTokens?: number },
  ): Promise<string>;
}
export function openVisionLanguage(
  folder: string,
  options: {
    provider?: Provider | 'auto';
    transformers: unknown;
    /** Cumulative bytes per model file. */
    onProgress?: (file: string, loaded: number) => void;
  },
): Promise<VisionLanguage>;

export interface PIIFinding {
  type: 'email' | 'card' | 'ssn' | 'ipv4' | 'phone';
  /** UTF-16 start offset, inclusive. */
  start: number;
  /** UTF-16 end offset, exclusive. */
  end: number;
}
export interface Redaction {
  text: string;
  findings: PIIFinding[];
}
/** Find potential identifiers using local patterns. Always review for misses. */
export function detectPII(text: string): PIIFinding[];
/** Mask potential identifiers with category labels. */
export function redactPII(text: string): Redaction;
/** Read a local UTF-8 document up to 64 KiB and draft redactions. */
export function reviewDocument(
  file: Blob,
): Promise<Redaction & { source: string }>;
/** Prepare numbered passages for MiniLM from manually approved text up to 131,072 UTF-16 units. */
export function documentPassages(
  reviewedText: string,
): { id: string; text: string }[];
