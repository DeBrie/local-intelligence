import React, { useCallback, useEffect, useRef, useState } from 'react';
import {
  Alert,
  Platform,
  Pressable,
  RefreshControl,
  ScrollView,
  Text,
  View,
} from 'react-native';
import {
  cancelDownload,
  deleteModel,
  downloadModel,
  executeLocal,
  getCacheSize,
  getModelStatus,
  initialize,
  models,
  verifyCachedModel,
  type ModelInfoEntry,
  type ModelStatus,
} from '@local-intelligence/core';
import { prepareBert } from './bert';
import * as pii from '@local-intelligence/pii';
import * as sentiment from '@local-intelligence/sentiment';
import { initialize as search } from '@local-intelligence/semantic-search';
import { s } from '../demos/ui';

const features: Record<string, string> = {
  pii: 'PII redaction',
  sentiment: 'Sentiment analysis',
  'semantic-search': 'Semantic search',
  chat: 'Chat',
  ocr: 'Text recognition',
  speech: 'Speech synthesis',
  transcribe: 'Transcription',
  translate: 'Translation',
  'vision.classify': 'Image classification',
  'vision.detect': 'Object detection',
};
const prepare: Record<string, (() => Promise<void>) | undefined> = {
  pii: () => prepareBert('pii', false),
  sentiment: () => prepareBert('sentiment', false),
  'semantic-search': async () => {
    await search({ embeddingDimensions: 384, modelId: 'minilm-l6-v2' });
  },
};
function message(e: unknown) {
  return e instanceof Error ? e.message : String(e);
}
function size(bytes: number) {
  return (bytes / 1e6).toFixed(1) + ' MB';
}

function Control({
  label,
  run,
  danger = false,
}: {
  label: string;
  run: () => void;
  danger?: boolean;
}) {
  return (
    <Pressable
      accessibilityRole="button"
      onPress={run}
      style={({ pressed }) => [s.chip, pressed && s.dim]}
    >
      <Text style={danger ? s.error : s.link}>{label}</Text>
    </Pressable>
  );
}

function PackageCard({
  entry,
  refresh,
}: {
  entry: ModelInfoEntry;
  refresh: () => void;
}) {
  const { id, name, operation } = entry;
  const [status, setStatus] = useState<ModelStatus>();
  const [loaded, setLoaded] = useState(false);
  const feature =
    operation === 'pii'
      ? pii
      : operation === 'sentiment'
        ? sentiment
        : undefined;
  const [busy, setBusy] = useState('');
  const [notice, setNotice] = useState('');
  const [error, setError] = useState('');
  const cancelled = useRef(false);
  const check = useCallback(async () => {
    try {
      const disk = await getModelStatus(id);
      setLoaded(
        !!feature &&
          disk.state === 'ready' &&
          (await feature.getModelStatus()).isModelReady,
      );
      setStatus(disk);
    } catch (e) {
      setStatus({ state: 'error', message: message(e) });
    }
  }, [feature, id]);
  useEffect(() => {
    void check();
  }, [check]);
  // Also follow an existing transfer started by another feature.
  useEffect(() => {
    if (busy || status?.state !== 'downloading') return;
    const timer = setInterval(() => void check(), 1000);
    return () => clearInterval(timer);
  }, [status?.state, busy, check]);

  async function run(
    label: string,
    work: () => Promise<unknown>,
    success: string,
  ) {
    if (busy) return;
    cancelled.current = false;
    setBusy(label);
    setError('');
    setNotice('');
    try {
      await work();
      if (!cancelled.current) setNotice(success);
    } catch (e) {
      if (!cancelled.current) setError(message(e));
    } finally {
      await check();
      setBusy('');
      refresh();
    }
  }
  function download() {
    void run(
      'Downloading',
      () =>
        downloadModel(id, ({ progress }) =>
          setStatus({ state: 'downloading', progress }),
        ),
      'Download complete',
    );
  }
  const downloading = busy === 'Downloading' || status?.state === 'downloading';
  const ready = status?.state === 'ready';
  const init = prepare[operation];
  return (
    <View style={s.card}>
      <Text style={s.label}>
        {features[operation] ?? operation}
        {!entry.isDefault ? ' · Alternative' : ''}
      </Text>
      <Text style={s.body}>{name}</Text>
      <Text style={s.note}>
        {entry.format.toUpperCase()} · {size(entry.sizeBytes)}
      </Text>
      <Text accessibilityLiveRegion="polite" style={ready ? s.score : s.note}>
        {downloading
          ? 'Downloading ' +
            (status?.state === 'downloading'
              ? Math.round(status.progress * 100) + '%'
              : '…')
          : busy ||
            (ready
              ? loaded
                ? 'Loaded · Available offline'
                : 'Available offline'
              : !status
                ? 'Checking…'
                : 'Not installed')}
      </Text>
      {!!notice && <Text style={s.note}>{notice}</Text>}
      {!!error && (
        <Text accessibilityRole="alert" style={s.error}>
          {error}
        </Text>
      )}
      {status?.state === 'error' && (
        <Text style={s.error}>{status.message}</Text>
      )}
      <View style={s.chips}>
        {downloading ? (
          <Control
            label="Cancel"
            run={async () => {
              cancelled.current = true;
              try {
                await cancelDownload(id);
                await check();
                setNotice('Cancelled');
              } catch (e) {
                setError(message(e));
              }
            }}
          />
        ) : (
          !busy &&
          status &&
          (ready ? (
            <>
              <Control
                label="Verify"
                run={() =>
                  void run(
                    'Verifying',
                    () => verifyCachedModel(id),
                    'Verified against the SDK catalog',
                  )
                }
              />
              {feature && loaded ? (
                <Control
                  label="Unload"
                  run={() =>
                    void run(
                      'Releasing',
                      feature.unloadModel,
                      'Released from memory',
                    )
                  }
                />
              ) : (
                init && (
                  <Control
                    label={feature ? 'Load' : 'Initialize'}
                    run={() =>
                      void run(
                        'Initializing',
                        init,
                        feature ? 'Loaded into memory' : 'Initialized',
                      )
                    }
                  />
                )
              )}
              <Control
                label="Re-download"
                run={() =>
                  Alert.alert('Replace download?', name, [
                    { text: 'Cancel', style: 'cancel' },
                    { text: 'Download', onPress: download },
                  ])
                }
              />
              <Control
                label="Delete"
                danger
                run={() =>
                  Alert.alert(
                    'Delete model?',
                    name + ' will need to be downloaded again before use.',
                    [
                      { text: 'Cancel', style: 'cancel' },
                      {
                        text: 'Delete',
                        style: 'destructive',
                        onPress: () =>
                          void run(
                            'Deleting',
                            () => deleteModel(id),
                            'Removed from disk',
                          ),
                      },
                    ],
                  )
                }
              />
            </>
          ) : (
            <Control label="Download" run={download} />
          ))
        )}
      </View>
    </View>
  );
}

export function ModelManagementScreen() {
  const [entries, setEntries] = useState<ModelInfoEntry[]>([]);
  const [error, setError] = useState('');
  const [used, setUsed] = useState(0);
  const [refreshing, setRefreshing] = useState(false);
  const [revision, setRevision] = useState(0);
  const [notice, setNotice] = useState('');
  const storage = useCallback(() => {
    getCacheSize()
      .then(setUsed)
      .catch((e) => setError(message(e)));
  }, []);
  const refresh = useCallback(async () => {
    setRefreshing(true);
    setError('');
    try {
      await initialize();
      const catalog = await models('list');
      setEntries(
        catalog
          .filter(
            (m) =>
              m.source === 'cdn' &&
              (m.platform === 'portable' || Platform.OS === 'android'),
          )
          .sort((a, b) => a.operation.localeCompare(b.operation)),
      );
      setRevision((n) => n + 1);
      storage();
    } catch (e) {
      setError(message(e));
    } finally {
      setRefreshing(false);
    }
  }, [storage]);
  useEffect(() => {
    void refresh();
  }, [refresh]);
  return (
    <ScrollView
      style={s.screen}
      contentContainerStyle={[s.content, { paddingBottom: 48 }]}
      refreshControl={
        <RefreshControl refreshing={refreshing} onRefresh={refresh} />
      }
    >
      <View style={s.card}>
        <Text style={s.title}>{size(used)} on this device</Text>
        <Text style={s.note}>
          Models for this device’s React Native features. Downloads stay on disk
          when idle SDK sessions are released.
        </Text>
        <View style={s.chips}>
          <Control label="Refresh" run={refresh} />
          <Control
            label="Release idle sessions"
            run={async () => {
              try {
                setNotice(
                  (await executeLocal({ op: 'unload' }))
                    ? 'Released idle SDK sessions'
                    : 'No idle SDK sessions',
                );
                setRevision((n) => n + 1);
              } catch (e) {
                setError(message(e));
              }
            }}
          />
        </View>
        {!!notice && <Text style={s.note}>{notice}</Text>}
        {!!error && (
          <Text accessibilityRole="alert" style={s.error}>
            {error}
          </Text>
        )}
      </View>
      {entries.map((entry) => (
        <PackageCard
          key={entry.id + revision}
          entry={entry}
          refresh={storage}
        />
      ))}
    </ScrollView>
  );
}
