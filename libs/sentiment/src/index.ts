export {
  initialize,
  analyze,
  analyzeBatch,
  getStats,
  resetStats,
  clearCache,
  onAnalysis,
  isReady,
  getConfig,
  getLabelEmoji,
  getLabelColor,
  getModelStatus,
  downloadModel,
  waitForModel,
  prepareModel,
  unloadModel,
  destroy,
  destroy as cleanup,
  SENTIMENT_MODEL_ID,
} from './LocalIntelligenceSentiment';

export { useSentiment } from './useSentiment';

export type {
  SentimentLabel,
  SentimentResult,
  BatchSentimentResult,
  SentimentConfig,
  SentimentStats,
  SentimentTrend,
} from './types';

export type { SentimentEventCallback } from './LocalIntelligenceSentiment';

export type {
  UseSentimentOptions,
  UseSentimentState,
  UseSentimentActions,
  UseSentimentReturn,
} from './useSentiment';
