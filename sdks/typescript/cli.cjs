#!/usr/bin/env node
'use strict';
const { mkdtempSync, rmSync } = require('node:fs');
const { tmpdir } = require('node:os');
const { join, resolve } = require('node:path');
const { parseArgs } = require('node:util');
const { execute } = require('./');

const usage = [
  'local-intelligence demo',
  'local-intelligence list',
  'local-intelligence setup <documents|defaults|operation|model-id> [--root ./models] [--dry-run | --offline]',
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
      'dry-run': { type: 'boolean' },
      offline: { type: 'boolean' },
      help: { type: 'boolean', short: 'h' },
    },
  });
  const [command, profile] = positionals;
  if (values.help || (!command && !Object.keys(values).length)) {
    console.log(usage);
    return;
  }
  if (positionals.length === 1 && !Object.keys(values).length) {
    if (command === 'demo') return demo();
    if (command === 'list') return execute({ op: 'model.list' });
  }
  if (
    command !== 'setup' ||
    positionals.length !== 2 ||
    (values['dry-run'] && values.offline) ||
    values.root?.trim() === ''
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
  return execute({
    op,
    profile,
    modelRoot: resolve(values.root ?? 'models'),
    mode: values.offline ? 'verify' : 'download',
  });
}

try {
  const result = run();
  if (result !== undefined) console.log(JSON.stringify(result, null, 2));
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
