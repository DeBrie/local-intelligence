import { executeRetrieval as mockExecuteRetrieval } from '@local-intelligence/core/__tests__/sqlite';
import { SemanticIndex } from '../SemanticIndex';

jest.mock('react-native', () => ({
  NativeModules: {
    LocalIntelligenceCore: { executeRetrieval: mockExecuteRetrieval },
  },
  Platform: { select: () => '' },
}));

let mockModel = 'sample';
const mockVectors: Record<string, number[]> = {
  east: [2, 0],
  north: [0, 1],
  near: [3, 4],
  bad: [1],
};
jest.mock('../LocalIntelligenceSemanticSearch', () => ({
  defaultDimensions: 512,
  getEmbeddingModelId: () => mockModel,
  generateEmbedding: async (text: string) => ({ embedding: mockVectors[text] }),
  generateEmbeddingBatch: async (texts: string[]) => ({
    embeddings: texts.map((text) => ({ embedding: mockVectors[text] })),
  }),
}));

describe('Rust SQLite vector index', () => {
  let index: SemanticIndex;
  beforeEach(async () => {
    index = new SemanticIndex({
      databasePath: ':memory:',
      embeddingDimensions: 2,
    });
    await index.initialize();
  });
  afterEach(() => index.close());
  it('rejects vectors after the active model changes', async () => {
    mockModel = 'other';
    try {
      await expect(index.search('east')).rejects.toThrow('model changed');
      await expect(index.add('a', 'east')).rejects.toThrow('model changed');
    } finally {
      mockModel = 'sample';
    }
  });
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
    const first = await index.getEntry('a');
    expect(first).toMatchObject({
      text: 'east',
      createdAt: expect.any(Number),
    });
    expect(first).not.toHaveProperty('embedding');
    expect(first).not.toHaveProperty('metadata');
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
