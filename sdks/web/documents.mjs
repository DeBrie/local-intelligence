const limit = 64 * 1024;
// Redaction markers can expand the text; leave bounded room for manual edits too.
const reviewedLimit = 2 * limit;

function check(text, maxLength = limit) {
  if (
    typeof text !== 'string' ||
    text.length > maxLength ||
    /[^\P{Cc}\t\n\r\f]/u.test(text)
  )
    throw new Error('Expected plain text up to ' + maxLength + ' UTF-16 units');
}

function validCard(value) {
  const digits = value.replace(/\D/g, '');
  if (/^(\d)\1+$/.test(digits)) return false;
  return (
    Array.from(digits)
      .reverse()
      .reduce((sum, digit, index) => {
        const n = Number(digit) * (index % 2 ? 2 : 1);
        return sum + (n > 9 ? n - 9 : n);
      }, 0) %
      10 ===
    0
  );
}

// Prefer more specific identifiers over phone numbers at the same offset.
const rules = [
  [
    'email',
    /(?<![\w.+%-])[\w.+%-]{1,64}@(?:[\w-]{1,63}\.){1,8}[a-z]{2,63}\b/gi,
  ],
  ['card', /(?<!\d)(?:\d[ -]?){12,18}\d(?!\d)/g, validCard],
  ['ssn', /\b\d{3}-\d{2}-\d{4}\b/g],
  [
    'ipv4',
    /\b(?:\d{1,3}\.){3}\d{1,3}\b/g,
    (value) => value.split('.').every((n) => Number(n) <= 255),
  ],
  [
    'phone',
    /(?<!\w)(?:\+\d{1,3}[ .-]?|1[ .-])?(?:\(\d{2,5}\)|\d{2,5})[ .-]?\d{3,5}[ .-]?\d{3,5}(?!\w)/g,
    (value) => {
      const length = value.replace(/\D/g, '').length;
      return length >= 10 && length <= 15;
    },
  ],
];

/** Return non-overlapping candidate spans using UTF-16 offsets. Review for misses. */
export function detectPII(text) {
  check(text);
  const hits = [];
  for (const [type, pattern, accept] of rules) {
    for (const match of text.matchAll(pattern)) {
      if (!accept || accept(match[0]))
        hits.push({
          type,
          start: match.index,
          end: match.index + match[0].length,
        });
    }
  }
  let end = 0;
  return hits
    .sort((a, b) => a.start - b.start)
    .filter((hit) => {
      if (hit.start < end) return false;
      end = hit.end;
      return true;
    });
}

/** Replace likely PII with visible category markers for manual review. */
export function redactPII(text) {
  const findings = detectPII(text);
  let start = 0;
  let output = '';
  for (const hit of findings) {
    output += text.slice(start, hit.start) + '[' + hit.type.toUpperCase() + ']';
    start = hit.end;
  }
  return { text: output + text.slice(start), findings };
}

/** Decode a small local UTF-8 file and prepare an editable redaction draft. */
export async function reviewDocument(file) {
  if (!(file instanceof Blob) || file.size > limit)
    throw new Error('Choose a UTF-8 text file up to 64 KiB');
  const source = new TextDecoder('utf-8', { fatal: true }).decode(
    await file.arrayBuffer(),
  );
  if (!source.trim()) throw new Error('The document is empty');
  return { source, ...redactPII(source) };
}

/** Split only approved text into numbered MiniLM passages, preserving paragraph order. */
export function documentPassages(reviewedText) {
  check(reviewedText, reviewedLimit);
  if (!reviewedText.trim())
    throw new Error('Review the document before indexing');
  const passages = [];
  for (let paragraph of reviewedText.split(/\r?\n\s*\r?\n/)) {
    paragraph = paragraph.trim();
    while (paragraph) {
      // Up to 254 WordPieces plus CLS/SEP. Allow for lowercase expansion of İ.
      const chunk = paragraph.slice(0, 254);
      let end = chunk.length;
      while (chunk.slice(0, end).toLowerCase().length > 254) end--;
      if (end < paragraph.length) {
        const space = chunk.slice(0, end).search(/\s\S*$/);
        if (space > 0) end = space;
        if (/[\ud800-\udbff]/.test(paragraph[end - 1])) end--;
      }
      passages.push({
        id: String(passages.length + 1),
        text: paragraph.slice(0, end).trimEnd(),
      });
      paragraph = paragraph.slice(end).trimStart();
    }
  }
  return passages;
}
