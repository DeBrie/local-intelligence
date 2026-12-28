// Match the unpadded input to the native MiniLM backend.
export function tokenizer(vocabulary) {
  const tokens = new Map();
  vocabulary
    .replace(/^\uFEFF/, '')
    .split(/\r?\n/)
    .forEach((word, id) => {
      if (!word) return;
      if (tokens.has(word)) throw new Error('Duplicate vocabulary entry');
      tokens.set(word, id);
    });
  for (const word of ['[CLS]', '[UNK]', '[SEP]', '[PAD]']) {
    if (!tokens.has(word)) throw new Error('Invalid WordPiece vocabulary');
  }
  function split(word) {
    if (word.length > 200) return [tokens.get('[UNK]')];
    const normalized = word.toLowerCase();
    if (normalized.length > 200) return [tokens.get('[UNK]')];
    const chars = Array.from(normalized);
    const pieces = [];
    for (let start = 0; start < chars.length; ) {
      let end = chars.length;
      for (; end > start; end--) {
        const piece = (start ? '##' : '') + chars.slice(start, end).join('');
        if (tokens.has(piece)) {
          pieces.push(tokens.get(piece));
          break;
        }
      }
      if (end === start) return [tokens.get('[UNK]')];
      start = end;
    }
    return pieces;
  }
  return (text) => {
    if (
      typeof text !== 'string' ||
      !text.trim() ||
      new TextEncoder().encode(text).length > 16384
    ) {
      throw new Error('Expected non-empty text up to 16384 bytes');
    }
    const ids = [tokens.get('[CLS]')];
    for (const [word] of text.matchAll(
      /[\p{P}!-/:-@\x5B-\x60{-~]|[^\p{P}\p{White_Space}!-/:-@\x5B-\x60{-~]+/gu,
    )) {
      ids.push(...split(word));
      if (ids.length > 255) throw new Error('Text exceeds 256 tokens');
    }
    ids.push(tokens.get('[SEP]'));
    return ids;
  };
}
