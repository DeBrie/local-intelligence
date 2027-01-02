import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const cases = [
  [
    'reset',
    'Hold the reset button for four seconds.',
    'How long do I hold the reset button?',
  ],
  [
    'battery',
    'Replace the battery every two years.',
    'When should I replace the battery?',
  ],
  [
    'return',
    'Return unused tickets within seven days.',
    'How do I return unused tickets?',
  ],
  [
    'arrival',
    'The last train arrives at platform four.',
    'Which platform does the last train use?',
  ],
  [
    'bicycle',
    'Bicycles travel free on Sundays.',
    'When can bicycles travel free?',
  ],
  [
    'lift',
    'Access the lift from the north entrance.',
    'Which entrance has lift access?',
  ],
  [
    'wifi',
    'The guest WiFi password is printed on the receipt.',
    'Where is the guest WiFi password?',
  ],
  [
    'support',
    'Contact support by email on weekdays.',
    'How can I contact support?',
  ],
];

/** Exercise the actual SDK index and retrieval path in a fresh database. */
export function retrieval(execute) {
  const dir = mkdtempSync(join(tmpdir(), 'li-benchmark-'));
  const databasePath = join(dir, 'test.sqlite');
  try {
    for (const [id, text] of cases)
      execute({ op: 'rag.index', databasePath, id, text });
    const rows = cases.map(([expected, , question]) => {
      const start = performance.now();
      const matches = execute({
        op: 'rag.retrieve',
        databasePath,
        question,
        limit: 1,
      });
      const elapsedMs = performance.now() - start;
      return { question, expected, actual: matches[0]?.id ?? null, elapsedMs };
    });
    const correct = rows.filter((row) => row.actual === row.expected).length;
    return { hitsAt1: correct, accuracyAt1: correct / rows.length, rows };
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

function words(text) {
  return (
    text
      .normalize('NFKC')
      .toLowerCase()
      .replace(/['’]/gu, '')
      .match(/[\p{L}\p{M}\p{N}]+/gu) ?? []
  );
}

/** Word-level Levenshtein distance with one row of working storage. */
export function transcriptionScore(reference, hypothesis) {
  const expected = words(reference);
  const actual = words(hypothesis);
  if (!expected.length) throw new Error('Empty reference transcript');
  const costs = Array.from({ length: expected.length + 1 }, (_, i) => i);
  for (const word of actual) {
    let diagonal = costs[0]++;
    for (let i = 1; i < costs.length; i++) {
      const before = costs[i];
      costs[i] = Math.min(
        diagonal + Number(expected[i - 1] !== word),
        before + 1,
        costs[i - 1] + 1,
      );
      diagonal = before;
    }
  }
  return {
    errors: costs.at(-1),
    referenceWords: expected.length,
    wordErrorRate: costs.at(-1) / expected.length,
  };
}
