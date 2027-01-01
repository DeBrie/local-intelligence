const { test } = require('node:test');
const assert = require('node:assert/strict');
const { readFileSync, existsSync } = require('node:fs');
const { createHash } = require('node:crypto');
const { resolve } = require('node:path');
const { pathToFileURL } = require('node:url');

// Run after prepare-extras.sh so the actual checksummed source and data are
// mandatory; no silent fixture skips.
const fixtures = resolve(
  __dirname,
  '../../sdks/web/node_modules/.tests/headtts',
);
async function load() {
  const { Language } = await import(
    pathToFileURL(resolve(fixtures, 'modules/language-en-us.mjs'))
  );
  const { createEnglishPhonemizer } = await import(
    './public/english-phonemizer.mjs'
  );
  const dictionary = readFileSync(
    resolve(fixtures, 'dictionaries/en-us.txt'),
    'utf8',
  );
  assert.match(
    dictionary,
    /Copyright \(C\) 1993-2015 Carnegie Mellon University/,
  );
  assert.match(
    readFileSync(resolve(fixtures, 'LICENSE'), 'utf8'),
    /MIT License/,
  );
  assert.throws(
    () => createEnglishPhonemizer(Language, 'HELLO\thəlˈO'),
    /Incomplete/,
  );
  return createEnglishPhonemizer(Language, dictionary);
}

test('English G2P uses the verified dictionary and rules, with no runtime network', async () => {
  const phonemize = await load();
  const originalFetch = global.fetch;
  global.fetch = () => {
    throw new Error('Unexpected network request');
  };
  try {
    assert.equal(phonemize('Hello world!'), 'həlˈO wˈɜɹld!');
    assert.equal(
      phonemize('I’m happy to help.'),
      phonemize("I'm happy to help."),
    );
    assert.equal(
      phonemize('There are 42 apples.'),
      phonemize('There are forty two apples.'),
    );
    assert.equal(
      phonemize('£12.50 and $5.75.'),
      phonemize('12.50 pounds and 5.75 dollars.'),
    );
    assert.equal(phonemize('20%'), phonemize('20 percent'));
    assert.equal(phonemize('5°C'), phonemize('5 degrees Celsius'));
    assert.equal(phonemize('50–60%'), phonemize('50 to 60 percent'));
    assert.equal(phonemize('3/4'), phonemize('3 over 4'));
    assert.equal(phonemize('Dr. Smith'), phonemize('Doctor Smith'));
    assert.equal(phonemize('AI and SDK'), 'ˈA ˈI ənd ˈɛs dˈi kˈA');
    assert.equal(phonemize('U.K.'), 'jˈu kˈA.');
    assert.match(phonemize('Bramblewick is beautiful.'), /bɹæmbəlwɪk/);
    assert.throws(() => phonemize('你好'), /English text only/);
    assert.throws(() => phonemize('hello', 'fr-fr'), /English speech text/);
    assert.throws(() => phonemize('a'.repeat(4097)), /English speech text/);
    assert.throws(
      () => phonemize('a'.repeat(4096)),
      /unsupported long word or number/,
    );
    assert.throws(
      () => phonemize('9'.repeat(13)),
      /unsupported long word or number/,
    );
  } finally {
    global.fetch = originalFetch;
  }
});

test('staged voice source and dictionary match the pinned assets without legacy binaries', () => {
  const site = resolve(__dirname, '../../dist/site');
  const manifest = readFileSync(
    resolve(__dirname, '../../sdks/web/fixtures.sha256'),
    'utf8',
  );
  const entries = manifest
    .split(/\r?\n/)
    .filter((line) => /  headtts\//.test(line));
  assert.equal(entries.length, 5);
  for (const entry of entries) {
    const [sha, file] = entry.split('  ');
    assert.equal(
      createHash('sha256')
        .update(readFileSync(resolve(site, file)))
        .digest('hex'),
      sha,
      file,
    );
  }
  // Every primary dictionary pronunciation must be accepted by the exact
  // staged Kokoro tokenizer (not merely return a non-empty phoneme string).
  const vocab = JSON.parse(
    readFileSync(resolve(site, 'speech/tokenizer.json'), 'utf8'),
  ).model.vocab;
  const dictionary = readFileSync(
    resolve(site, 'headtts/dictionaries/en-us.txt'),
    'utf8',
  );
  const alphabet = new Set();
  for (const line of dictionary.split(/\r?\n/)) {
    if (!line.startsWith(';;;') && line.includes('\t'))
      for (const symbol of line.split('\t')[1]) alphabet.add(symbol);
  }
  for (const symbol of alphabet)
    assert.ok(
      Number.isInteger(vocab[symbol]) &&
        vocab[symbol] > 0 &&
        vocab[symbol] < 178,
      symbol,
    );
  for (const legacy of [
    'phonemizer.js',
    'phonemizer-LICENSE.txt',
    'phonemizer-1.2.1.tgz',
    'phonemizer',
  ])
    assert.equal(existsSync(resolve(site, legacy)), false, legacy);
});
