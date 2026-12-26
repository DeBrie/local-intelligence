import React from 'react';
import { demos } from '../demos';
import { SymbolIcon } from '../demos/ui';
import {
  View,
  Text,
  StyleSheet,
  TouchableOpacity,
  ScrollView,
} from 'react-native';
import type { NativeStackNavigationProp } from '@react-navigation/native-stack';
import type { RootStackParamList } from '../app/App';

const SettingsIcon = () => (
  <View
    style={{
      width: 24,
      height: 24,
      justifyContent: 'center',
      alignItems: 'center',
    }}
  >
    <View
      style={{
        width: 20,
        height: 20,
        borderRadius: 10,
        borderWidth: 2,
        borderColor: '#FFF',
        justifyContent: 'center',
        alignItems: 'center',
      }}
    >
      <View
        style={{
          width: 6,
          height: 6,
          borderRadius: 3,
          backgroundColor: '#FFF',
        }}
      />
    </View>
  </View>
);

type HomeScreenProps = {
  navigation: NativeStackNavigationProp<RootStackParamList, 'Home'>;
};

const features = [
  {
    name: 'CoreDemo',
    icon: 'core',
    title: 'Core',
    description: 'Device capabilities, model management and cache',
  },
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
    description: 'Classify a positive or negative review',
  },
  {
    name: 'SearchDemo',
    icon: 'search',
    title: 'Semantic Search',
    description: 'Find documents by meaning',
  },
  ...demos,
] as const;

export function HomeScreen({ navigation }: HomeScreenProps) {
  return (
    <ScrollView style={styles.container}>
      <View style={styles.header}>
        <View style={styles.headerRow}>
          <View style={styles.headerTextContainer}>
            <Text style={styles.title}>@local-intelligence</Text>
            <Text style={styles.subtitle}>On-Device AI Playground</Text>
          </View>
          <TouchableOpacity
            accessibilityRole="button"
            accessibilityLabel="Model management"
            style={styles.settingsButton}
            onPress={() => navigation.navigate('ModelManagement')}
          >
            <SettingsIcon />
          </TouchableOpacity>
        </View>
      </View>

      <View style={styles.featuresContainer}>
        {features.map((feature) => (
          <TouchableOpacity
            key={feature.name}
            accessibilityRole="button"
            style={styles.featureCard}
            onPress={() => navigation.navigate(feature.name)}
          >
            <SymbolIcon name={feature.icon} />
            <View style={styles.headerTextContainer}>
              <Text style={styles.featureTitle}>{feature.title}</Text>
              <Text style={styles.featureDescription}>
                {feature.description}
              </Text>
            </View>
            <Text style={styles.chevron}>›</Text>
          </TouchableOpacity>
        ))}
      </View>
      <View style={styles.footer}>
        <Text style={styles.footerText}>
          Models may download on first use. Inference runs on device.
        </Text>
      </View>
    </ScrollView>
  );
}

const styles = StyleSheet.create({
  container: {
    flex: 1,
    backgroundColor: '#f5f5f5',
  },
  header: {
    padding: 24,
    backgroundColor: '#1a1a2e',
  },
  title: {
    fontSize: 24,
    fontWeight: '700',
    color: '#ffffff',
    marginBottom: 4,
  },
  subtitle: {
    fontSize: 16,
    color: '#a0a0a0',
  },
  featuresContainer: {
    padding: 16,
  },
  featureCard: {
    flexDirection: 'row',
    alignItems: 'center',
    gap: 12,
    backgroundColor: '#ffffff',
    borderRadius: 12,
    padding: 16,
    marginBottom: 12,
    shadowColor: '#000',
    shadowOffset: { width: 0, height: 2 },
    shadowOpacity: 0.1,
    shadowRadius: 4,
    elevation: 3,
  },
  chevron: { fontSize: 26, color: '#80859b' },
  featureTitle: {
    marginBottom: 4,
    fontSize: 18,
    fontWeight: '600',
    color: '#1a1a2e',
  },
  featureDescription: {
    fontSize: 14,
    color: '#666666',
  },
  footer: {
    padding: 24,
    alignItems: 'center',
  },
  footerText: {
    fontSize: 12,
    color: '#999999',
  },
  headerRow: {
    flexDirection: 'row',
    justifyContent: 'space-between',
    alignItems: 'center',
  },
  headerTextContainer: {
    flex: 1,
  },
  settingsButton: {
    padding: 8,
  },
});
