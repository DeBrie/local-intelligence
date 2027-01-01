// Exercise the deployed site in an isolated browser context with sample data.
const { chromium } = require('playwright-core');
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
      for (const [lang, file] of Object.entries({
        python: 'guide.py',
        node: 'guide.cjs',
        mobile: 'guide.ts',
      })) {
        await page.click('[data-lang="' + lang + '"]');
        assert.equal(await page.textContent('#file'), file);
        assert.equal(new URL(page.url()).searchParams.get('lang'), lang);
      }
      await context.setOffline(false);
      await page.reload();
      assert.equal(await page.textContent('#file'), 'guide.ts');
      await page.click('nav a[href="./explore.html"]');
      await page.waitForSelector('#catalogue article');
      assert.ok(
        await page.evaluate(
          () => document.documentElement.scrollWidth <= innerWidth,
        ),
      );
      for (const app of ['documents', 'studio', 'voice']) {
        const [download] = await Promise.all([
          page.waitForEvent('download'),
          page.click('a[href="./downloads/' + app + '.zip"]'),
        ]);
        assert.equal(await download.failure(), null);
      }
      await context.setOffline(true);
      await page.selectOption('#task', 'chat');
      await page.selectOption('#budget', '150');
      assert.equal(await page.locator('#catalogue article').count(), 1);
      await page.click('#catalogue summary');
      assert.match(
        await page.textContent('#catalogue details'),
        /setup smollm2-135m/,
      );
      await page.fill('#filter', 'missing');
      assert.match(await page.textContent('#count'), /No matches/);
      await page.selectOption('#metric', 'matches');
      assert.match(await page.textContent('#bars'), /9 \/ 12/);
      assert.deepEqual(errors, []);
      console.log(
        width,
        'passed offline searches, edits, languages, downloads, catalogue and charts',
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
