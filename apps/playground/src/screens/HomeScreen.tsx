import React from 'react';
import { Pressable, ScrollView, Text, View } from 'react-native';
import type { NativeStackNavigationProp } from '@react-navigation/native-stack';
import type { RootStackParamList } from '../app/App';
import { demos } from '../demos';
import { s, SymbolIcon } from '../demos/ui';

const features = [
  ...demos,
  {
    name: 'PIIDemo',
    icon: 'pii',
    title: 'PII Redaction',
    description: 'Detect and redact personal information',
  },
  {
    name: 'SentimentDemo',
    icon: 'sentiment',
    title: 'Sentiment Analysis',
    description: 'Classify the tone of a review',
  },
  {
    name: 'SearchDemo',
    icon: 'search',
    title: 'Semantic Search',
    description: 'Find documents by meaning',
  },
  {
    name: 'CoreDemo',
    icon: 'core',
    title: 'Device capabilities',
    description: 'Check hardware and storage',
  },
  {
    name: 'ModelManagement',
    icon: 'core',
    title: 'Model management',
    description: 'Download, verify and remove models',
  },
] as const;
type Feature = (typeof features)[number];
const groups: [string, Feature['name'][]][] = [
  ['Try a workflow', ['TicketDemo']],
  ['Language', ['ChatDemo', 'TranslationDemo', 'PIIDemo', 'SentimentDemo']],
  ['Vision', ['OcrDemo', 'VisionDemo', 'ImageSearchDemo']],
  ['Audio', ['SpeechDemo', 'TranscriptionDemo']],
  ['Knowledge', ['SearchDemo', 'VectorDemo', 'RagDemo']],
  ['Utilities', ['CoreDemo', 'ModelManagement']],
];

export function HomeScreen({
  navigation,
}: {
  navigation: NativeStackNavigationProp<RootStackParamList, 'Home'>;
}) {
  return (
    <ScrollView
      style={s.screen}
      contentContainerStyle={[s.content, { paddingBottom: 48 }]}
    >
      <View style={s.row}>
        <View style={s.grow}>
          <Text style={s.title}>On-device AI Playground</Text>
          <Text style={s.note}>
            Try RAG or Vector Store offline with no downloads.
          </Text>
        </View>
        <Pressable
          accessibilityRole="button"
          accessibilityLabel="Model management"
          style={s.chip}
          onPress={() => navigation.navigate('ModelManagement')}
        >
          <Text style={s.link}>Models</Text>
        </Pressable>
      </View>
      {groups.map(([group, names]) => (
        <View key={group} style={{ gap: 8 }}>
          <Text accessibilityRole="header" style={s.label}>
            {group}
          </Text>
          <View style={s.card}>
            {names.map((name, i) => {
              const feature = features.find((f) => f.name === name);
              if (!feature) return null;
              return (
                <Pressable
                  key={name}
                  accessibilityRole="button"
                  onPress={() => navigation.navigate(name)}
                  style={({ pressed }) => [
                    s.row,
                    i > 0 && s.line,
                    pressed && s.dim,
                  ]}
                >
                  <SymbolIcon name={feature.icon} />
                  <View style={s.grow}>
                    <Text style={s.body}>{feature.title}</Text>
                    <Text style={s.note}>{feature.description}</Text>
                  </View>
                  <Text style={s.title}>›</Text>
                </Pressable>
              );
            })}
          </View>
        </View>
      ))}
      <Text style={s.note}>
        Some demos download models on first use. Your inputs stay on the device.
      </Text>
    </ScrollView>
  );
}
