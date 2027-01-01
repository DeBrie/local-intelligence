import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { guide, search, strictExamples } from './public/search.mjs';
import { ensureStreamAsyncIterator } from './public/stream-iterator.mjs';

const read = (file) =>
  readFileSync(new URL('./public/' + file, import.meta.url), 'utf8');
const html = read('index.html');
const questions = [...html.matchAll(/data-query="([^"]+)"/g)].map(
  ([, query]) => query,
);

test('example searches return a verbatim quote from the expected page or no match', () => {
  const results = questions.map((question) => search(guide, question));
  assert.deepEqual(
    results.map((result) => result?.page),
    [2, 1, 3, undefined],
  );
  for (const result of results.filter(Boolean))
    assert.equal(result.text, guide[result.page - 1]);
  assert.equal(results.at(-1), null);
});

test('edits preserve page numbers, Unicode and literal text', () => {
  const text = '<strong>Café</strong> 東京 — 42.50';
  const pages = ['', '  ' + text + ' ', 'Café Café Café'];
  assert.equal(search(pages, '東京')?.text, text);
  assert.equal(search(pages, '42 50')?.page, 2);
  assert.equal(search(pages, 'CAFÉ!')?.page, 3);
  assert.equal(search(pages, 'what is the'), null);
  assert.equal(search(pages, ''), null);
  assert.equal(search(['abc', 'abc'], 'abc')?.page, 1);
});

test('all local assets, script targets and anchor links exist', () => {
  const ids = [...html.matchAll(/\sid="([^"]+)"/g)].map(([, id]) => id);
  assert.equal(new Set(ids).size, ids.length);
  for (const [, id] of html.matchAll(
    /(?:href="#|for="|aria-labelledby="|data-copy=")([^"]+)"/g,
  )) {
    assert.ok(ids.includes(id), 'Missing target ' + id);
  }
  for (const [, id] of (read('app.mjs') + read('playground.mjs')).matchAll(
    /\$\('([^']+)'\)/g,
  )) {
    assert.ok(ids.includes(id), 'Missing script target ' + id);
  }
  for (const [, asset] of html.matchAll(/(?:src|href)="\.\/([^"]+)"/g))
    assert.ok(read(asset).length);
  assert.ok(html.includes("default-src 'none'"));
  assert.ok(html.includes("form-action 'none'"));
  assert.doesNotMatch(html, /src="https?:/);
  assert.doesNotMatch(read('app.mjs'), /innerHTML|localStorage|fetch\(/);
});

test('six playground panels use local assets and opt-in workers', () => {
  const modes = [...html.matchAll(/data-mode="(\w+)"/g)].map(
    ([, mode]) => mode,
  );
  assert.deepEqual(modes, [
    'chat',
    'documents',
    'pii',
    'voice',
    'vision',
    'benchmark',
  ]);
  for (const mode of modes) assert.ok(html.includes('id="' + mode + '"'));
  assert.ok(html.includes("connect-src 'self';"));
  assert.ok(html.includes("worker-src 'self';"));
  assert.doesNotMatch(read('playground.mjs'), /innerHTML|localStorage|fetch\(/);
  assert.doesNotMatch(read('inference.mjs'), /https?:|localStorage/);
});

test('voice stream compatibility preserves native iteration and unlocks fallback readers', async () => {
  const nativeIterator = ReadableStream.prototype[Symbol.asyncIterator];
  ensureStreamAsyncIterator();
  assert.equal(ReadableStream.prototype[Symbol.asyncIterator], nativeIterator);
  class LegacyStream {
    constructor() {
      this.stream = new ReadableStream({
        start(controller) {
          controller.enqueue('first');
          controller.enqueue('second');
          controller.close();
        },
      });
    }
    getReader() {
      return this.stream.getReader();
    }
  }
  ensureStreamAsyncIterator(LegacyStream.prototype);
  const iterator = LegacyStream.prototype[Symbol.asyncIterator];
  ensureStreamAsyncIterator(LegacyStream.prototype);
  assert.equal(LegacyStream.prototype[Symbol.asyncIterator], iterator);
  const stream = new LegacyStream();
  const values = [];
  for await (const value of stream) values.push(value);
  assert.deepEqual(values, ['first', 'second']);
  assert.equal(stream.stream.locked, false);

  const early = new LegacyStream();
  for await (const value of early) {
    assert.equal(value, 'first');
    break;
  }
  assert.equal(early.stream.locked, false);
});

const parity = process.env.PARITY;
test(
  'browser lexical results and guide requests match the native SDK',
  { skip: !parity },
  () => {
    const dir = mkdtempSync(join(tmpdir(), 'li-site-'));
    try {
      const databasePath = join(dir, 'guide.sqlite');
      const requests = [];
      const expected = [];
      const documents = [
        [
          guide,
          [
            ...questions,
            'trains',
            'ticket',
            'travel',
            'carriage',
            'free luggage',
            'please',
            'it is the',
          ],
        ],
        [
          ['', '  Café 東京 — 42.50 ', 'Café Café Café'],
          ['CAFÉ!', '東京', '42 50', 'missing'],
        ],
        [
          ['same text', 'same text', 'different'],
          ['same', 'different', 'where?'],
        ],
      ];
      for (const [reviewedPages, queries] of documents) {
        requests.push({
          op: 'document.ingest',
          databasePath,
          id: 'rail',
          reviewedPages,
        });
        for (const question of queries) {
          expected.push([requests.length, search(reviewedPages, question)]);
          requests.push({ op: 'rag.answer', databasePath, question, limit: 1 });
        }
      }
      const examples = [
        ...html.matchAll(/<code[^>]*>(\{[^<]+\})<\/code>/g),
      ].map(([, code]) => JSON.parse(code));
      const agreementPath = join(dir, 'agreement.sqlite');
      const ingest = examples.find((r) => r.op === 'document.ingest');
      const query = examples.find((r) => r.op === 'rag.answer');
      assert.equal(query.question, strictExamples[0].question);
      requests.push({ ...ingest, databasePath: agreementPath });
      for (const { question } of strictExamples) {
        requests.push({ ...query, question, databasePath: agreementPath });
      }
      const result = execFileSync(parity, [], {
        input: requests.map((r) => JSON.stringify(r)).join('\n') + '\n',
        encoding: 'utf8',
      })
        .trim()
        .split('\n')
        .map((line) => JSON.parse(line));
      assert.equal(result.length, requests.length);
      for (const [index, top] of expected) {
        const row = result[index];
        if (!top) {
          assert.equal(row.status, 'no_match');
          continue;
        }
        const [source] = row.sources;
        assert.equal(source.metadata.page, top.page);
        assert.equal(source.text, top.text);
        assert.ok(Math.abs(source.similarity - top.similarity) < 1e-12);
      }
      for (const [i, response] of result
        .slice(-strictExamples.length)
        .entries()) {
        const { status, answer, reason, page } = strictExamples[i];
        assert.equal(response.status, status);
        assert.equal(response.answer, answer);
        assert.equal(response.grounding.reason, reason);
        assert.equal(response.sources[0]?.metadata.page, page);
      }
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  },
);
