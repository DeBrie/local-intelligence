import React, { useCallback, useState } from 'react';
import { Pressable, Text, View } from 'react-native';
import { useFocusEffect, useNavigation } from '@react-navigation/native';
import type { NativeStackNavigationProp } from '@react-navigation/native-stack';
import {
  cancelDownload,
  getModelStatus,
  initialize,
  models,
  type ModelInfoEntry,
} from '@local-intelligence/core';
import * as pii from '@local-intelligence/pii';
import * as sentiment from '@local-intelligence/sentiment';
import type { RootStackParamList } from '../app/App';
import { Panel, s, useDemo } from '../demos/ui';

type Operation = 'pii' | 'sentiment';

// Keep model management and the inference screens on the same configuration.
export function prepareBert(
  op: Operation,
  autoDownload: boolean,
  progress?: (percent: number) => void,
) {
  return op === 'pii'
    ? pii.prepareModel(
        {
          autoDownload,
          enabledTypes: [...pii.DEFAULT_ENABLED_TYPES, 'address'],
          minConfidence: 0.7,
        },
        progress,
      )
    : sentiment.prepareModel({ autoDownload, minConfidence: 0.7 }, progress);
}

export function useBertDemo<T>(op: Operation) {
  const job = useDemo<T>();
  const [entry, setEntry] = useState<ModelInfoEntry>();
  const [available, setAvailable] = useState(false);
  const [progress, setProgress] = useState<number>();
  const [error, setError] = useState('');
  const navigation =
    useNavigation<NativeStackNavigationProp<RootStackParamList>>();

  useFocusEffect(
    useCallback(() => {
      let current = true;
      async function check() {
        await initialize();
        const model = (await models('list')).find(
          (m) => m.operation === op && m.isDefault,
        );
        if (!model) throw new Error('Model missing from SDK catalog');
        const status = await getModelStatus(model.id);
        if (!current) return;
        setEntry(model);
        setAvailable(status.state === 'ready');
        setError(status.state === 'error' ? status.message : '');
      }
      void check().catch((e) => {
        if (current) setError(e instanceof Error ? e.message : String(e));
      });
      return () => {
        current = false;
      };
    }, [op]),
  );

  function run(infer: () => Promise<T>) {
    return job.run(async (signal) => {
      setError('');
      try {
        await prepareBert(op, true, (value) => {
          if (!signal.aborted) setProgress(value);
        });
      } finally {
        if (!signal.aborted) setProgress(undefined);
      }
      if (signal.aborted) throw new Error('Cancelled');
      setAvailable(true);
      return infer();
    });
  }

  return {
    ...job,
    run,
    error: job.error || error,
    name:
      entry?.name ?? (op === 'pii' ? 'PII Redaction' : 'Sentiment Analysis'),
    detail: available
      ? 'Available offline'
      : entry
        ? (entry.sizeBytes / 1e6).toFixed(1) + ' MB on first use'
        : 'On-device inference',
    controls: (
      <View style={s.chips}>
        {progress !== undefined && entry ? (
          <Chip
            label={'Cancel download · ' + Math.round(progress) + '%'}
            run={() => {
              void cancelDownload(entry.id).catch((e) => setError(String(e)));
            }}
          />
        ) : (
          <Chip
            label="Manage models"
            disabled={job.busy}
            run={() => navigation.navigate('ModelManagement')}
          />
        )}
      </View>
    ),
  };
}

export function Chip({
  label,
  run,
  disabled,
}: {
  label: string;
  run: () => void;
  disabled?: boolean;
}) {
  return (
    <Pressable
      accessibilityRole="button"
      disabled={disabled}
      onPress={run}
      style={({ pressed }) => [s.chip, (pressed || disabled) && s.dim]}
    >
      <Text style={s.link}>{label}</Text>
    </Pressable>
  );
}

export function Statistics({ op, busy }: { op: Operation; busy: boolean }) {
  const stats = useDemo<string[]>();
  const feature = op === 'pii' ? pii : sentiment;
  if (!feature.isReady()) return null;
  const disabled = busy || stats.busy;
  return (
    <Panel title="Statistics">
      <View style={s.chips}>
        <Chip
          label="Get stats"
          disabled={disabled}
          run={() =>
            stats.run(async () => {
              const value = await feature.getStats();
              const rows =
                'totalScanned' in value
                  ? [
                      value.totalScanned +
                        ' scanned · ' +
                        value.totalRedacted +
                        ' matches',
                      ...Object.entries(value.byType).map(
                        ([type, count]) => type + ' · ' + count,
                      ),
                    ]
                  : [
                      value.totalAnalyzed +
                        ' analyzed · ' +
                        Math.round(value.averageConfidence * 100) +
                        '% average confidence',
                      ...Object.entries(value.byLabel).map(
                        ([label, count]) => label + ' · ' + count,
                      ),
                    ];
              return [
                ...rows,
                value.averageProcessingTimeMs.toFixed(1) + ' ms average',
              ];
            })
          }
        />
        <Chip
          label="Reset stats"
          disabled={disabled}
          run={() =>
            stats.run(async () => {
              await feature.resetStats();
              return ['Statistics reset'];
            })
          }
        />
        {op === 'sentiment' && (
          <Chip
            label="Clear results cache"
            disabled={disabled}
            run={() =>
              stats.run(async () => {
                await sentiment.clearCache();
                return ['Results cache cleared'];
              })
            }
          />
        )}
      </View>
      {stats.result?.map((row) => (
        <Text style={s.note} key={row}>
          {row}
        </Text>
      ))}
      {!!stats.error && (
        <Text accessibilityRole="alert" style={s.error}>
          {stats.error}
        </Text>
      )}
    </Panel>
  );
}
