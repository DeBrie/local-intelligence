// Optional, isolated UI test. Uses a fresh in-memory fleet, no external origins.
const assert = require('node:assert/strict');
const { randomBytes } = require('node:crypto');
const { once } = require('node:events');
const { test } = require('node:test');

test('admin console signs in, stages a rollout, restores a policy and locks', async (t) => {
  const { chromium } = require('playwright-core');
  const { createFleet } = await import('./server.mjs');
  const { fleet } = await import('./client.mjs');
  const key = randomBytes(32).toString('base64url');
  const service = createFleet({ database: ':memory:', adminToken: key });
  service.listen(0, '127.0.0.1');
  await once(service, 'listening');
  t.after(() => service.close());
  const origin = 'http://127.0.0.1:' + service.address().port;
  const admin = fleet(origin, key);
  const device = await admin.enroll();
  await admin.rollout({ modelIds: ['minilm-onnx'] });
  await fleet(origin, device.token).sync({
    modelRoot: 'test',
    telemetry: true,
    execute: ({ op }) =>
      op === 'device'
        ? {
            platform: 'ios',
            architecture: 'aarch64',
            cpuThreads: 6,
            simd: true,
          }
        : [{ id: 'minilm-onnx', verified: true }],
  });
  const browser = await chromium.launch({ channel: 'chrome', headless: true });
  t.after(() => browser.close());
  const page = await browser.newPage();
  page.setDefaultTimeout(10000);
  const errors = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.route('**/*', (route) =>
    new URL(route.request().url()).origin === origin
      ? route.continue()
      : route.abort(),
  );
  await page.goto(origin);
  await page.fill('#token', device.token);
  await page.click('#login button');
  await page.getByText('Admin token rejected.').waitFor();
  await page.fill('#token', key);
  await page.click('#login button');
  await page.locator('#comparison tbody').waitFor();
  assert.equal(await page.textContent('#ready'), '1');
  assert.equal(await page.textContent('#sharing'), '1');
  assert.match(await page.textContent('#hardware'), /ios/);
  assert.equal(await page.inputValue('#token'), '');
  for (const width of [390, 1280]) {
    await page.setViewportSize({ width, height: 844 });
    assert.equal(
      await page.evaluate(
        () => document.documentElement.scrollWidth <= innerWidth,
      ),
      true,
    );
  }
  await page.click('#open');
  await page.selectOption('#models', ['pp-ocrv4']);
  await page.fill('#percent', '20');
  await page.click('#apply');
  await page.getByRole('button', { name: 'Restore version 2' }).waitFor();
  assert.equal((await admin.history())[0].percent, 20);
  await page.getByRole('button', { name: 'Restore version 1' }).click();
  await page.click('#apply');
  await page.getByRole('button', { name: 'Restore version 3' }).waitFor();
  assert.deepEqual(await fleet(origin, device.token).assignment(), {
    version: 3,
    modelIds: ['minilm-onnx'],
  });
  await page.click('#logout');
  assert.equal(await page.isVisible('#console'), false);
  assert.equal((await page.content()).includes(device.id), false);
  assert.equal(
    await page.evaluate(() => localStorage.length + sessionStorage.length),
    0,
  );
  assert.deepEqual(errors, []);
});
