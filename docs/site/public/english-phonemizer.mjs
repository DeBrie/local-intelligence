// The playground uses only the MIT HeadTTS English G2P module and its
// BSD-licensed CMU pronunciation dictionary, not its TTS runtime or models.
const currencies = { '£': 'pound', $: 'dollar', '€': 'euro' };
const initialisms =
  /\b(?:AI|API|CPU|GPU|SDK|PII|LLM|MCP|URL|HTTP|HTTPS|UK|US|USA|USB|RAM|PDF|HTML|ONNX)\b|\b(?:[A-Z]\.){2,}/g;

export function normaliseEnglish(text) {
  return text
    .replace(/[’‘]/g, "'")
    .replace(/\s+/gu, ' ')
    .replace(
      /\b(Dr|Mr|Mrs|Ms)\.(?=\s)/g,
      (_, title) =>
        ({ Dr: 'Doctor', Mr: 'Mister', Mrs: 'Missus', Ms: 'Miss' })[title],
    )
    .replace(/([£$€])(-?\d+(?:,\d{3})*(?:\.\d+)?)/g, (_, symbol, amount) => {
      const unit = currencies[symbol];
      return `${amount} ${unit}${Math.abs(Number(amount.replaceAll(',', ''))) === 1 ? '' : 's'}`;
    })
    .replace(
      /(\d)\s*°\s*([CF])\b/g,
      (_, n, unit) =>
        n + (unit === 'C' ? ' degrees Celsius' : ' degrees Fahrenheit'),
    )
    .replace(/(\d)\s*–\s*(?=\d)/g, '$1 to ')
    .replace(/−/g, '-')
    .replace(/(\d)\s*\/(?=\s*\d)/g, '$1 over ')
    .replace(/(\d)\s*%/g, '$1 percent')
    .replace(/\+/g, ' plus ')
    .replace(/&/g, ' and ')
    .replace(/\s+/gu, ' ')
    .trim();
}

export function createEnglishPhonemizer(Language, dictionary) {
  const language = new Language();
  language.dictionary = {};
  for (const line of dictionary.split(/\r?\n/)) language.addToDictionary(line);
  if (
    !Object.hasOwn(language.dictionary, 'HELLO') ||
    Object.keys(language.dictionary).length < 100_000
  )
    throw new Error('Incomplete English pronunciation dictionary');
  // The upstream character map uses a reduced A and an unstressed I.
  // Stress the letter names rather than pronouncing A as the article.
  language.charactersToPhonemes.A = 'ˈA';
  language.charactersToPhonemes.I = 'ˈI';
  return (input, locale = 'en-us') => {
    if (locale !== 'en-us' || typeof input !== 'string' || input.length > 4096)
      throw new Error('Expected English speech text');
    // The upstream rule engine uses regular expressions over each word.
    // Bound the token length before passing text to it; long opaque identifiers
    // and huge numbers are not supported by this short conversational demo.
    if (/\S{33,}/u.test(input) || /\d{13,}/u.test(input.replaceAll(',', '')))
      throw new Error('Voice text contains an unsupported long word or number');
    const text = normaliseEnglish(input);
    // Do not silently drop entire words written in unsupported scripts.
    if (
      [...text.matchAll(/\p{L}/gu)].some(
        ([letter]) => !/\p{Script=Latin}/u.test(letter),
      )
    )
      throw new Error('The voice demo supports English text only');
    const parts = [];
    let last = 0;
    for (const match of text.matchAll(initialisms)) {
      if (last < match.index) parts.push(text.slice(last, match.index));
      parts.push({ type: 'characters', value: match[0].replaceAll('.', '') });
      if (
        match[0].endsWith('.') &&
        match.index + match[0].length === text.length
      )
        parts.push('.');
      last = match.index + match[0].length;
    }
    if (last < text.length) parts.push(text.slice(last));
    return language
      .generate(parts)
      .phonemes.join('')
      .replace(/\s+/g, ' ')
      .replace(/\s+([,.!?;:])/g, '$1')
      .trim();
  };
}
