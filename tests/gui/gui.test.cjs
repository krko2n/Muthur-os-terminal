// Drives the built interface (dist/) in a browser with a stand-in backend.
// Each test is a bug that once shipped. Run with: npm run build && npm run test:gui
// Playwright is not a dependency of the app; see tests/README.md.
const { after, before, describe, test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const http = require('node:http');
const path = require('node:path');
const { chromium } = require('playwright');

const DIST = path.join(__dirname, '../../dist');
const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.json': 'application/json' };

let browser;
let server;
let origin;

before(async () => {
  assert.ok(fs.existsSync(path.join(DIST, 'index.html')), 'dist/ is missing: run npm run build first');
  server = http.createServer((request, response) => {
    const file = path.join(DIST, decodeURIComponent(new URL(request.url, 'http://x').pathname));
    const target = file.endsWith(path.sep) ? path.join(file, 'index.html') : file;
    if (!target.startsWith(DIST) || !fs.existsSync(target)) return response.writeHead(404).end();
    response.writeHead(200, { 'Content-Type': TYPES[path.extname(target)] ?? 'application/octet-stream' });
    return fs.createReadStream(target).pipe(response);
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  origin = `http://127.0.0.1:${server.address().port}/`;
  browser = await chromium.launch();
});

after(async () => {
  await browser?.close();
  server?.close();
  server?.closeAllConnections();
});

/** Opens the interface past the boot sequence. */
async function open({ settings = {}, override = '' } = {}) {
  const page = await browser.newPage({ viewport: { width: 1600, height: 900 } });
  page.setDefaultTimeout(8000);
  page.failures = [];
  page.on('pageerror', (error) => page.failures.push(error.message));
  await page.addInitScript({ path: path.join(__dirname, 'backend-stub.js') });
  await page.addInitScript(`window.__override = {${override}};`);
  await page.addInitScript((value) => {
    localStorage.setItem('muthur-interface-settings', JSON.stringify(value));
  }, { firstRunComplete: true, bootPreset: 'silent', audioEnabled: false, ...settings });
  await page.goto(origin);
  await page.getByRole('tab', { name: 'TERM-1' }).waitFor({ timeout: 30_000 });
  return page;
}

const calls = (page, command) => page.evaluate((name) => window.__calls.filter(([called]) => called === name).map(([, args]) => args), command);
const activeTab = (page) => page.locator('[aria-label="Sessions"] [aria-selected="true"]').innerText();
const palette = (page) => page.getByRole('dialog', { name: 'Command palette' });
const typed = async (page) => (await calls(page, 'write_to_terminal')).map(({ data }) => data).join('');

// Every test has its own page, so they can share the machine.
describe('interface', { concurrency: 4 }, () => {
  test('keys typed into the shell reach it and light up on the keyboard panel', async () => {
    const page = await open();
    await page.keyboard.down('a');
    await page.locator('.edex-key-active', { hasText: 'A' }).waitFor();
    await page.keyboard.up('a');
    assert.equal(await typed(page), 'a');
    assert.deepEqual(page.failures, []);
    await page.close();
  });

  test('shortcuts work while the shell has the focus, and leave Ctrl+K to it', async () => {
    const page = await open();
    await page.keyboard.press('Control+Shift+T');
    await page.getByRole('tab', { name: 'TERM-2' }).waitFor();
    await page.keyboard.press('Control+Tab');
    assert.match(await activeTab(page), /TERM-1/);
    await page.keyboard.press('Control+k');
    assert.equal(await palette(page).count(), 0);
    assert.equal(await typed(page), '\x0b');
    await page.keyboard.press('F1');
    await palette(page).waitFor();
    await page.close();
  });

  test('a shell in a background tab keeps its size', async () => {
    const page = await open();
    await page.getByRole('button', { name: '+ SHELL' }).click();
    await page.getByRole('tab', { name: 'TERM-2' }).waitFor();
    await page.waitForTimeout(300);
    for (const { cols } of await calls(page, 'resize_terminal')) assert.ok(cols > 40, `a shell was resized to ${cols} columns`);
    await page.close();
  });

  test('going back to the shell gives it the keyboard', async () => {
    const page = await open({ settings: { firstRunComplete: false } });
    await page.getByRole('button', { name: 'SAVE AND ENTER' }).click();
    await page.keyboard.type('ls');
    await page.waitForFunction(() => window.__calls.filter(([name]) => name === 'write_to_terminal').length === 2);
    assert.equal(await typed(page), 'ls');
    await page.close();
  });

  test('the setup tab shows which theme is selected, and its name stays readable', async () => {
    const page = await open({ settings: { firstRunComplete: false } });
    const look = (name) => page.getByRole('button', { name, exact: true }).evaluate((tile) => {
      const { borderColor, color } = getComputedStyle(tile);
      return { borderColor, color, background: getComputedStyle(document.body).backgroundColor };
    });
    await page.getByRole('button', { name: 'GREY OPS', exact: true }).waitFor();
    assert.notEqual((await look('MOTHER')).borderColor, (await look('GREY OPS')).borderColor, 'the default theme is not marked');
    // The pointer stays on the tile, as it does after a real click.
    await page.getByRole('button', { name: 'GREY OPS', exact: true }).click();
    const selected = await look('GREY OPS');
    assert.notEqual(selected.borderColor, (await look('MOTHER')).borderColor, 'the chosen theme is not marked');
    const brightness = (colour) => Math.max(...colour.match(/[\d.]+/g).slice(0, 3).map(Number));
    assert.ok(brightness(selected.color) > 120, `the name is ${selected.color} on ${selected.background}`);
    await page.close();
  });

  test('leaving the last shell starts a new one', async () => {
    const page = await open();
    await page.waitForTimeout(1600);
    const [{ sessionId }] = await calls(page, 'attach_terminal_session');
    await page.evaluate((id) => window.__emit(`terminal-closed-${id}`, 0), sessionId);
    await page.getByRole('tab', { name: 'TERM-2' }).waitFor();
    assert.equal(await page.getByRole('tab', { name: 'TERM-1' }).count(), 0);
    await page.close();
  });

  test('files open in their own folder, and the tab closes with the editor', async () => {
    const page = await open({ override: "detect_editor: () => 'nano'" });
    // A tab in between: closing the editor must lead back to the shell.
    await page.getByRole('button', { name: '+ SETTINGS' }).click();
    await page.getByRole('button', { name: 'TERM-1', exact: true }).click();
    await page.evaluate(() => window.dispatchEvent(new CustomEvent('open-file', { detail: "/home/tester/it's/a b.md" })));
    await page.getByRole('tab', { name: 'EDIT:a b.md' }).waitFor();
    await page.waitForFunction(() => window.__calls.some(([name]) => name === 'write_to_terminal'));
    assert.equal(await typed(page), "exec nano -- '/home/tester/it'\\''s/a b.md'\r");
    assert.equal((await calls(page, 'create_terminal_session')).at(-1).cwd, "/home/tester/it's");
    const { sessionId } = (await calls(page, 'attach_terminal_session')).at(-1);
    await page.evaluate((id) => window.__emit(`terminal-closed-${id}`, 0), sessionId);
    await page.waitForFunction(() => document.querySelectorAll('[aria-label="Sessions"] [role=tab]').length === 2);
    assert.match(await activeTab(page), /TERM-1/);
    await page.close();
  });

  test('a shell that cannot start says why and can be retried', async () => {
    const page = await browser.newPage({ viewport: { width: 1600, height: 900 } });
    await page.addInitScript({ path: path.join(__dirname, 'backend-stub.js') });
    await page.addInitScript(`
      let broken = true;
      window.__override = { create_terminal_session: () => { if (broken) { broken = false; throw 'no pty left'; } return 'shell-x'; } };
      localStorage.setItem('muthur-interface-settings', JSON.stringify({ firstRunComplete: true, bootPreset: 'silent', audioEnabled: false }));`);
    await page.goto(origin);
    await page.getByText('no pty left').waitFor({ timeout: 30_000 });
    await page.getByRole('button', { name: 'TRY AGAIN' }).click();
    await page.getByRole('tab', { name: 'TERM-1' }).waitFor();
    await page.close();
  });

  test('a fullscreen game leaves the shells alone', async () => {
    const page = await open();
    await page.getByRole('button', { name: 'VOID CARDS' }).click();
    await page.getByText('PRESS ANY KEY OR CLICK TO START').click();
    await page.keyboard.press('h');
    await page.getByRole('button', { name: 'FULLSCREEN', exact: true }).click();
    await page.keyboard.press('Escape');
    await page.getByRole('tab', { name: 'TERM-1' }).getByRole('button', { name: 'TERM-1', exact: true }).click();
    assert.ok(await page.locator('.xterm-screen').isVisible(), 'the shell is gone');
    assert.match(await page.evaluate(() => localStorage.getItem('muthur-game-memory')), /"plays":1/);
    await page.close();
  });

  test('web tabs load on Enter only, follow links and keep their own page', async () => {
    const page = await open();
    await page.getByRole('button', { name: '+ WEB' }).click();
    const address = page.getByRole('textbox', { name: 'Address' });
    await address.pressSequentially('one.test');
    assert.deepEqual(await calls(page, 'fetch_url_structured'), []);
    await address.press('Enter');
    await page.getByRole('button', { name: 'Next page' }).click();
    await page.waitForFunction(() => window.__calls.filter(([name]) => name === 'fetch_url_structured').length === 2);
    assert.deepEqual(await calls(page, 'fetch_url_structured'), [{ url: 'https://one.test' }, { url: 'https://next.test/' }]);

    await page.getByRole('button', { name: '+ WEB' }).click();
    await address.fill('two.test');
    await address.press('Enter');
    await page.getByRole('button', { name: 'WEB-2', exact: true }).click();
    assert.equal(await address.inputValue(), 'https://next.test/');
    await page.close();
  });

  test('keyboard layout and bookmarks survive a restart', async () => {
    const page = await open({ settings: { keyboardLayout: 'de-DE', bookmarks: [{ id: 'x', label: 'MYMARK', url: 'https://my.test' }] } });
    assert.equal(await page.getByRole('combobox', { name: 'Keyboard layout' }).inputValue(), 'de-DE');
    await page.locator('.edex-key', { hasText: 'Ü' }).or(page.locator('.edex-key', { hasText: 'ü' })).first().waitFor();
    await page.getByRole('button', { name: '+ WEB' }).click();
    await page.getByRole('button', { name: 'MYMARK' }).waitFor();
    await page.close();
  });

  test('the palette can reopen the first-run setup', async () => {
    const page = await open();
    await page.keyboard.press('F1');
    await page.keyboard.type('setup');
    await page.keyboard.press('Enter');
    await page.getByText('OPERATOR CONFIGURATION').waitFor();
    await page.close();
  });

  test('the file manager explains a folder it may not open and shows big ones at once', async () => {
    const page = await open({
      override: `list_directory: ({ path }) => {
        if (path === '/etc') throw 'File manager access is limited to your home';
        return Array.from({ length: 400 }, (_, i) => ({ name: 'file' + i, path: path + '/file' + i, is_dir: false, size: 1, modified: 1 }));
      }`,
    });
    await page.waitForTimeout(900);
    const hidden = await page.locator('.file-entry').evaluateAll((all) => all.filter((item) => getComputedStyle(item).opacity < 0.9).length);
    assert.equal(hidden, 0, `${hidden} of 400 files are still invisible`);
    await page.evaluate(() => window.dispatchEvent(new CustomEvent('cwd-change', { detail: '/etc' })));
    await page.getByText('limited to your home').waitFor();
    await page.close();
  });

  test('every settings tab opens, and the power menu waits before it acts', async () => {
    const page = await open();
    await page.getByRole('button', { name: '+ SETTINGS' }).click();
    for (const name of ['LAYOUT', 'SYSTEM', 'OFFLINE', 'GAMES', 'NOTES + KEYS', 'STYLE']) {
      await page.getByRole('tab', { name }).click();
      await page.getByRole('tabpanel').locator('h3').first().waitFor();
    }
    await page.getByRole('tab', { name: 'SYSTEM' }).click();
    await page.getByRole('button', { name: /^POWER/ }).click();
    await page.getByRole('button', { name: /^POWER OFF/ }).click();
    await page.waitForTimeout(1200);
    assert.deepEqual(await calls(page, 'power_action'), [], 'powered off without a countdown');
    await page.keyboard.press('Escape');
    await page.waitForTimeout(5000);
    assert.deepEqual(await calls(page, 'power_action'), [], 'cancel did not cancel');
    assert.deepEqual(page.failures, []);
    await page.close();
  });
});
