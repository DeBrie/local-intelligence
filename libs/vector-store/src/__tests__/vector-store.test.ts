import {
  executeRetrieval as mockExecuteRetrieval,
  rustRequest,
  temporaryDatabase,
} from '@local-intelligence/core/__tests__/sqlite';
import { VectorStore } from '../index';

jest.mock('react-native', () => ({
  NativeModules: {
    LocalIntelligenceCore: { executeRetrieval: mockExecuteRetrieval },
  },
  Platform: { select: () => '' },
}));

const options = { modelId: 'local', revision: '1', embeddingDimensions: 2 };
const entry = {
  id: 'a',
  text: 'red',
  embedding: [3, 4],
  metadata: { page: 1 },
};

it('reopens, replaces and tracks identities with Rust SQLite', async () => {
  const tmp = temporaryDatabase();
  const config = { ...options, databasePath: tmp.databasePath };
  const store = new VectorStore(config);
  try {
    await store.initialize();
    await store.upsert([entry]);
    await store.close();
    await store.initialize();
    expect(await store.getEntry('a')).toMatchObject(entry);
    expect((await store.search([1, 0]))[0].similarity).toBeCloseTo(0.6);
    await expect(
      store.upsert([
        { ...entry, embedding: [1, 0] },
        { ...entry, id: 'b', embedding: [0, 0] },
      ]),
    ).rejects.toThrow('vector');
    expect((await store.getEntry('a'))?.embedding).toEqual([3, 4]);
    await store.upsert([{ ...entry, embedding: [0, 1] }]);
    expect(await store.search([1, 0], { minSimilarity: 0.1 })).toEqual([]);
    expect(await store.remove('a')).toBe(true);
    await store.close();
    for (const override of [
      { modelId: 'new' },
      { revision: '2' },
      { preprocessing: 'normalized' },
    ]) {
      await expect(
        new VectorStore({ ...config, ...override }).initialize(),
      ).rejects.toThrow('Incompatible');
    }
  } finally {
    await store.close();
    tmp.cleanup();
  }
});

it.each(['plain', 'L2'])(
  'preserves legacy %s indexes and ranks by cosine',
  async (kind) => {
    const { databasePath, cleanup } = temporaryDatabase();
    // Seed the old mobile schema independently of the Rust implementation.
    const { DatabaseSync } = process.getBuiltinModule('node:sqlite');
    const db = new DatabaseSync(databasePath, { allowExtension: true });
    db.exec(`CREATE TABLE vector_index (rowid INTEGER PRIMARY KEY,doc_id TEXT UNIQUE,text TEXT,embedding TEXT,metadata TEXT,created_at INTEGER);
           INSERT INTO vector_index VALUES(1,'far','far','[20,0]',NULL,100),(2,'near','near','[1,1]',NULL,101);`);
    if (kind === 'L2') {
      require('sqlite-vec').load(db);
      db.exec(`CREATE VIRTUAL TABLE vector_index_vec USING vec0(embedding float[2]);
             INSERT INTO vector_index_vec(rowid,embedding) SELECT rowid,embedding FROM vector_index;`);
    }
    db.close();
    const store = new VectorStore({ ...options, databasePath });
    try {
      await store.initialize();
      expect((await store.search([1, 0], { limit: 1 }))[0].id).toBe('far');
      expect(await store.getEntry('far')).toMatchObject({
        embedding: [20, 0],
        createdAt: 100,
      });
    } finally {
      await store.close();
      cleanup();
    }
  },
);

it('shares persistent vectors with Rust in both directions', async () => {
  const { databasePath, cleanup } = temporaryDatabase();
  const config = { ...options, databasePath };
  const store = new VectorStore(config);
  try {
    await store.initialize();
    await store.upsert([entry]);
    await store.close();
    expect(
      rustRequest({ ...config, op: 'vector.search', embedding: [3, 4] })[0],
    ).toMatchObject({ id: 'a', metadata: { page: 1 } });
    rustRequest({
      ...config,
      op: 'vector.upsert',
      entries: [{ ...entry, id: 'b', embedding: [1, 0] }],
    });
    await store.initialize();
    expect((await store.search([1, 0]))[0].id).toBe('b');
  } finally {
    await store.close();
    cleanup();
  }
});

it('isolates memory handles and discards data on close', async () => {
  const config = { ...options, databasePath: ':memory:' };
  const first = new VectorStore(config);
  const second = new VectorStore(config);
  try {
    await expect(first.getStats()).rejects.toThrow('initialize');
    await Promise.all([
      first.initialize(),
      first.initialize(),
      second.initialize(),
    ]);
    await first.upsert([entry]);
    expect(await second.getEntry('a')).toBeNull();
    expect(
      (await first.search([1, 0], { includeMetadata: false }))[0],
    ).not.toHaveProperty('metadata');
    await first.close();
    await expect(first.search([1, 0])).rejects.toThrow('initialize');
    await first.initialize();
    expect(await first.getEntry('a')).toBeNull();
  } finally {
    await Promise.all([first.close(), second.close()]);
  }
});
