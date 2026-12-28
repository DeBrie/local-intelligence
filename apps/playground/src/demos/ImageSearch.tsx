import React, { useContext, useEffect, useRef, useState } from 'react';
import {
  Alert,
  Image,
  Pressable,
  StyleSheet,
  Text,
  TextInput,
  View,
} from 'react-native';
import { launchImageLibrary } from 'react-native-image-picker';
import { models, type ManagedModel } from '@local-intelligence/core';
import { embedImage, embedImageQuery } from '@local-intelligence/vision';
import {
  VectorStore,
  type VectorMatch,
} from '@local-intelligence/vector-store';
import { Action, Demo, ModelRoot, Samples, s, useDemo } from './ui';

const samples = [
  ['retriever.jpg', 'Golden retriever'],
  ['coffee.png', 'Coffee'],
  ['rocket.jpg', 'Rocket launch'],
  ['chelsea.png', 'Tabby cat'],
  ['astronaut.png', 'Astronaut'],
  ['hubble_deep_field.jpg', 'Galaxies'],
];
const suggestions = [
  ['Pets', 'A pet with fur'],
  ['Space', 'A rocket taking off'],
  ['Coffee', 'A hot drink'],
];
type Photo = { path: string; label: string };
type Result = { status?: string; matches?: VectorMatch[] };
const model = 'vision.embed';

async function pickPhotos(selectionLimit: number) {
  const response = await launchImageLibrary({
    mediaType: 'photo',
    selectionLimit,
    assetRepresentationMode: 'compatible',
    maxWidth: 1280,
    maxHeight: 1280,
  });
  if (response.didCancel) return;
  if (response.errorCode || !response.assets?.length)
    throw new Error(
      response.errorMessage || 'Could not open the selected photos.',
    );
  return response.assets.map(({ uri, type }, i) => {
    if (
      !uri?.startsWith('file:///') ||
      (type && !/^image\/(jpeg|jpg|png)$/i.test(type))
    )
      throw new Error('Choose local JPEG or PNG photos.');
    return {
      path: decodeURIComponent(uri.slice(7)),
      label: 'Photo ' + (i + 1),
    };
  });
}

export function ImageSearchDemo() {
  const dir = useContext(Samples);
  const modelRoot = useContext(ModelRoot);
  const [collection, setCollection] = useState<Photo[]>();
  const photos =
    collection ??
    samples.map(([name, label]) => ({ path: dir + '/' + name, label }));
  const [query, setQuery] = useState(suggestions[0][1]);
  const [reference, setReference] = useState<Photo>();
  const [state, setState] = useState<ManagedModel['state']>('missing');
  const installed = state === 'ready';
  const damaged = state === 'corrupt' || state === 'incomplete';
  const [picking, setPicking] = useState(false);
  const [pickerError, setPickerError] = useState('');
  const vectors = useRef(new Map<string, number[]>());
  const job = useDemo<Result>();
  const busy = job.busy || picking;
  const matches = job.result?.matches;
  const available = !!modelRoot && !!dir;

  useEffect(() => {
    if (!modelRoot) return;
    let active = true;
    models('status', model, modelRoot).then(
      ({ state }) => {
        if (active) setState(state);
      },
      () => {
        /* The first search reports model errors. */
      },
    );
    return () => {
      active = false;
      void models('unload', model, modelRoot).catch(() => undefined);
    };
  }, [modelRoot]);

  function reset() {
    job.reset();
    setPickerError('');
  }

  function select(photo?: Photo) {
    reset();
    setReference(photo);
  }

  function replace(photos?: Photo[]) {
    vectors.current.clear();
    setCollection(photos);
    select();
  }

  async function choose(single: boolean) {
    setPicking(true);
    setPickerError('');
    try {
      const picked = await pickPhotos(single ? 1 : 24);
      if (!picked) return;
      if (single) select({ ...picked[0], label: 'Query photo' });
      else replace(picked);
    } catch (error) {
      setPickerError(error instanceof Error ? error.message : String(error));
    } finally {
      setPicking(false);
    }
  }

  function search() {
    if (!modelRoot || damaged) return;
    setPickerError('');
    void job.run(async (signal, emit) => {
      const options = { modelRoot };
      const cache = vectors.current;
      const store = new VectorStore({
        databasePath: ':memory:',
        modelId: 'clip-vit-base-patch32-int8',
        embeddingDimensions: 512,
      });
      try {
        if (!cache.size) {
          emit({
            status: installed
              ? 'Verifying CLIP…'
              : 'Downloading and verifying CLIP · 156 MB…',
          });
          // The installer verifies an existing package offline on repeat visits.
          await models('download', model, modelRoot);
          if (signal.aborted) return {};
          setState('ready');
        }
        const entries = [];
        for (const [i, photo] of photos.entries()) {
          if (signal.aborted) return {};
          let embedding = cache.get(photo.path);
          if (!embedding) {
            emit({
              status:
                'Indexing photo ' + (i + 1) + ' of ' + photos.length + '…',
            });
            embedding = await embedImage(photo.path, options);
            cache.set(photo.path, embedding);
          }
          entries.push({ id: photo.path, embedding });
        }
        if (signal.aborted) return {};
        emit({ status: 'Finding similar photos…' });
        const vector = reference
          ? (cache.get(reference.path) ??
            (await embedImage(reference.path, options)))
          : await embedImageQuery(query.trim(), options);
        if (signal.aborted) return {};
        await store.initialize();
        await store.upsert(entries);
        const hits = await store.search(vector, {
          limit: photos.length,
          minSimilarity: -1,
        });
        return { matches: hits.filter((hit) => hit.id !== reference?.path) };
      } finally {
        await store.close();
        if (signal.aborted) await models('unload', model, modelRoot);
      }
    });
  }

  function removeModel() {
    if (!modelRoot) return;
    Alert.alert('Remove CLIP?', 'The next search will download 156 MB again.', [
      { text: 'Cancel', style: 'cancel' },
      {
        text: 'Remove',
        style: 'destructive',
        onPress: () =>
          job.run(async () => {
            await models('delete', model, modelRoot);
            vectors.current.clear();
            setState('missing');
            return {};
          }),
      },
    ]);
  }

  const rows = matches
    ? matches.flatMap((hit) => {
        const photo = photos.find((p) => p.path === hit.id);
        return photo ? [{ photo, score: hit.similarity }] : [];
      })
    : photos.map((photo) => ({ photo, score: undefined }));
  const noOthers = photos.length === 1 && reference?.path === photos[0].path;

  return (
    <Demo
      icon="search"
      model="CLIP ViT-B/32"
      detail={
        installed
          ? 'On-device search · Model installed'
          : 'On-device search · 156 MB on first use'
      }
    >
      <View style={styles.tabs}>
        {['Text', 'Photo'].map((label) => {
          const byPhoto = label === 'Photo';
          const selected = !!reference === byPhoto;
          return (
            <Pressable
              key={label}
              accessibilityRole="tab"
              accessibilityState={{ selected }}
              disabled={busy}
              onPress={() =>
                select(byPhoto ? (reference ?? photos[0]) : undefined)
              }
              style={[styles.tab, selected && styles.active]}
            >
              <Text style={selected ? s.link : s.note}>{label}</Text>
            </Pressable>
          );
        })}
      </View>
      {reference ? (
        <View style={[s.card, s.row]}>
          <Image
            source={{ uri: 'file://' + reference.path }}
            style={styles.reference}
            accessibilityLabel={reference.label}
          />
          <View style={s.grow}>
            <Text style={s.label}>Find similar photos</Text>
            <Text style={s.note}>Tap a photo below or</Text>
            <Pressable
              accessibilityRole="button"
              disabled={busy}
              onPress={() => choose(true)}
              style={styles.link}
            >
              <Text style={s.link}>Choose a query photo</Text>
            </Pressable>
          </View>
        </View>
      ) : (
        <View style={s.card}>
          <TextInput
            accessibilityLabel="Describe a photo"
            placeholder="Describe a photo"
            placeholderTextColor="#61647b"
            style={styles.input}
            value={query}
            editable={!busy}
            onChangeText={(text) => {
              reset();
              setQuery(text);
            }}
            returnKeyType="search"
            onSubmitEditing={() => {
              if (available && query.trim()) search();
            }}
          />
          {!collection && (
            <View style={s.chips}>
              {suggestions.map(([label, text]) => (
                <Pressable
                  key={label}
                  accessibilityRole="button"
                  style={s.chip}
                  disabled={busy}
                  onPress={() => {
                    reset();
                    setQuery(text);
                  }}
                >
                  <Text style={s.link}>{label}</Text>
                </Pressable>
              ))}
            </View>
          )}
        </View>
      )}
      <Action
        label="Search photos"
        run={search}
        busy={job.busy}
        disabled={
          !available ||
          damaged ||
          picking ||
          (reference ? noOthers : !query.trim())
        }
        error={
          !available
            ? 'Rebuild the native playground to install the demo files.'
            : damaged
              ? 'CLIP files are incomplete or corrupt. Remove CLIP below, then search again.'
              : pickerError ||
                job.error ||
                (noOthers ? 'Choose a different query photo.' : '')
        }
      />
      {job.busy && (
        <Text accessibilityLiveRegion="polite" style={s.note}>
          {job.result?.status}
        </Text>
      )}
      <View style={s.row}>
        <Text style={[s.label, s.grow]}>
          {matches
            ? 'Best matches'
            : collection
              ? 'My photos'
              : 'Sample photos'}{' '}
          · {rows.length}
        </Text>
        <Pressable
          accessibilityRole="button"
          style={styles.link}
          disabled={busy}
          onPress={() => choose(false)}
        >
          <Text style={s.link}>
            {collection ? 'Change photos' : 'Use my photos'}
          </Text>
        </Pressable>
      </View>
      {available && (
        <View style={styles.grid}>
          {rows.map(({ photo, score }) => (
            <Pressable
              key={photo.path}
              accessibilityRole="button"
              accessibilityLabel={'Search with ' + photo.label}
              accessibilityState={{ selected: photo.path === reference?.path }}
              disabled={busy}
              onPress={() => select(photo)}
              style={({ pressed }) => [styles.tile, pressed && s.dim]}
            >
              <Image
                source={{ uri: 'file://' + photo.path }}
                style={[
                  styles.thumb,
                  photo.path === reference?.path && styles.selected,
                ]}
              />
              {score !== undefined && (
                <View style={styles.score}>
                  <Text style={styles.value}>{score.toFixed(3)}</Text>
                </View>
              )}
            </Pressable>
          ))}
        </View>
      )}
      <Text style={s.note}>
        {matches
          ? 'Higher cosine scores mean closer matches. Tap a result to search with it.'
          : 'Tap a photo to find similar images. The query photo is left out of the results.'}
      </Text>
      {(matches || collection) && (
        <View style={s.chips}>
          {matches && (
            <Pressable
              accessibilityRole="button"
              disabled={busy}
              onPress={reset}
              style={s.chip}
            >
              <Text style={s.link}>Show all photos</Text>
            </Pressable>
          )}
          {collection && (
            <Pressable
              accessibilityRole="button"
              disabled={busy}
              onPress={() => replace()}
              style={s.chip}
            >
              <Text style={s.link}>Use sample photos</Text>
            </Pressable>
          )}
        </View>
      )}
      <Text style={s.note}>
        Choose up to 24 photos. Search runs locally and the temporary index
        closes after each search.
      </Text>
      {state !== 'missing' && (
        <Pressable
          accessibilityRole="button"
          disabled={busy}
          onPress={removeModel}
          style={styles.link}
        >
          <Text style={s.link}>Remove CLIP from device</Text>
        </Pressable>
      )}
    </Demo>
  );
}

const styles = StyleSheet.create({
  tabs: {
    flexDirection: 'row',
    padding: 4,
    borderRadius: 13,
    backgroundColor: '#e5e6f2',
  },
  tab: {
    flex: 1,
    minHeight: 40,
    alignItems: 'center',
    justifyContent: 'center',
  },
  active: { backgroundColor: '#fff', borderRadius: 10 },
  input: { ...s.field, minHeight: 48, textAlignVertical: 'center' },
  reference: { width: 90, height: 90, borderRadius: 10 },
  grid: { flexDirection: 'row', flexWrap: 'wrap', columnGap: '2%', rowGap: 8 },
  tile: { width: '32%', aspectRatio: 1 },
  thumb: { width: '100%', height: '100%', borderRadius: 12 },
  selected: { borderColor: '#5146cf', borderWidth: 4 },
  score: {
    position: 'absolute',
    right: 5,
    bottom: 5,
    borderRadius: 7,
    backgroundColor: '#15142dcf',
    paddingHorizontal: 7,
    paddingVertical: 4,
  },
  value: {
    fontSize: 13,
    color: 'white',
    fontWeight: '600',
    fontVariant: ['tabular-nums'],
  },
  link: { paddingVertical: 6 },
});
