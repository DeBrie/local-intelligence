import React from 'react';
import { ScrollView, Text } from 'react-native';
import { s } from './ui';

// Vite serves previews. Only the iOS and Android entry points load the native engines.
function preview(name: string, url: URL) {
  return function Preview() {
    return (
      <ScrollView contentContainerStyle={s.content}>
        <Text style={s.body}>
          Android preview · Run the Playground on iOS or Android to try {name}{' '}
          on your device.
        </Text>
        <img
          src={url.href}
          alt={name + ' result from the Android Playground'}
          style={{ width: '100%', maxWidth: 360, alignSelf: 'center' }}
        />
      </ScrollView>
    );
  };
}
export const ChatDemo = preview(
  'Chat',
  new URL('../../../../assets/chat.png', import.meta.url),
);
export const TranslationDemo = preview(
  'Translation',
  new URL('../../../../assets/translation.png', import.meta.url),
);
export const SpeechDemo = preview(
  'Speech',
  new URL('../../../../assets/speech.png', import.meta.url),
);
export const TranscriptionDemo = preview(
  'Transcription',
  new URL('../../../../assets/transcription.png', import.meta.url),
);
export const OcrDemo = preview(
  'OCR',
  new URL('../../../../assets/ocr.png', import.meta.url),
);
export const VisionDemo = preview(
  'Vision',
  new URL('../../../../assets/vision.png', import.meta.url),
);
export const VectorDemo = preview(
  'Vector Store',
  new URL('../../../../assets/vector-store.png', import.meta.url),
);
export const RagDemo = preview(
  'RAG',
  new URL('../../../../assets/rag.png', import.meta.url),
);
