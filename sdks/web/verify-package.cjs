// Create a distributable, install in an empty project, and load from that project.
const { execFileSync } = require('node:child_process');
const { mkdtempSync, mkdirSync, writeFileSync, rmSync } = require('node:fs');
const { join } = require('node:path');
const { tmpdir } = require('node:os');
const assert = require('node:assert/strict');
const out = join(__dirname, 'dist');
mkdirSync(out, { recursive: true });
const [packed] = JSON.parse(
  execFileSync(
    'npm',
    ['pack', '--json', '--ignore-scripts', '--pack-destination', out],
    { cwd: __dirname, encoding: 'utf8' },
  ),
);
const archive = join(out, packed.filename);
const names = packed.files.map((file) => file.path);
assert.deepEqual(
  names.sort(),
  [
    ...require('./package.json').files,
    'package.json',
    'README.md',
    'LICENSE',
  ].sort(),
);
const cwd = mkdtempSync(join(tmpdir(), 'li-web-consumer-'));
try {
  writeFileSync(
    join(cwd, 'package.json'),
    JSON.stringify({ private: true, type: 'module' }),
  );
  execFileSync(
    'npm',
    [
      'install',
      '--offline',
      '--no-fund',
      '--no-audit',
      '--ignore-scripts',
      '--no-package-lock',
      archive,
      'onnxruntime-web@1.23.2',
    ],
    { cwd, stdio: 'inherit' },
  );
  const root = join(cwd, 'node_modules/@local-intelligence/web');
  execFileSync(
    process.execPath,
    [
      '--input-type=module',
      '-e',
      `
    import assert from 'node:assert/strict';
    import * as sdk from '@local-intelligence/web';
    for (const method of ['openGraph','openChat','openMiniLM','openClassifier','openTranscriber','openKokoro','openVisionLanguage','voiceTurn','detectPII','redactPII','reviewDocument','documentPassages']) assert.equal(typeof sdk[method],'function');
    await assert.rejects(sdk.openGraph(new Uint8Array()), /ONNX bytes/);
  `,
    ],
    { cwd, stdio: 'inherit' },
  );
  writeFileSync(
    join(cwd, 'consumer.ts'),
    `
    import * as runtime from 'onnxruntime-web/webgpu';
    import {openChat,openMiniLM} from '@local-intelligence/web';
    export async function ask(bytes:Uint8Array, tokenizer:unknown, model:Uint8Array, vocabulary:string) {
      const chat=await openChat(bytes,tokenizer,{runtime});
      const index=await openMiniLM(model,vocabulary,{runtime});
      const answer=await index.answer('Where?',{chat,onCitation:c=>c.marker==='[1]',onDelta:delta=>delta.length>0});
      await chat.close();
      await index.close();
      return answer.sources[0]?.text;
    }
  `,
  );
  execFileSync(
    process.execPath,
    [
      require.resolve('typescript/bin/tsc'),
      '--noEmit',
      '--strict',
      '--skipLibCheck',
      'false',
      '--target',
      'es2022',
      '--module',
      'esnext',
      '--moduleResolution',
      'bundler',
      'consumer.ts',
    ],
    { cwd, stdio: 'inherit' },
  );
  if (process.argv.includes('--browser')) {
    execFileSync(process.execPath, [join(__dirname, 'browser.test.cjs')], {
      cwd,
      stdio: 'inherit',
      env: { ...process.env, SDK_WEB_DIR: root },
    });
  }
  console.log('Clean consumer verified', archive, packed.size + ' bytes');
} finally {
  rmSync(cwd, { recursive: true, force: true });
}
