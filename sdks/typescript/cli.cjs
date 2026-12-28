#!/usr/bin/env node
'use strict';
const { mkdtempSync, rmSync } = require('node:fs');
const { tmpdir } = require('node:os');
const { join, resolve } = require('node:path');
const { parseArgs } = require('node:util');
const { execute, models } = require('./');

const usage = [
  'local-intelligence demo',
  'local-intelligence list',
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

function run() {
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
  const [command, profile, ...files] = positionals;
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
    positionals.length !== 2 ||
    values.revision !== undefined ||
    values['max-bytes'] !== undefined
  ) {
    throw new Error(usage);
  }
  const op = 'model.prepare';
  const plan = execute({ op, profile, mode: 'plan' });
  if (values['dry-run']) return plan;
  const size = plan.reduce((bytes, item) => bytes + item.sizeBytes, 0);
  console.error(
    `Checking ${plan.length} model(s), ${(size / 1e6).toFixed(1)} MB total`,
  );
  const result = execute({
    op,
    profile,
    modelRoot,
    mode: values.offline ? 'verify' : 'download',
  });
  if (values['check-runtime']) {
    for (const { id } of result) {
      console.error(`Opening ${id}`);
      models('load', id, modelRoot);
      models('unload', id, modelRoot);
    }
  }
  return result;
}

try {
  const result = run();
  if (result !== undefined) console.log(JSON.stringify(result, null, 2));
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
