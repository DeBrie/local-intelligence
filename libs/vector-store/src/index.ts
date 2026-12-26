import { LocalVectorIndex } from '@local-intelligence/core';
import type {
  VectorEntry,
  VectorIndexOptions,
  VectorSearchOptions,
} from '@local-intelligence/core';

export type {
  VectorEntry,
  VectorIndexOptions as VectorStoreOptions,
  VectorSearchOptions,
  VectorMatch,
  VectorStats,
} from '@local-intelligence/core';

/** Persistent cosine search over caller-provided embeddings. */
export class VectorStore extends LocalVectorIndex {
  constructor(options: VectorIndexOptions) {
    super(options);
  }

  async upsert(
    entries: VectorEntry[],
    options: { skipDuplicates?: boolean } = {},
  ) {
    return this.upsertVectors(entries, options.skipDuplicates);
  }

  async getEntry(id: string): Promise<VectorEntry | null> {
    const entry = await this.readEntry(id, true);
    return entry?.embedding ? { ...entry, embedding: entry.embedding } : null;
  }

  async search(embedding: number[], options?: VectorSearchOptions) {
    return this.searchVectors(embedding, options);
  }
}
