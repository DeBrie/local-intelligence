import {
  executeRetrieval as mockExecuteRetrieval,
  rustRequest,
  temporaryDatabase,
} from '@local-intelligence/core/__tests__/sqlite';
import { Rag, type GenerationOptions } from '../index';
import { NativeModules } from 'react-native';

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
      expect(options.modelPath).toBe('/files/model.gguf');
      expect(options.ggufAcceleration).toBe('auto');
      options.onDelta?.('Press ');
      options.onDelta?.('reset');
      return 'Press reset';
    },
  );
  const rag = new Rag({
    databasePath: ':memory:',
    generate,
    modelPath: '/files/model.gguf',
    ggufAcceleration: 'auto',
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

it('forwards MiniLM configuration on both indexing and retrieval', async () => {
  const hybrid = { modelPath: '/models/minilm', rerank: false };
  const rag = new Rag({
    databasePath: ':memory:',
    hybrid,
    acceleration: 'auto',
  });
  await rag.initialize();
  try {
    // The test driver has only the storage crate, so hybrid calls must
    // explicitly fail here instead of silently performing lexical search.
    await expect(rag.index(manual)).rejects.toThrow(/hybrid/i);
    await expect(rag.retrieve('manual')).rejects.toThrow(/hybrid/i);
  } finally {
    await rag.close();
  }
});

it('sends the cross-encoder path only for queries', async () => {
  const hybrid = {
    modelPath: '/models/minilm',
    rerankerPath: '/models/ms-marco',
    minRerankScore: 0,
  };
  const rag = new Rag({ databasePath: ':memory:', hybrid });
  await rag.initialize();
  const native = jest.spyOn(
    NativeModules.LocalIntelligenceCore,
    'executeRetrieval',
  );
  try {
    native.mockResolvedValueOnce('{"chunks":1}').mockResolvedValueOnce('[]');
    await rag.index(manual);
    await rag.retrieve('reset');
    const [index, query] = native.mock.calls.map(([line]) =>
      JSON.parse(String(line)),
    );
    expect(index.hybrid).toEqual({ modelPath: hybrid.modelPath });
    expect(query.hybrid).toEqual(hybrid);
  } finally {
    native.mockRestore();
    await rag.close();
  }
});

it('requests review highlights only for searches with a reranker', async () => {
  const hybrid = { modelPath: '/encoder', rerankerPath: '/rank' };
  const rag = new Rag({ databasePath: ':memory:', hybrid });
  const plain = new Rag({ databasePath: ':memory:' });
  await rag.initialize();
  await plain.initialize();
  const native = jest.spyOn(
    NativeModules.LocalIntelligenceCore,
    'executeRetrieval',
  );
  try {
    await expect(
      plain.retrieve('which?', { reviewSentences: true }),
    ).rejects.toThrow('rerankerPath');
    const passage = {
      ...manual,
      review: { quote: 'reset', startIndex: 0, endIndex: 5, score: -1 },
    };
    native.mockResolvedValueOnce(JSON.stringify([passage]));
    await expect(
      rag.retrieve('which?', {
        reviewSentences: true,
        reviewModelPath: 'relative',
      }),
    ).rejects.toThrow('reviewModelPath');
    expect(
      await rag.retrieve('which?', {
        reviewSentences: true,
        documentIds: ['manual'],
        reviewModelPath: '/models/reader',
      }),
    ).toEqual([passage]);
    expect(JSON.parse(String(native.mock.calls[0][0]))).toMatchObject({
      op: 'rag.retrieve',
      reviewSentences: true,
      documentIds: ['manual'],
      reviewModelPath: '/models/reader',
      hybrid,
    });
  } finally {
    native.mockRestore();
    await plain.close();
    await rag.close();
  }
});

it('preserves evidence across generation and skips rejected passages', async () => {
  const hybrid = {
    modelPath: '/minilm',
    rerankerPath: '/ms-marco',
    minRerankScore: 0,
  };
  const generate = jest.fn().mockResolvedValue('Grounded answer');
  const rag = new Rag({ databasePath: ':memory:', hybrid, generate });
  await rag.initialize();
  const native = jest.spyOn(
    NativeModules.LocalIntelligenceCore,
    'executeRetrieval',
  );
  const evidence = {
    reason: 'below_threshold',
    minRerankScore: 0,
    bestRerankScore: -0.2,
  };
  const rejection = { status: 'no_match', answer: null, sources: [], evidence };
  const accepted = { ...evidence, bestRerankScore: 1, reason: 'accepted' };
  const onDelta = jest.fn();
  try {
    native
      .mockResolvedValueOnce(JSON.stringify(rejection))
      .mockResolvedValueOnce(
        JSON.stringify({
          status: 'ok',
          answer: 'Context',
          sources: [manual],
          evidence: accepted,
        }),
      );
    await expect(rag.answer('Unrelated?', { onDelta })).resolves.toEqual(
      rejection,
    );
    expect(generate).not.toHaveBeenCalled();
    expect(onDelta).not.toHaveBeenCalled();
    await expect(rag.answer('Reset?')).resolves.toMatchObject({
      answer: 'Grounded answer',
      evidence: accepted,
    });
    expect(generate).toHaveBeenCalledTimes(1);
  } finally {
    native.mockRestore();
    await rag.close();
  }
  expect(
    () =>
      new Rag({
        databasePath: ':memory:',
        hybrid: { ...hybrid, minRerankScore: NaN },
      }),
  ).toThrow('minRerankScore');
});

it('strict answers stream only supported quotes and bypass generation', async () => {
  const generate = jest.fn().mockResolvedValue('Unverified');
  const onDelta = jest.fn();
  const rag = new Rag({ databasePath: ':memory:', generate });
  const strict = { answerMode: 'strict' as const, onDelta };
  await rag.initialize();
  try {
    await rag.index({
      id: 'terms',
      text: 'The agreement expires on [REDACTED]. The renewal fee is £450.',
      metadata: { page: 2 },
    });
    await expect(
      rag.answer('When does the agreement expire?', strict),
    ).resolves.toMatchObject({
      status: 'no_match',
      grounding: { reason: 'masked' },
    });
    await expect(
      rag.answer('Early termination fee?', strict),
    ).resolves.toMatchObject({
      status: 'no_match',
      grounding: { reason: 'insufficient_evidence' },
    });
    expect(onDelta).not.toHaveBeenCalled();
    const result = await rag.answer('How much is the renewal fee?', strict);
    expect(result).toMatchObject({
      status: 'ok',
      grounding: { reason: 'supported' },
      answer: '[1] The renewal fee is £450.',
      sources: [
        {
          id: 'terms',
          metadata: { page: 2 },
          text: 'The renewal fee is £450.',
        },
      ],
    });
    expect(onDelta).toHaveBeenCalledTimes(1);
    expect(onDelta).toHaveBeenCalledWith(result.answer);
    expect(generate).not.toHaveBeenCalled();
  } finally {
    await rag.close();
  }
});

it('opens an encrypted index and clears all of its passages', async () => {
  const { databasePath: encryptedPath, cleanup } = temporaryDatabase();
  const rag = new Rag({
    databasePath: { encryptedPath, keyHex: 'af'.repeat(32) },
  });
  const wrong = new Rag({
    databasePath: { encryptedPath, keyHex: '10'.repeat(32) },
  });
  try {
    await rag.initialize();
    await rag.index(manual);
    await rag.close();
    await expect(wrong.initialize()).rejects.toThrow(
      /encrypted index|incorrect key/,
    );
    await rag.initialize();
    expect(await rag.getStats()).toMatchObject({ documents: 1, chunks: 1 });
    await rag.clear();
    expect(await rag.retrieve('reset')).toEqual([]);
  } finally {
    await rag.close();
    await wrong.close();
    cleanup();
  }
});

it('scopes retrieval and answer sources before ranking documents', async () => {
  const rag = new Rag({ databasePath: ':memory:' });
  try {
    await rag.initialize();
    await rag.index({ id: 'old', text: 'Atlas owner' });
    await rag.index({
      id: 'current',
      text: 'The Atlas project owner is Maya Chen.',
    });
    const question = 'Atlas owner';
    for (const [options, expected] of [
      [{ limit: 1 }, ['old']],
      [{ limit: 1, documentIds: ['current'] }, ['current']],
      [{ limit: 1, documentIds: [] }, []],
    ] as const) {
      const passages = await rag.retrieve(question, options);
      expect(passages.map(({ id }) => id)).toEqual(expected);
      const answer = await rag.answer(question, options);
      expect(answer.sources.map(({ id }) => id)).toEqual(expected);
      expect(answer.status).toBe(expected.length ? 'ok' : 'no_match');
    }
  } finally {
    await rag.close();
  }
});

it('uses strict question aliases only for an exact match and quotes the original source', async () => {
  const rag = new Rag({ databasePath: ':memory:' });
  const strict = { answerMode: 'strict' as const };
  const options = {
    ...strict,
    questionAliases: [
      {
        subjects: ['Atlas'],
        patterns: ['Who runs {subject}?'],
        canonical: 'Who is the {subject} project owner?',
      },
    ],
  };
  await rag.initialize();
  try {
    const quote = 'The Atlas project owner is Maya Chen.';
    await rag.index({ id: 'atlas', text: quote });
    const result = await rag.answer('Who runs Atlas?', options);
    expect(result).toMatchObject({
      status: 'ok',
      answer: `[1] ${quote}`,
      sources: [{ id: 'atlas', text: quote }],
      grounding: {
        reason: 'supported',
        matchedQuestion: 'Who is the Atlas project owner?',
      },
    });

    const qualified = 'Who runs Atlas in May?';
    const original = await rag.answer(qualified, strict);
    expect(original.status).toBe('no_match');
    await expect(rag.answer(qualified, options)).resolves.toEqual(original);
  } finally {
    await rag.close();
  }
});

it('filters strict count and alias answers before conflicting evidence is assessed', async () => {
  const rag = new Rag({ databasePath: ':memory:' });
  const options = {
    answerMode: 'strict' as const,
    questionAliases: [
      {
        subjects: ['Rose Theatre'],
        patterns: ['How many technicians work at {subject}?'],
        canonical: 'How many technicians work for {subject}?',
      },
    ],
  };
  await rag.initialize();
  try {
    const quote = 'Rose Theatre employs three technicians.';
    await rag.index({ id: 'current', text: quote });
    await rag.index({
      id: 'old',
      text: 'Rose Theatre employs five technicians.',
    });
    await rag.index({
      id: 'proposal',
      text: 'Rose Theatre employs three technicians per show.',
    });
    const question = 'How many technicians work at Rose Theatre?';
    const result = await rag.answer(question, {
      ...options,
      documentIds: ['current'],
    });
    expect(result).toMatchObject({
      status: 'ok',
      answer: `[1] ${quote}`,
      sources: [{ id: 'current', text: quote }],
      grounding: {
        reason: 'supported',
        matchedQuestion: 'How many technicians work for Rose Theatre?',
      },
    });
    expect(
      (
        await rag.answer(question, {
          ...options,
          documentIds: ['current', 'old'],
        })
      ).status,
    ).toBe('no_match');
    expect(
      (await rag.answer(question, { ...options, documentIds: ['proposal'] }))
        .status,
    ).toBe('no_match');
    expect(
      (await rag.answer(question, { ...options, documentIds: [] })).status,
    ).toBe('no_match');
  } finally {
    await rag.close();
  }
});
