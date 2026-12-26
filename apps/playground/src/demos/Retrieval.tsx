import React, { useState } from 'react';
import { Text, View } from 'react-native';
import { Rag, type Answer } from '@local-intelligence/rag';
import {
  VectorStore,
  type VectorMatch,
} from '@local-intelligence/vector-store';
import { Action, Demo, Input, Panel, s, useDemo } from './ui';

const notes = [
  {
    id: 'Tickets',
    text: 'Keep your ticket until you leave the station. The exit gates scan the barcode.',
  },
  {
    id: 'Bicycles',
    text: 'Bicycles travel free after 10 am. Reserve a bike space before boarding.',
  },
  {
    id: 'Luggage',
    text: 'Store large luggage in the racks at the end of each carriage.',
  },
];

export function RagDemo() {
  const [query, setQuery] = useState('When can bicycles travel free?');
  const job = useDemo<Answer>();
  return (
    <Demo
      icon="rag"
      model="Rail travel guide"
      detail="3 local passages · No download"
    >
      <Input
        label="Ask the guide"
        value={query}
        busy={job.busy}
        onChange={(v) => {
          job.reset();
          setQuery(v);
        }}
        choices={[
          ['Bikes', 'When can bicycles travel free?'],
          ['Tickets', 'Where is my ticket scanned?'],
          ['Bags', 'Where do I store luggage?'],
        ]}
      />
      <Action
        label="Find answer"
        busy={job.busy}
        error={job.error}
        disabled={!query.trim()}
        run={() =>
          job.run(async (signal) => {
            const guide = new Rag({ databasePath: ':memory:' });
            await guide.initialize();
            try {
              for (const note of notes) await guide.index(note);
              return await guide.answer(query, { signal });
            } finally {
              await guide.close();
            }
          })
        }
      />
      {job.result && (
        <Panel title="Answer from the guide">
          <Text selectable style={s.body}>
            {job.result.answer ??
              'No matching passage. Try a word from the guide.'}
          </Text>
          {job.result.sources.map((source, i) => (
            <Text key={source.id} style={[s.line, s.link]}>
              [{i + 1}] Rail travel guide · {source.id}
            </Text>
          ))}
        </Panel>
      )}
      <Panel title="Indexed topics">
        <Text style={s.body}>{notes.map((n) => n.id).join('   ·   ')}</Text>
        <Text style={s.note}>
          This demo quotes passages that share words with your question. It runs
          without a language model.
        </Text>
      </Panel>
    </Demo>
  );
}

const trips = [
  { id: '1', text: 'Coastal walk', embedding: [1, 0.2, 0.1] },
  { id: '2', text: 'Art museum', embedding: [0.1, 1, 0.2] },
  { id: '3', text: 'Food market', embedding: [0.3, 0.1, 1] },
  { id: '4', text: 'Sculpture garden', embedding: [0.8, 0.8, 0.1] },
];

export function VectorDemo() {
  const [query, setQuery] = useState('0.9, 0.6, 0.1');
  const job = useDemo<VectorMatch[]>();
  return (
    <Demo
      icon="vectors"
      model="SQLite vector store"
      detail="4 sample trips · 3 dimensions · No download"
    >
      <Input
        label="Weights for nature, art and food"
        value={query}
        busy={job.busy}
        onChange={(v) => {
          job.reset();
          setQuery(v);
        }}
        choices={[
          ['Nature', '1, 0, 0'],
          ['Art', '0, 1, 0'],
          ['Food', '0, 0, 1'],
        ]}
      />
      <Action
        label="Search vectors"
        busy={job.busy}
        error={job.error}
        run={() =>
          job.run(async () => {
            const fields = query.split(',');
            const vector = fields.map(Number);
            if (
              fields.length !== 3 ||
              fields.some((v) => !v.trim()) ||
              vector.some((v) => !Number.isFinite(v) || v < 0 || v > 1) ||
              !vector.some(Boolean)
            )
              throw new Error(
                'Enter three comma-separated numbers from 0 to 1, with at least one above zero.',
              );
            const store = new VectorStore({
              databasePath: 'playground-trips.sqlite',
              modelId: 'trip-preferences',
              embeddingDimensions: 3,
            });
            await store.initialize();
            try {
              await store.upsert(trips);
              return await store.search(vector);
            } finally {
              await store.close();
            }
          })
        }
      />
      {job.result && (
        <Panel title="Cosine similarity">
          {job.result.map((match) => (
            <View key={match.id} style={[s.line, s.row]}>
              <View style={s.grow}>
                <Text style={s.body}>{match.text}</Text>
                <Text style={s.note}>
                  [{trips.find((t) => t.id === match.id)?.embedding.join(', ')}]
                </Text>
              </View>
              <Text style={s.score}>{match.similarity.toFixed(3)}</Text>
            </View>
          ))}
        </Panel>
      )}
      <Text style={s.note}>
        Each search saves four example vectors in a local database and ranks
        them against your weights.
      </Text>
    </Demo>
  );
}
