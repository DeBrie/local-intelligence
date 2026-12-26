import {
  ChatDemo,
  SpeechDemo,
  TranslationDemo,
  OcrDemo,
  TranscriptionDemo,
  VisionDemo,
  RagDemo,
  VectorDemo,
} from './screens';

export const demos = [
  {
    name: 'ChatDemo',
    title: 'Chat',
    icon: 'chat',
    description: 'Stream a reply with SmolLM2',
    component: ChatDemo,
  },
  {
    name: 'TranslationDemo',
    title: 'Translation',
    icon: 'translation',
    description: 'Translate English into Spanish',
    component: TranslationDemo,
  },
  {
    name: 'SpeechDemo',
    title: 'Speech',
    icon: 'speech',
    description: 'Read text aloud with an offline voice',
    component: SpeechDemo,
  },
  {
    name: 'TranscriptionDemo',
    title: 'Transcription',
    icon: 'transcription',
    description: 'Transcribe a WAV file with word timings',
    component: TranscriptionDemo,
  },
  {
    name: 'OcrDemo',
    title: 'OCR',
    icon: 'ocr',
    description: 'Extract lines of text from a ticket',
    component: OcrDemo,
  },
  {
    name: 'VisionDemo',
    title: 'Vision',
    icon: 'vision',
    description: 'Classify a photo and locate objects',
    component: VisionDemo,
  },
  {
    name: 'VectorDemo',
    title: 'Vector Store',
    icon: 'vectors',
    description: 'Rank trips by cosine similarity',
    component: VectorDemo,
  },
  {
    name: 'RagDemo',
    title: 'RAG',
    icon: 'rag',
    description: 'Find answers in a local travel guide',
    component: RagDemo,
  },
] as const;
