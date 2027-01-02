#!/usr/bin/env node
'use strict';
const { mkdtempSync, rmSync } = require('node:fs');
const { tmpdir } = require('node:os');
const { join, resolve } = require('node:path');
const { parseArgs } = require('node:util');
const { createInterface } = require('node:readline');
const { LocalAI, execute, models } = require('./');

const usage = [
  'local-intelligence demo',
  'local-intelligence list',
  'local-intelligence setup [--root ./models]  (interactive model picker)',
  'local-intelligence doctor',
  'local-intelligence setup <documents|defaults|chat-auto|operation|model-id> [--root ./models] [--dry-run | --offline] [--check-runtime]',
  '  --check-runtime opens each verified model and releases it before continuing.',
  'local-intelligence hf <owner/repository> [file ...] [--revision main] [--root ./models] [--max-bytes N] [--dry-run | --offline]',
  '  Omit files to list them. --dry-run fetches only Hugging Face metadata. --offline requires --revision <full commit>.',
].join('\n');

function demo() {
  const temp = mkdtempSync(join(tmpdir(), 'li-demo-'));
  const databasePath = join(temp, 'demo.sqlite');
  try {
    execute({
      op: 'document.ingest',
      databasePath,
      id: 'agreement',
      reviewedPages: ['Service agreement', 'The renewal fee is £450.'],
    });
    return execute({
      op: 'rag.answer',
      databasePath,
      answerMode: 'strict',
      question: 'What is the renewal fee?',
    });
  } finally {
    rmSync(temp, { recursive: true, force: true });
  }
}

async function pick(modelRoot, values) {
  const choices = [
    'chat-auto',
    'documents',
    'voice',
    ...models('list').map((item) => item.id),
  ];
  const plans = choices.map((profile) =>
    execute({ op: 'model.prepare', profile, mode: 'plan' }),
  );
  const size = (plan) =>
    (plan.reduce((sum, m) => sum + m.sizeBytes, 0) / 1e6).toFixed(1);
  choices.forEach((name, i) =>
    console.error(i + 1 + '. ' + name + ' (' + size(plans[i]) + ' MB)'),
  );
  const input = createInterface({
    input: process.stdin,
    output: process.stderr,
  });
  const lines = input[Symbol.asyncIterator]();
  async function ask(prompt) {
    process.stderr.write(prompt);
    const line = await lines.next();
    if (line.done)
      throw new Error(
        'No selection. Use setup <profile> for noninteractive installs.',
      );
    return line.value.trim();
  }
  try {
    const index = Number(await ask('Choose a model or profile: ')) - 1;
    if (!Number.isInteger(index) || !choices[index])
      throw new Error('Invalid choice');
    if (!values.offline && !values['dry-run']) {
      const answer = await ask(
        'Install ' +
          plans[index].map((m) => m.id).join(', ') +
          ' in ' +
          modelRoot +
          '? [y/N] ',
      );
      if (!/^y(es)?$/i.test(answer)) return;
    }
    return choices[index];
  } finally {
    input.close();
  }
}

async function run() {
  const { positionals, values } = parseArgs({
    allowPositionals: true,
    options: {
      root: { type: 'string' },
      revision: { type: 'string' },
      'max-bytes': { type: 'string' },
      'dry-run': { type: 'boolean' },
      offline: { type: 'boolean' },
      'check-runtime': { type: 'boolean' },
      help: { type: 'boolean', short: 'h' },
    },
  });
  const [command, selected, ...files] = positionals;
  let profile = selected;
  if (values.help || (!command && !Object.keys(values).length)) {
    console.log(usage);
    return;
  }
  if (positionals.length === 1 && !Object.keys(values).length) {
    if (command === 'demo') return demo();
    if (command === 'doctor') return execute({ op: 'model.compatibility' });
    if (command === 'list') return execute({ op: 'model.list' });
  }
  if (values['dry-run'] && (values.offline || values['check-runtime'])) {
    throw new Error(usage);
  }
  if (values.root?.trim() === '') throw new Error('Expected non-empty --root');
  const modelRoot = resolve(values.root ?? 'models');
  if (command === 'hf') {
    if (
      !profile ||
      (!files.length && values.offline) ||
      values['check-runtime']
    )
      throw new Error(usage);
    const limit = values['max-bytes'];
    if (
      limit !== undefined &&
      (!/^\d+$/.test(limit) || !Number.isSafeInteger(Number(limit)))
    ) {
      throw new Error('Expected a nonnegative safe integer for --max-bytes');
    }
    return execute({
      op: 'model.huggingface',
      repoId: profile,
      files: files.length ? files : undefined,
      revision: values.revision,
      maxDownloadBytes: limit === undefined ? undefined : Number(limit),
      modelRoot,
      mode:
        !files.length || values['dry-run']
          ? 'plan'
          : values.offline
            ? 'verify'
            : 'download',
    });
  }
  if (
    command !== 'setup' ||
    positionals.length > 2 ||
    values.revision !== undefined ||
    values['max-bytes'] !== undefined
  ) {
    throw new Error(usage);
  }
  if (positionals.length === 1) {
    profile = await pick(modelRoot, values);
    if (!profile) return;
  }
  const op = 'model.prepare';
  const plan = execute({ op, profile, mode: 'plan' });
  if (values['dry-run']) return plan;
  const size = plan.reduce((bytes, item) => bytes + item.sizeBytes, 0);
  console.error(
    `Checking ${plan.length} model(s), ${(size / 1e6).toFixed(1)} MB total`,
  );
  const ai = await LocalAI.create({ modelRoot, offline: !!values.offline });
  const stop = new AbortController();
  const cancel = () => stop.abort();
  process.once('SIGINT', cancel);
  let result;
  let previous = -1;
  try {
    result = await ai.setup(profile, {
      signal: stop.signal,
      onProgress({ modelId, bytesDownloaded, totalBytes, stage }) {
        const percent = Math.floor((100 * bytesDownloaded) / totalBytes);
        if (stage === 'downloading' && Math.floor(percent / 5) === previous)
          return;
        previous = Math.floor(percent / 5);
        console.error(modelId + ' ' + stage + ' ' + percent + '%');
      },
    });
  } catch (error) {
    if (stop.signal.aborted) {
      process.exitCode = 130;
      console.error(
        'Download stopped. Repeat setup to reuse verified packages.',
      );
      return;
    }
    throw error;
  } finally {
    process.off('SIGINT', cancel);
  }
  if (values['check-runtime']) {
    for (const { id } of result) {
      console.error(`Opening ${id}`);
      models('load', id, modelRoot);
      models('unload', id, modelRoot);
    }
  }
  return result;
}

run()
  .then((result) => {
    if (result !== undefined) console.log(JSON.stringify(result, null, 2));
  })
  .catch((error) => {
    console.error(error.message);
    process.exitCode = 1;
  });
