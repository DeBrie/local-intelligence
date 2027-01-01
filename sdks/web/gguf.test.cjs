// Opt in with LI_CHAT_MODEL, the local SmolLM2 135M Q4_K_M GGUF fixture.
const assert = require('node:assert/strict');
const { once } = require('node:events');
const { createReadStream, statSync } = require('node:fs');
const { createServer } = require('node:http');
const { join } = require('node:path');
const { test } = require('node:test');

const model = process.env.LI_CHAT_MODEL;
test(
  'GGUF streams, cancels and retries in Chrome',
  {
    skip: !model && 'Set LI_CHAT_MODEL to a trusted local GGUF',
    timeout: 180000,
  },
  async (t) => {
    const { chromium } = require('playwright-core');
    const files = new Map([
      ['/model.gguf', model],
      ['/wllama.js', require.resolve('@wllama/wllama/esm/index.js')],
      [
        '/wllama.wasm',
        require.resolve('@wllama/wllama/esm/single-thread/wllama.wasm'),
      ],
    ]);
    for (const name of require('./package.json').files)
      if (name.endsWith('.mjs')) files.set('/' + name, join(__dirname, name));
    for (const file of files.values()) assert.ok(statSync(file).isFile());
    const server = createServer((req, res) => {
      if (req.url === '/')
        return res
          .writeHead(200, {
            'Content-Type': 'text/html',
            'Content-Security-Policy': "connect-src 'self'",
          })
          .end('<!doctype html>');
      const file = files.get(req.url);
      if (!file) return res.writeHead(404).end();
      const type = file.endsWith('.wasm')
        ? 'application/wasm'
        : req.url === '/model.gguf'
          ? 'application/octet-stream'
          : 'text/javascript';
      res.writeHead(200, { 'Content-Type': type });
      createReadStream(file)
        .on('error', () => res.destroy())
        .pipe(res);
    });
    server.listen(0, '127.0.0.1');
    await once(server, 'listening');
    t.after(() => {
      server.close();
      server.closeAllConnections();
    });
    const browser = await chromium.launch({ channel: 'chrome' });
    t.after(() => browser.close());
    const page = await browser.newPage();
    await page.goto('http://127.0.0.1:' + server.address().port);
    const result = await page.evaluate(async () => {
      const { openGgufChat } = await import('/index.mjs');
      const { Wllama } = await import('/wllama.js');
      const runtime = new Wllama({
        'single-thread/wllama.wasm': location.origin + '/wllama.wasm',
      });
      const blob = await (await fetch('/model.gguf')).blob();
      const chat = await openGgufChat(blob, runtime);
      const generate = (onDelta) =>
        chat.generate('What is the capital of France?', {
          maxTokens: 12,
          onDelta,
        });
      let text,
        retry,
        cancelled,
        callbacks = 0,
        stream = '';
      try {
        text = (
          await generate((part) => {
            stream += part;
          })
        ).text;
        try {
          await generate(() => {
            callbacks++;
            return false;
          });
        } catch (error) {
          cancelled = error.name;
        }
        retry = (await generate()).text;
      } finally {
        await chat.close();
      }
      const closed = await generate().then(
        () => false,
        () => true,
      );
      return { text, stream, cancelled, callbacks, retry, closed };
    });
    assert.ok(result.text.trim());
    assert.equal(result.stream, result.text);
    assert.equal(result.cancelled, 'AbortError');
    assert.equal(result.callbacks, 1);
    assert.ok(result.retry.trim());
    assert.ok(result.closed);
  },
);
