export type SentimentLabel = 'positive' | 'negative' | 'neutral';

export interface SentimentResult {
  text: string;
  label: SentimentLabel;
  confidence: number;
  scores: {
    positive: number;
    negative: number;
    neutral: number;
  };
  processingTimeMs: number;
}

export interface BatchSentimentResult {
  results: SentimentResult[];
  totalProcessingTimeMs: number;
  averageConfidence: number;
}

export interface SentimentConfig {
  /** App-owned shared SDK model directory. Defaults to the React Native cache. */
  modelRoot?: string;
  /** ONNX Runtime intra-op threads (1–256). Omit to use automatic threading. */
  intraOpNumThreads?: number;
  /** Download missing weights during initialize(). Defaults to false. */
  autoDownload?: boolean;
  minConfidence?: number;
  defaultLabel?: SentimentLabel;
  enableCaching?: boolean;
  maxCacheSize?: number;
}

export interface SentimentStats {
  totalAnalyzed: number;
  byLabel: Record<SentimentLabel, number>;
  averageConfidence: number;
  averageProcessingTimeMs: number;
}

export interface SentimentTrend {
  label: SentimentLabel;
  count: number;
  percentage: number;
  averageConfidence: number;
}
