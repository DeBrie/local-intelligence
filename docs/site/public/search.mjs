// Port of rust/retrieval/src/rag.rs for a single document with up to 3
// short pages. Each page fits one 800-character SDK chunk.
const excluded = new Set(
  'a an and are be can do does for how i in is it of on or the to what when where which who with'.split(
    ' ',
  ),
);

export const guide = [
  'Store luggage in the racks at the end of each carriage. Keep the aisle clear.',
  'Bicycles travel free on weekend trains. Use the marked spaces in the last carriage.',
  'Request a refund online within 28 days of travel. Keep your original ticket.',
];

function weights(text) {
  const counts = new Map();
  for (const word of text
    .toLowerCase()
    .match(/[\p{Alphabetic}\p{Number}]+/gu) ?? []) {
    if (!excluded.has(word)) counts.set(word, (counts.get(word) ?? 0) + 1);
  }
  const norm = Math.sqrt(
    [...counts.values()].reduce((sum, n) => sum + n * n, 0),
  );
  for (const [word, n] of counts) counts.set(word, n / norm);
  return counts;
}

export function search(pages, question) {
  const words = weights(question);
  let best = null;
  for (const [index, raw] of pages.entries()) {
    const text = raw.trim();
    const page = weights(text);
    let score = 0;
    for (const [word, weight] of words) {
      score += weight * (page.get(word) ?? 0);
    }
    // Preserve the first page on ties. A shared term is required.
    if (score > (best?.similarity ?? 0)) {
      best = { page: index + 1, text, similarity: Math.min(score, 1) };
    }
  }
  return best;
}

// Selected native response fields for the reviewed pages in the guide.
// The native parity test checks every entry against the Rust SDK.
export const strictExamples = [
  {
    question: 'When does the agreement expire?',
    status: 'ok',
    reason: 'supported',
    answer: '[1] The agreement expires on 30 June 2027.',
    page: 2,
  },
  {
    question: 'What is the renewal fee?',
    status: 'ok',
    reason: 'supported',
    answer: '[1] The renewal fee is £450.',
    page: 2,
  },
  {
    question: 'What is the early termination fee?',
    status: 'no_match',
    reason: 'insufficient_evidence',
    answer: null,
  },
  {
    question: 'Who is the supplier?',
    status: 'no_match',
    reason: 'masked',
    answer: null,
  },
];
