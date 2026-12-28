import React from 'react';
import { ScrollView, Text } from 'react-native';
import { Panel, s } from './ui';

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
export const ImageSearchDemo = preview(
  'Image Search',
  new URL('../../../../assets/image-search.png', import.meta.url),
);
export const VectorDemo = preview(
  'Vector Store',
  new URL('../../../../assets/vector-store.png', import.meta.url),
);
export const RagDemo = preview(
  'RAG',
  new URL('../../../../assets/rag.png', import.meta.url),
);

export function TicketDemo() {
  return (
    <ScrollView style={s.screen} contentContainerStyle={s.content}>
      <Text style={s.note}>
        Preview of a local search. Run the Playground on iOS or Android to read
        the ticket and ask your own question.
      </Text>
      <img
        src={new URL('../../samples/ticket.png', import.meta.url).href}
        alt="Sample North Coast Rail ticket from London to Brighton"
        style={{ width: '100%', maxWidth: 450, alignSelf: 'center' }}
      />
      <Text style={s.title}>Which platform?</Text>
      <Panel title="Matching passage">
        <Text style={s.body}>
          NORTH COAST RAIL{'\n'}London to Brighton{'\n'}Departure 09:45{'\n'}
          Platform 6
        </Text>
        <Text style={s.link}>[1] ticket.png</Text>
      </Panel>
    </ScrollView>
  );
}

export const CoreDemoScreen = preview(
  'Device capabilities',
  new URL('../../../../assets/core.png', import.meta.url),
);
export const PIIDemoScreen = preview(
  'PII Redaction',
  new URL('../../../../assets/PII-redactor.png', import.meta.url),
);
export const SentimentDemoScreen = preview(
  'Sentiment Analysis',
  new URL('../../../../assets/sentiment-analysis.png', import.meta.url),
);
export const SemanticSearchDemoScreen = preview(
  'Semantic Search',
  new URL('../../../../assets/semantic-search.png', import.meta.url),
);
export const ModelManagementScreen = preview(
  'Model Management',
  new URL('../../../../assets/model-management.png', import.meta.url),
);
