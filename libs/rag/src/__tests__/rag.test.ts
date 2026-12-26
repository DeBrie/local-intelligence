import {
  executeRetrieval as mockExecuteRetrieval,
  rustRequest,
  temporaryDatabase,
} from '@local-intelligence/core/__tests__/sqlite';
import { Rag, type GenerationOptions } from '../index';

jest.mock('react-native', () => ({
  NativeModules: {
    LocalIntelligenceCore: { executeRetrieval: mockExecuteRetrieval },
  },
  Platform: { select: () => '' },
}));

const manual = {
  id: 'manual',
  text: 'Press reset for four seconds.',
  metadata: { page: 3 },
};
it('reopens a manual offline with source references and removes stale passages', async () => {
  const { databasePath, cleanup } = temporaryDatabase();
  const rag = new Rag({ databasePath, chunkSize: 10 });
  try {
    await rag.initialize();
    await rag.index(manual);
    await rag.close();
    await rag.initialize();
    const result = await rag.answer('Where is reset?');
    expect(result).toMatchObject({
      status: 'ok',
      answer: '[1] reset for',
      sources: [{ id: 'manual', chunk: 1, metadata: { page: 3 } }],
    });
    await rag.index({ ...manual, text: '🌳 charger' });
    expect(await rag.retrieve('reset')).toEqual([]);
    expect(
      (await rag.retrieve('charger', { maxContextChars: 3 }))[0].text,
    ).toBe('🌳 c');
    expect(await rag.remove(manual.id)).toBe(true);
    expect(await rag.retrieve('charger')).toEqual([]);
  } finally {
    await rag.close();
    cleanup();
  }
});

it('streams grounded responses, skips the generator on no match, and propagates aborts', async () => {
  const generate = jest.fn(
    async (prompt: string, options: GenerationOptions) => {
      expect(prompt).toContain('[1] ' + manual.text);
      expect(options.modelPath).toBe('/files/model');
      options.onDelta?.('Press ');
      options.onDelta?.('reset');
      return 'Press reset';
    },
  );
  const rag = new Rag({
    databasePath: ':memory:',
    generate,
    modelPath: '/files/model',
  });
  try {
    await rag.initialize();
    await rag.index(manual);
    expect(await rag.answer('When is lunch?')).toEqual({
      status: 'no_match',
      answer: null,
      sources: [],
    });
    expect(generate).not.toHaveBeenCalled();
    const pieces: string[] = [];
    const result = await rag.answer('reset?', {
      onDelta: (d) => pieces.push(d),
    });
    expect(pieces).toEqual(['Press ', 'reset']);
    expect(result.answer).toBe(pieces.join(''));
    const controller = new AbortController();
    const onDelta = jest.fn(() => controller.abort());
    await expect(
      rag.answer('reset?', { signal: controller.signal, onDelta }),
    ).rejects.toMatchObject({ code: 'CANCELLED' });
    expect(onDelta).toHaveBeenCalledTimes(1);
    expect(generate.mock.calls[1][1].signal).toBe(controller.signal);
  } finally {
    await rag.close();
  }
});

it('shares a manual with Rust in both directions', async () => {
  const { databasePath, cleanup } = temporaryDatabase();
  const rag = new Rag({ databasePath });
  try {
    await rag.initialize();
    await rag.index(manual);
    await rag.close();
    expect(
      rustRequest({ op: 'rag.answer', databasePath, question: 'reset' })
        .sources[0],
    ).toMatchObject(manual);
    rustRequest({
      op: 'rag.index',
      databasePath,
      id: 'other',
      text: 'Power off.',
    });
    await rag.initialize();
    expect((await rag.retrieve('power'))[0].id).toBe('other');
  } finally {
    await rag.close();
    cleanup();
  }
});

it('reuses old postings and rolls back an interrupted replacement', async () => {
  const { databasePath, cleanup } = temporaryDatabase();
  const { DatabaseSync } = process.getBuiltinModule('node:sqlite');
  const db = new DatabaseSync(databasePath);
  db.exec(`CREATE TABLE manual(doc_id TEXT NOT NULL,chunk INTEGER NOT NULL,text TEXT NOT NULL,metadata TEXT,PRIMARY KEY(doc_id,chunk));
           CREATE TABLE manual_terms(doc_id TEXT NOT NULL,chunk INTEGER NOT NULL,term TEXT NOT NULL,weight REAL NOT NULL,PRIMARY KEY(doc_id,chunk,term));
           INSERT INTO manual VALUES ('old',0,'Reset','{"page":2}');
           INSERT INTO manual_terms VALUES ('old',0,'reset',1);
           CREATE TRIGGER reject_update BEFORE INSERT ON manual_terms
           WHEN NEW.term='stop' BEGIN SELECT RAISE(ABORT, 'interrupted'); END;`);
  db.close();
  const rag = new Rag({ databasePath, tableName: 'manual' });
  try {
    await rag.initialize();
    await expect(rag.index({ id: 'old', text: 'New stop' })).rejects.toThrow(
      'interrupted',
    );
    expect(await rag.retrieve('new')).toEqual([]);
    const onDelta = jest.fn();
    const result = await rag.answer('reset', { onDelta });
    expect(result.sources[0]).toMatchObject({
      id: 'old',
      text: 'Reset',
      metadata: { page: 2 },
    });
    expect(onDelta).toHaveBeenCalledWith('[1] Reset');
  } finally {
    await rag.close();
    cleanup();
  }
});
