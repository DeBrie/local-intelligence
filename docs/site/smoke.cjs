// Exercise the deployed site in an isolated browser context with sample data.
const { chromium } = require('../../sdks/web/node_modules/playwright-core');
const assert = require('node:assert/strict');

async function main() {
  const browser = await chromium.launch({ channel: 'chrome', headless: true });
  try {
    for (const width of [390, 1280]) {
      const context = await browser.newContext({
        viewport: { width, height: 844 },
      });
      const page = await context.newPage();
      const errors = [];
      page.on('pageerror', (error) => errors.push(error.message));
      const response = await page.goto(
        process.argv[2] || 'https://debrie.github.io/local-intelligence/',
      );
      assert.equal(response.status(), 200);
      await context.setOffline(true);
      const examples = page.locator('[data-query]');
      assert.equal(await examples.count(), 4);
      for (const [index, target] of [2, 1, 3, null].entries()) {
        await examples.nth(index).click();
        assert.equal(
          await page.textContent('#status'),
          target ? 'Top passage' : 'No match',
        );
        assert.equal(await page.isVisible('#citation'), !!target);
        if (target) {
          await page.click(target === 1 ? '#next' : '#prev');
          await page.click('#citation');
          assert.equal(
            await page.textContent('#page-count'),
            'Page ' + target + ' of 3',
          );
        }
      }
      await page.click('#edit');
      await page.fill('#p2', 'The cranberry ticket costs £6.');
      await page.click('#apply');
      await page.fill('#question', 'cranberry');
      assert.match(await page.textContent('#quote'), /£6/);
      await page.click('#edit');
      await page.click('#restore');
      await page.click('#apply');
      assert.equal(await page.textContent('#status'), 'No match');
      assert.deepEqual(errors, []);
      console.log(
        width,
        'passed all offline searches, citations, edit and reset',
      );
      await context.close();
    }
  } finally {
    await browser.close();
  }
}
main().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
