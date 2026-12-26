import type { DB, Transaction } from '@op-engineering/op-sqlite';
import {
  defaultDimensions,
  generateEmbedding,
  generateEmbeddingBatch,
} from './LocalIntelligenceSemanticSearch';
import type {
  IndexEntry,
  SearchResult,
  IndexStats,
  SearchOptions,
  AddEntryOptions,
} from './types';

export interface SemanticIndexOptions {
  databasePath: string;
  tableName?: string;
  embeddingDimensions?: number;
}

export class SemanticIndex {
  private db!: DB;
  private cosine = false;
  private tableName: string;
  private embeddingDimensions: number;
  private databasePath: string;
  private isInitialized = false;

  constructor(options: SemanticIndexOptions) {
    this.databasePath = options.databasePath;
    this.tableName = options.tableName ?? 'semantic_index';
    this.embeddingDimensions = options.embeddingDimensions ?? defaultDimensions;
    if (!/^[A-Za-z_][A-Za-z0-9_]*$/.test(this.tableName))
      throw new Error('Invalid table name');
    if (
      !Number.isSafeInteger(this.embeddingDimensions) ||
      this.embeddingDimensions < 1
    )
      throw new Error('Invalid embedding dimensions');
  }

  async initialize(): Promise<void> {
    if (this.isInitialized) {
      return;
    }

    try {
      const { open } = await import('@op-engineering/op-sqlite');

      this.db = open({
        name: this.databasePath,
      });

      await this.db.execute(`
        CREATE TABLE IF NOT EXISTS ${this.tableName} (
          rowid INTEGER PRIMARY KEY AUTOINCREMENT,
          doc_id TEXT UNIQUE NOT NULL,
          text TEXT NOT NULL,
          embedding TEXT NOT NULL,
          metadata TEXT,
          created_at INTEGER DEFAULT (strftime('%s', 'now'))
        )
      `);

      // sqlite-vec virtual table uses rowid by default
      await this.db.execute(`
        CREATE VIRTUAL TABLE IF NOT EXISTS ${this.tableName}_vec USING vec0(
          embedding float[${this.embeddingDimensions}] distance_metric=cosine
        )
      `);

      const schema = await this.db.execute(
        'SELECT sql FROM sqlite_master WHERE name = ? COLLATE NOCASE',
        [`${this.tableName}_vec`],
      );
      const sql = String(schema.rows[0]?.sql);
      const width = sql.match(/float\[(\d+)\]/i);
      if (width && Number(width[1]) !== this.embeddingDimensions) {
        throw new Error(
          `Index has ${width[1]} dimensions, expected ${this.embeddingDimensions}. Rebuild it with the current model.`,
        );
      }
      this.cosine = /distance_metric\s*=\s*cosine/i.test(sql);
      this.isInitialized = true;
    } catch (error) {
      this.db?.close();
      throw new Error(
        `Failed to initialize SemanticIndex: ${error instanceof Error ? error.message : String(error)}. ` +
          'Make sure @op-engineering/op-sqlite is installed with sqlite-vec extension.',
      );
    }
  }

  private vector(values: number[]): string {
    if (
      values.length !== this.embeddingDimensions ||
      !values.every(Number.isFinite) ||
      !values.some((v) => v !== 0)
    ) {
      throw new Error(
        `Expected a nonzero vector of ${this.embeddingDimensions} finite numbers`,
      );
    }
    return JSON.stringify(values);
  }

  private async write(
    tx: Transaction,
    entry: IndexEntry,
    values: number[],
    skip?: boolean,
  ): Promise<boolean> {
    const table = this.tableName;
    const existing = await tx.execute(
      `SELECT rowid FROM ${table} WHERE doc_id=?`,
      [entry.id],
    );
    const old = existing.rows[0]?.rowid;
    if (old != null && skip) return false;
    const vector = this.vector(values);
    const metadata = entry.metadata ? JSON.stringify(entry.metadata) : null;
    if (old != null) {
      await tx.execute(`DELETE FROM ${table}_vec WHERE rowid=?`, [old]);
      await tx.execute(
        `UPDATE ${table} SET text=?, embedding=?, metadata=? WHERE rowid=?`,
        [entry.text, vector, metadata, old],
      );
    } else {
      await tx.execute(
        `INSERT INTO ${table}(doc_id,text,embedding,metadata) VALUES(?,?,?,?)`,
        [entry.id, entry.text, vector, metadata],
      );
    }
    await tx.execute(
      `INSERT INTO ${table}_vec(rowid,embedding) SELECT rowid,embedding FROM ${table} WHERE doc_id=?`,
      [entry.id],
    );
    return true;
  }

  async add(
    id: string,
    text: string,
    options: AddEntryOptions = {},
  ): Promise<void> {
    this.ensureInitialized();
    if (options.skipDuplicates && (await this.getEntry(id))) return;
    const { embedding } = await generateEmbedding(text);
    await this.db.transaction(async (tx) => {
      await this.write(
        tx,
        { id, text, metadata: options.metadata },
        embedding,
        options.skipDuplicates,
      );
    });
  }

  async addBatch(
    entries: IndexEntry[],
    options: { skipDuplicates?: boolean } = {},
  ): Promise<{ added: number; skipped: number }> {
    this.ensureInitialized();
    if (!entries.length) return { added: 0, skipped: 0 };
    const { embeddings } = await generateEmbeddingBatch(
      entries.map((e) => e.text),
    );
    if (embeddings.length !== entries.length)
      throw new Error('Incomplete embedding batch');
    let added = 0;
    await this.db.transaction(async (tx) => {
      for (const [index, entry] of entries.entries()) {
        if (
          await this.write(
            tx,
            entry,
            embeddings[index].embedding,
            options.skipDuplicates,
          )
        )
          added++;
      }
    });
    return { added, skipped: entries.length - added };
  }

  async search(
    query: string,
    options: SearchOptions = {},
  ): Promise<SearchResult[]> {
    this.ensureInitialized();
    const { limit = 10, minSimilarity = 0, includeMetadata = true } = options;
    if (!Number.isSafeInteger(limit) || limit < 0)
      throw new Error('Invalid search limit');
    if (!limit) return [];
    const vector = this.vector((await generateEmbedding(query)).embedding);
    const table = this.tableName;
    // Legacy vec0 tables use L2. Compute cosine directly for them without rewriting user data.
    const nearest =
      this.cosine && limit <= 4096
        ? `SELECT rowid, distance FROM ${table}_vec WHERE embedding MATCH ? AND k = ? ORDER BY distance`
        : `SELECT rowid, vec_distance_cosine(embedding, ?) AS distance FROM ${table} ORDER BY distance LIMIT ?`;
    const { rows } = await this.db.execute(
      `SELECT d.doc_id,d.text,d.metadata,n.distance
      FROM (${nearest}) n JOIN ${table} d ON d.rowid=n.rowid ORDER BY n.distance`,
      [vector, limit],
    );
    return rows
      .filter(
        (row) =>
          row.distance != null && 1 - Number(row.distance) >= minSimilarity,
      )
      .map((row) => ({
        id: String(row.doc_id),
        text: String(row.text),
        similarity: Math.min(1, Math.max(-1, 1 - Number(row.distance))),
        metadata:
          includeMetadata && row.metadata
            ? JSON.parse(String(row.metadata))
            : undefined,
      }));
  }

  async remove(id: string): Promise<boolean> {
    this.ensureInitialized();
    let removed = false;
    await this.db.transaction(async (tx) => {
      await tx.execute(
        `DELETE FROM ${this.tableName}_vec WHERE rowid=(SELECT rowid FROM ${this.tableName} WHERE doc_id=?)`,
        [id],
      );
      removed =
        (await tx.execute(`DELETE FROM ${this.tableName} WHERE doc_id=?`, [id]))
          .rowsAffected > 0;
    });
    return removed;
  }

  async clear(): Promise<void> {
    this.ensureInitialized();
    await this.db.transaction(async (tx) => {
      await tx.execute(`DELETE FROM ${this.tableName}_vec`);
      await tx.execute(`DELETE FROM ${this.tableName}`);
    });
  }

  async getEntry(id: string): Promise<IndexEntry | null> {
    this.ensureInitialized();
    const { rows } = await this.db.execute(
      `SELECT doc_id,text,metadata,created_at FROM ${this.tableName} WHERE doc_id=?`,
      [id],
    );
    const row = rows[0];
    if (!row) return null;
    return {
      id: String(row.doc_id),
      text: String(row.text),
      metadata: row.metadata ? JSON.parse(String(row.metadata)) : undefined,
      createdAt: Number(row.created_at),
    };
  }

  async getStats(): Promise<IndexStats> {
    this.ensureInitialized();
    const { rows } = await this.db.execute(
      `SELECT COUNT(*) AS count FROM ${this.tableName}`,
    );
    const pages = await this.db.execute('PRAGMA page_count');
    const size = await this.db.execute('PRAGMA page_size');
    return {
      totalEntries: Number(rows[0].count),
      databaseSizeBytes:
        Number(pages.rows[0].page_count) * Number(size.rows[0].page_size),
      embeddingDimensions: this.embeddingDimensions,
      tableName: this.tableName,
    };
  }

  async close(): Promise<void> {
    if (this.isInitialized) {
      this.isInitialized = false;
      this.db.close();
    }
  }

  private ensureInitialized(): void {
    if (!this.isInitialized) {
      throw new Error(
        'SemanticIndex not initialized. Call initialize() first.',
      );
    }
  }
}
