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
  options: { provider?: Provider | 'auto'; transformers: unknown },
): Promise<VisionLanguage>;

/** Subset of Wllama 2.3.7 used by the local SmolLM2 Q4_K_M backend. */
export interface GgufRuntime {
  isModelLoaded(): boolean;
  loadModel(
    blobs: Blob[],
    options: { n_ctx: number; n_batch: number; n_threads: number },
  ): Promise<void>;
  getModelMetadata(): {
    meta: Record<string, string>;
    hparams: { nVocab: number; nLayer: number; nCtxTrain: number };
  };
  lookupToken(piece: string): Promise<number>;
  tokenize(text: string, special: boolean): Promise<number[]>;
  kvClear(): Promise<void>;
  samplingInit(config: { temp: number }): Promise<void>;
  samplingAccept(tokens: number[]): Promise<void>;
  samplingSample(): Promise<{ token: number; piece: Uint8Array }>;
  isTokenEOG(token: number): boolean;
  decode(tokens: number[], options: Record<string, never>): Promise<unknown>;
  exit(): Promise<void>;
}
/** Takes ownership of an unused Wllama instance configured with local WASM. */
export function openGgufChat(blob: Blob, runtime: GgufRuntime): Promise<Chat>;
