import { SemanticIndex } from '../SemanticIndex';

const mockVectors: Record<string, number[]> = {
  east: [2, 0],
  north: [0, 1],
  near: [3, 4],
  bad: [1],
};
jest.mock('../LocalIntelligenceSemanticSearch', () => ({
  defaultDimensions: 512,
  generateEmbedding: async (text: string) => ({ embedding: mockVectors[text] }),
  generateEmbeddingBatch: async (texts: string[]) => ({
    embeddings: texts.map((text) => ({ embedding: mockVectors[text] })),
  }),
}));

// Only replace the RN transport. All SQL, vector operations and transactions run in SQLite.
jest.mock('@op-engineering/op-sqlite', () => ({
  open: () => {
    const { DatabaseSync } = process.getBuiltinModule('node:sqlite');
    const db = new DatabaseSync(':memory:', { allowExtension: true });
    require('sqlite-vec').load(db);
    const execute = async (sql: string, params: unknown[] = []) => {
      const stmt = db.prepare(sql);
      if (/^\s*(SELECT|PRAGMA)/i.test(sql))
        return { rows: stmt.all(...params) };
      return { rows: [], rowsAffected: stmt.run(...params).changes };
    };
    return {
      execute,
      close: () => db.close(),
      transaction: async (fn: (tx: unknown) => Promise<void>) => {
        db.exec('BEGIN');
        try {
          await fn({ execute });
          db.exec('COMMIT');
        } catch (e) {
          db.exec('ROLLBACK');
          throw e;
        }
      },
    };
  },
}));

const integration = process.getBuiltinModule?.('node:sqlite')
  ? describe
  : describe.skip;
integration('SQLite vector index', () => {
  let index: SemanticIndex;
  beforeEach(async () => {
    index = new SemanticIndex({
      databasePath: ':memory:',
      embeddingDimensions: 2,
    });
    await index.initialize();
  });
  afterEach(() => index.close());
  it('uses cosine similarity and updates the same document without stale matches', async () => {
    await index.add('a', 'east');
    await index.add('b', 'near', { metadata: { source: 'demo' } });
    expect((await index.search('east'))[1].similarity).toBeCloseTo(0.6);
    await index.add('a', 'north');
    const results = await index.search('east', { limit: 1 });
    expect(results[0]).toMatchObject({ id: 'b', metadata: { source: 'demo' } });
    expect(await index.remove('b')).toBe(true);
    expect(await index.remove('b')).toBe(false);
    expect(await index.search('east', { minSimilarity: 0.1 })).toEqual([]);
  });
  it('skips duplicate ids in a batch and rolls back incomplete writes', async () => {
    const entries = [
      { id: 'a', text: 'east' },
      { id: 'a', text: 'north' },
    ];
    expect(await index.addBatch(entries, { skipDuplicates: true })).toEqual({
      added: 1,
      skipped: 1,
    });
    await expect(
      index.addBatch([
        { id: 'a', text: 'north' },
        { id: 'b', text: 'bad' },
      ]),
    ).rejects.toThrow('vector');
    expect(await index.getEntry('a')).toMatchObject({ text: 'east' });
    expect((await index.search('east'))[0].similarity).toBeCloseTo(1);
    expect((await index.getStats()).databaseSizeBytes).toBeGreaterThan(0);
    await index.clear();
    expect((await index.getStats()).totalEntries).toBe(0);
    expect(await index.search('north')).toEqual([]);
  });
  it('rejects unsafe identifiers and invalid dimensions', () => {
    expect(
      () =>
        new SemanticIndex({
          databasePath: 'db',
          tableName: 'demo; DROP TABLE demo',
        }),
    ).toThrow('table name');
    expect(
      () => new SemanticIndex({ databasePath: 'db', embeddingDimensions: -1 }),
    ).toThrow('dimensions');
  });
});
