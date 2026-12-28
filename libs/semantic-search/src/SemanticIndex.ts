import { LocalVectorIndex, type DatabasePath } from '@local-intelligence/core';
import {
  defaultDimensions,
  generateEmbedding,
  generateEmbeddingBatch,
  getEmbeddingModelId,
} from './LocalIntelligenceSemanticSearch';
import type {
  IndexEntry,
  SearchResult,
  SearchOptions,
  AddEntryOptions,
} from './types';

export interface SemanticIndexOptions {
  databasePath: DatabasePath;
  tableName?: string;
  embeddingDimensions?: number;
  revision?: string;
  preprocessing?: string;
}

export class SemanticIndex extends LocalVectorIndex {
  private readonly modelId: string;

  constructor(options: SemanticIndexOptions) {
    const modelId = getEmbeddingModelId();
    super({
      ...options,
      tableName: options.tableName ?? 'semantic_index',
      embeddingDimensions: options.embeddingDimensions ?? defaultDimensions,
      modelId,
    });
    this.modelId = modelId;
  }

  private checkModel() {
    this.ensureInitialized();
    if (getEmbeddingModelId() !== this.modelId) {
      throw new Error(
        'Embedding model changed. Reopen the index with its original model.',
      );
    }
  }

  async add(
    id: string,
    text: string,
    options: AddEntryOptions = {},
  ): Promise<void> {
    this.checkModel();
    if (options.skipDuplicates && (await this.getEntry(id))) return;
    const { embedding } = await generateEmbedding(text);
    await this.upsertVectors(
      [{ id, text, metadata: options.metadata, embedding }],
      options.skipDuplicates,
    );
  }

  async addBatch(
    entries: IndexEntry[],
    options: { skipDuplicates?: boolean } = {},
  ) {
    this.checkModel();
    if (!entries.length) return { added: 0, skipped: 0 };
    const { embeddings } = await generateEmbeddingBatch(
      entries.map((entry) => entry.text),
    );
    if (embeddings.length !== entries.length)
      throw new Error('Incomplete embedding batch');
    return this.upsertVectors(
      entries.map((entry, i) => ({
        ...entry,
        embedding: embeddings[i].embedding,
      })),
      options.skipDuplicates,
    );
  }

  async getEntry(id: string): Promise<IndexEntry | null> {
    return this.readEntry(id, false);
  }

  async search(
    query: string,
    options: SearchOptions = {},
  ): Promise<SearchResult[]> {
    this.checkModel();
    if (options.limit === 0) return [];
    return this.searchVectors(
      (await generateEmbedding(query)).embedding,
      options,
    );
  }
}
