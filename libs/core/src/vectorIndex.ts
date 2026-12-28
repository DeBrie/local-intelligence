import type { DatabasePath } from './sdkTypes';
import { executeRetrieval } from './LocalIntelligenceCore';

export interface VectorIndexOptions {
  databasePath: DatabasePath;
  tableName?: string;
  embeddingDimensions: number;
  modelId: string;
  revision?: string;
  preprocessing?: string;
}

export interface VectorEntry {
  id: string;
  embedding: number[];
  text?: string;
  metadata?: Record<string, unknown>;
}

export interface VectorSearchOptions {
  limit?: number;
  minSimilarity?: number;
  includeMetadata?: boolean;
}

export interface VectorMatch {
  id: string;
  text: string;
  similarity: number;
  metadata?: Record<string, unknown>;
}

export interface VectorStats {
  totalEntries: number;
  databaseSizeBytes: number;
  embeddingDimensions: number;
  tableName: string;
}

/** A Rust-owned connection scoped to one React Native core module. */
export abstract class RetrievalIndex {
  private handle?: number;
  private loading?: Promise<void>;

  protected constructor(
    private readonly openRequest:
      | ({ op: 'vector.open' } & VectorIndexOptions)
      | { op: 'rag.open'; databasePath: DatabasePath; tableName?: string },
  ) {
    const { tableName } = openRequest;
    if (tableName != null && !/^[A-Za-z_][A-Za-z0-9_]*$/.test(tableName))
      throw new Error('Invalid table name');
  }

  async initialize(): Promise<void> {
    if (this.handle !== undefined) return;
    return (this.loading ??= executeRetrieval<number>(this.openRequest)
      .then((handle) => {
        this.handle = handle;
      })
      .finally(() => {
        this.loading = undefined;
      }));
  }

  protected ensureInitialized() {
    if (this.handle === undefined)
      throw new Error('Index not initialized. Call initialize() first.');
  }

  protected async execute<T>(op: string, args: object = {}): Promise<T> {
    this.ensureInitialized();
    return executeRetrieval<T>({ ...args, op, handle: this.handle });
  }

  async close(): Promise<void> {
    await this.loading;
    if (this.handle === undefined) return;
    const handle = this.handle;
    this.handle = undefined;
    await executeRetrieval({ op: 'close', handle });
  }
}

/** Shared persistent index for model-backed and precomputed vectors. */
export abstract class LocalVectorIndex extends RetrievalIndex {
  protected constructor(options: VectorIndexOptions) {
    super({ ...options, op: 'vector.open' });
    const {
      embeddingDimensions,
      modelId,
      revision = 'unversioned',
      preprocessing = 'default',
    } = options;
    if (
      !Number.isSafeInteger(embeddingDimensions) ||
      embeddingDimensions < 1 ||
      embeddingDimensions > 8192
    )
      throw new Error('Invalid embedding dimensions');
    if (![modelId, revision, preprocessing].every((value) => value?.trim()))
      throw new Error('Missing model identity');
  }

  protected upsertVectors(entries: VectorEntry[], skipDuplicates = false) {
    return this.execute<{ added: number; skipped: number }>('vector.upsert', {
      entries,
      skipDuplicates,
    });
  }

  protected async searchVectors(
    embedding: number[],
    options: VectorSearchOptions = {},
  ): Promise<VectorMatch[]> {
    this.ensureInitialized();
    const { limit = 10, minSimilarity = 0, includeMetadata = true } = options;
    if (!Number.isSafeInteger(limit) || limit < 0)
      throw new Error('Invalid search limit');
    if (
      !Number.isFinite(minSimilarity) ||
      minSimilarity < -1 ||
      minSimilarity > 1
    )
      throw new Error('Invalid minimum similarity');
    if (!limit) return [];
    return this.execute<VectorMatch[]>('vector.search', {
      embedding,
      limit,
      minSimilarity,
      includeMetadata,
    });
  }

  remove(id: string): Promise<boolean> {
    return this.execute('vector.remove', { id });
  }

  async clear(): Promise<void> {
    await this.execute('vector.clear');
  }

  protected readEntry(id: string, includeEmbedding: boolean) {
    return this.execute<{
      id: string;
      text: string;
      metadata?: Record<string, unknown>;
      createdAt?: number;
      embedding?: number[];
    } | null>('vector.get', { id, includeEmbedding });
  }

  getStats(): Promise<VectorStats> {
    return this.execute('vector.stats');
  }
}
