// Run against a built site on loopback. Model tests need the SDK's dog and speech fixtures.
const { chromium } = require('../../sdks/web/node_modules/playwright-core');
const { resolve } = require('node:path');
const assert = require('node:assert/strict');
const url = process.argv[2] || 'http://127.0.0.1:8036/';
const fixtures = resolve(__dirname, '../../dist/parity');

async function main() {
  const browser = await chromium.launch({
    channel: 'chrome',
    args: [
      '--use-fake-ui-for-media-stream',
      '--use-fake-device-for-media-stream',
      '--use-file-for-fake-audio-capture=' + resolve(fixtures, 'audio/jfk.wav'),
    ],
  });
  try {
    const context = await browser.newContext({
      viewport: { width: 1440, height: 960 },
    });
    const page = await context.newPage();
    page.setDefaultTimeout(90000);
    const errors = [];
    const requests = [];
    page.on('pageerror', (e) => {
      errors.push(e.message);
      console.error(e.message);
    });
    page.on('console', (msg) => {
      if (msg.type() === 'error') console.error(msg.text().slice(0, 200));
    });
    page.on('request', (req) => requests.push(req.url()));
    await page.goto(url);
    const select = (mode) => page.click('[data-mode="' + mode + '"]');
    const read = (id) => page.textContent('#' + id);
    const shot = async (name) => {
      if (process.env.SHOTS)
        await page.screenshot({
          path: resolve(process.env.SHOTS, name + '.png'),
        });
    };
    await shot('desktop');
    for (const width of [390, 820, 1280]) {
      await page.setViewportSize({ width, height: 900 });
      for (const mode of [
        'chat',
        'pii',
        'documents',
        'voice',
        'vision',
        'benchmark',
      ]) {
        await select(mode);
        assert.equal(
          await page.evaluate(() => document.documentElement.scrollWidth),
          width,
          mode,
        );
        if (width === 390 && mode === 'chat') await shot('mobile');
      }
    }
    await select('pii');
    await page.fill('#raw', '<b>hello</b> me@example.org');
    assert.equal(await read('masked'), '<b>hello</b> [EMAIL]');
    assert.equal(await page.locator('#marked b').count(), 0);
    assert.ok(!requests.some((r) => /onnx|wasm|inference.mjs/.test(r)));
    await select('chat');
    await page.click('#load');
    await select('pii');
    assert.equal(await read('execution'), 'JavaScript');
    assert.equal(await read('size'), 'No download');
    for (const mode of ['chat', 'documents', 'benchmark', 'vision', 'voice']) {
      await context.setOffline(false);
      await select(mode);
      await page.click('#load');
      await page.waitForFunction(() =>
        ['Ready', 'Error'].includes(
          document.querySelector('#state').textContent,
        ),
      );
      assert.equal(
        await read('state'),
        'Ready',
        mode + ' ' + (await read('notice')),
      );
      assert.equal(await read('percent'), '100%');
      assert.match(await read('memory'), /MB/);
      await context.setOffline(true);
      const before = requests.length;
      if (mode === 'chat') {
        await page.fill('#chat-input', 'What is the capital of France?');
        await page.click('#chat .run');
        await page.waitForFunction(
          () =>
            document.querySelector('.assistant')?.textContent &&
            document.querySelector('#state').textContent === 'Running',
        );
      } else if (mode === 'documents') {
        await page.setInputFiles('#document-file', {
          name: 'sample.md',
          mimeType: 'text/markdown',
          buffer: Buffer.from(
            'The capital of France is Paris. Ask sam@example.org.',
          ),
        });
        await page.waitForFunction(() =>
          document.querySelector('#draft').value.includes('[EMAIL]'),
        );
        await page.fill(
          '#draft',
          'The capital of France is Paris. Edited by [EMAIL].',
        );
        await page.fill('#doc-input', 'What is the capital of France?');
        await page.click('#documents .run');
      } else if (mode === 'benchmark') {
        await page.click('#bench');
      } else if (mode === 'vision') {
        await page.setInputFiles('#photo', resolve(fixtures, 'vision/dog.jpg'));
        await page.fill('#image-input', 'What animal is in the image?');
        await page.click('#vision .run');
      } else {
        await page.click('#record');
        await page.getByText('Stop recording', { exact: true }).waitFor();
        await page.waitForTimeout(5000);
        await page.click('#record');
      }
      await page.waitForFunction(
        () => document.querySelector('#state').textContent === 'Ready',
      );
      const output = await page.locator('#' + mode).innerText();
      console.log(mode, await read('speed'), output.slice(-220));
      assert.notEqual(await read('speed'), '—', await read('notice'));
      if (mode === 'chat')
        assert.match(await page.locator('.assistant').innerText(), /paris/i);
      if (mode === 'documents') {
        assert.match(await read('passages'), /Paris. Edited by/);
        assert.doesNotMatch(await read('passages'), /sam@/);
      }
      if (mode === 'vision')
        assert.match(await read('caption'), /dog|retriever|puppy/i);
      if (mode === 'voice') assert.ok(await page.isVisible('#replay'));
      if (mode === 'benchmark') assert.match(await read('timing'), /Median/);
      assert.deepEqual(
        requests.slice(before).filter((r) => r.startsWith('http')),
        [],
      );
      await shot(mode);
    }
    assert.ok(
      requests.every(
        (r) =>
          !r.startsWith('http') || new URL(r).origin === new URL(url).origin,
      ),
    );
    assert.deepEqual(errors, []);
  } finally {
    await browser.close();
  }
}
main().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
