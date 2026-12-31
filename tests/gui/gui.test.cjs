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
describe('interface', { concurrency: 6 }, () => {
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
    await page.getByRole('button', { name: 'SAVE AND ENTER' }).waitFor();
    await page.keyboard.type('hidden');
    assert.equal(await typed(page), '', 'the setup screen lets keys through to the hidden shell');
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

  // Shells in the order they were started, with what was typed into each.
  const shells = (page) => page.evaluate(() => window.__calls.filter(([name]) => name === 'attach_terminal_session').map(([, { sessionId }]) => ({
    id: sessionId,
    typed: window.__calls.filter(([name, args]) => name === 'write_to_terminal' && args.sessionId === sessionId).map(([, args]) => args.data).join(''),
  })));
  // The visible panes from left to right, top to bottom, as shares of the tab.
  const visiblePanes = (page) => page.locator('.terminal-container').evaluateAll((all) => all
    .filter((element) => element.offsetParent)
    .map((element) => {
      const tab = element.parentElement.getBoundingClientRect();
      const { left, top, width, height } = element.getBoundingClientRect();
      const share = (value) => Math.round(value * 100);
      return { left: share((left - tab.left) / tab.width), top: share((top - tab.top) / tab.height), width: share(width / tab.width), height: share(height / tab.height), active: element.dataset.pane === 'active' };
    })
    .sort((a, b) => a.left - b.left || a.top - b.top));
  const split = async (page, keys) => {
    const before = (await visiblePanes(page)).length;
    await page.keyboard.press(keys);
    await page.waitForFunction((count) => [...document.querySelectorAll('.terminal-container')].filter((element) => element.offsetParent).length === count, before + 1);
  };

  test('a split opens a shell in the same folder and gives it the keyboard', async () => {
    const page = await open();
    await moveShell(page, '/srv');
    await split(page, 'Control+Shift+D');
    await split(page, 'Control+Shift+S');
    assert.deepEqual(await visiblePanes(page), [
      { left: 0, top: 0, width: 50, height: 100, active: false },
      { left: 50, top: 0, width: 50, height: 50, active: false },
      { left: 50, top: 50, width: 50, height: 50, active: true },
    ]);
    assert.deepEqual((await calls(page, 'create_terminal_session')).slice(1).map(({ cwd }) => cwd), ['/srv', '/srv']);
    assert.deepEqual(await tabNames(page), ['TERM-1'], 'a split is not a new tab');

    await page.keyboard.type('three');
    await page.keyboard.press('Control+Shift+ArrowLeft');
    await page.keyboard.type('one');
    await page.keyboard.press('Control+Shift+ArrowRight');
    await page.keyboard.type('two');
    assert.deepEqual((await shells(page)).map(({ typed: text }) => text), ['one', 'two', 'three']);
    assert.deepEqual(page.failures, []);
    await page.close();
  });

  test('a new pane starts with its own size, not the size of the whole tab', async () => {
    const page = await open();
    await page.waitForTimeout(200);
    const [{ cols: full }] = await calls(page, 'resize_terminal');
    await split(page, 'Control+Shift+D');
    await page.waitForTimeout(300);
    const [first, second] = await shells(page);
    const sizes = (await calls(page, 'resize_terminal')).filter(({ sessionId }) => sessionId === second.id).map(({ cols }) => cols);
    assert.ok(sizes.every((cols) => cols > 20 && cols <= full / 2 + 1), `second pane was ${sizes} of ${full} columns`);
    const last = (await calls(page, 'resize_terminal')).filter(({ sessionId }) => sessionId === first.id).at(-1);
    assert.ok(last.cols <= full / 2 + 1, 'the first pane was not told about its new size');
    await page.close();
  });

  test('closing a pane keeps the other shell with its text, and closing the last one the tab', async () => {
    const page = await open();
    await page.getByRole('button', { name: '+ SHELL' }).click();
    await page.getByRole('tab', { name: 'TERM-2' }).waitFor();
    await split(page, 'Control+Shift+D');
    const [, second, third] = await shells(page);
    await page.evaluate((id) => window.__emit(`terminal-output-${id}`, 'KEEP-THIS'), second.id);
    await page.keyboard.press('Control+Shift+W');
    assert.deepEqual(await visiblePanes(page), [{ left: 0, top: 0, width: 100, height: 100, active: false }]);
    assert.deepEqual(await calls(page, 'close_terminal_session'), [{ sessionId: third.id }]);
    await page.locator('.xterm-rows', { hasText: 'KEEP-THIS' }).waitFor();
    await page.keyboard.type('x');
    assert.equal((await shells(page))[1].typed, 'x', 'the remaining shell has no keyboard');
    await page.keyboard.press('Control+Shift+W');
    assert.deepEqual(await tabNames(page), ['TERM-1']);
    await page.close();
  });

  test('typing exit closes only that pane', async () => {
    const page = await open();
    await split(page, 'Control+Shift+S');
    await page.waitForTimeout(1600);
    const [first] = await shells(page);
    await page.evaluate((id) => window.__emit(`terminal-closed-${id}`, 0), first.id);
    await page.waitForTimeout(200);
    assert.deepEqual(await visiblePanes(page), [{ left: 0, top: 0, width: 100, height: 100, active: false }]);
    assert.deepEqual(await tabNames(page), ['TERM-1']);
    assert.equal((await shells(page)).length, 2, 'a new shell was started although one was left');
    await page.close();
  });

  test('a click into a pane moves the keyboard and the file manager there', async () => {
    const page = await open();
    await split(page, 'Control+Shift+D');
    await moveShell(page, '/var/log');
    await page.waitForTimeout(100);
    const [first] = await shells(page);
    await page.evaluate((id) => window.__emit(`terminal-cwd-${id}`, '/srv'), first.id);
    await page.waitForTimeout(100);
    assert.equal((await calls(page, 'list_directory')).at(-1).path, '/var/log', 'a background pane moved the file manager');
    await page.locator('.terminal-container').first().click();
    await page.waitForTimeout(200);
    assert.deepEqual((await visiblePanes(page)).map(({ active }) => active), [true, false]);
    assert.equal((await calls(page, 'list_directory')).at(-1).path, '/srv');
    await page.keyboard.type('x');
    assert.equal((await shells(page))[0].typed, 'x');
    await page.close();
  });

  test('dragging the line between panes resizes them, a double click evens them out', async () => {
    const page = await open();
    await page.getByRole('button', { name: 'Split right' }).click();
    // The panels grow into place at start; measuring earlier misses the target.
    await page.waitForFunction(() => new DOMMatrix(getComputedStyle(document.querySelector('.panel-reveal .terminal-container').closest('.panel-reveal')).transform).a === 1);
    const line = page.getByRole('separator', { name: 'Resize panes' });
    const box = await line.boundingBox();
    const tab = await page.locator('.terminal-container').first().evaluate((element) => element.parentElement.getBoundingClientRect().toJSON());
    const listings = (await calls(page, 'list_directory')).length;
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await page.mouse.down();
    await page.mouse.move(tab.left + tab.width * 0.3, box.y + box.height / 2, { steps: 5 });
    await page.mouse.up();
    assert.deepEqual((await visiblePanes(page)).map(({ width }) => width), [30, 70]);
    assert.equal((await calls(page, 'list_directory')).length, listings, 'the file manager reloaded while dragging');
    await page.keyboard.type('x');
    assert.equal((await shells(page))[1].typed, 'x', 'dragging took the keyboard away');
    await line.dblclick();
    assert.deepEqual((await visiblePanes(page)).map(({ width }) => width), [50, 50]);
    await page.close();
  });

  test('panes stop splitting before they get unusable', async () => {
    const page = await open();
    for (let i = 0; i < 6; i += 1) {
      await page.keyboard.press('Control+Shift+D');
      await page.waitForTimeout(150);
    }
    const count = (await visiblePanes(page)).length;
    assert.ok(count >= 3 && count < 7, `${count} panes side by side`);
    for (const { cols } of (await calls(page, 'resize_terminal'))) assert.ok(cols >= 15, `a pane is ${cols} columns wide`);
    await page.close();
  });

  test('a held key splits once per shell, not once per repeat', async () => {
    const page = await open({ override: "create_terminal_session: async () => { await new Promise((done) => setTimeout(done, 400)); window.__n = (window.__n ?? 0) + 1; return `slow-${window.__n}`; }" });
    await page.keyboard.down('Control');
    await page.keyboard.down('Shift');
    for (let i = 0; i < 12; i += 1) await page.keyboard.down('D');
    for (const key of ['D', 'Shift', 'Control']) await page.keyboard.up(key);
    await page.waitForTimeout(1500);
    assert.equal((await visiblePanes(page)).length, 2);
    await page.close();
  });

  test('a split tab comes back after a restart with its layout and folders', async () => {
    const page = await open({ override: "detect_editor: () => 'nano'" });
    await moveShell(page, '/srv');
    await split(page, 'Control+Shift+D');
    await moveShell(page, '/var/log');
    await split(page, 'Control+Shift+S');
    await moveShell(page, '/opt');
    await page.keyboard.press('Control+Shift+ArrowUp');
    await savedTabs(page);
    const before = await visiblePanes(page);
    await restart(page);
    assert.deepEqual(await visiblePanes(page), before);
    assert.deepEqual((await calls(page, 'create_terminal_session')).map(({ cwd }) => cwd), ['/srv', '/var/log', '/opt']);
    assert.deepEqual(await tabNames(page), ['TERM-1']);
    await page.keyboard.type('x');
    assert.deepEqual((await shells(page)).map(({ typed: text }) => text), ['', 'x', '']);
    await page.close();
  });

  // Waits longer than the pause before open tabs are stored.
  const savedTabs = async (page) => {
    await page.waitForTimeout(1300);
    return page.evaluate(() => JSON.parse(localStorage.getItem('muthur-open-tabs')));
  };
  const restart = async (page) => {
    await page.reload();
    await page.getByRole('tab').first().waitFor({ timeout: 30_000 });
    await page.waitForTimeout(500);
  };
  const tabNames = (page) => page.locator('[aria-label="Sessions"] [role=tab]').evaluateAll((all) => all.map((tab) => tab.innerText.split(/\s/)[0]));
  const moveShell = async (page, folder) => {
    // Its prompt comes after the folder it was started in; an earlier move
    // would be overwritten by that.
    await page.locator('.terminal-container').last().locator('.xterm-rows', { hasText: 'tester:~$' }).waitFor({ state: 'attached' });
    const { sessionId } = (await calls(page, 'attach_terminal_session')).at(-1);
    await page.evaluate(([id, path]) => window.__emit(`terminal-cwd-${id}`, path), [sessionId, folder]);
  };

  test('after a restart the shells are in their folders and web tabs wait to be looked at', async () => {
    const page = await open();
    await moveShell(page, '/srv');
    await page.getByRole('button', { name: '+ WEB' }).click();
    await page.getByRole('textbox', { name: 'Address' }).fill('one.test');
    await page.getByRole('textbox', { name: 'Address' }).press('Enter');
    await page.getByRole('button', { name: '+ SHELL' }).click();
    await page.getByRole('tab', { name: 'TERM-3' }).waitFor();
    await moveShell(page, '/var/log');
    await page.getByRole('button', { name: 'TERM-1', exact: true }).click();
    await page.getByRole('button', { name: '+ SETTINGS' }).click();
    await savedTabs(page);

    await restart(page);
    assert.deepEqual(await tabNames(page), ['TERM-1', 'WEB-2', 'TERM-3']);
    assert.match(await activeTab(page), /TERM-1/);
    assert.deepEqual((await calls(page, 'create_terminal_session')).map(({ cwd }) => cwd), ['/srv', '/var/log']);
    assert.deepEqual(await calls(page, 'fetch_url_structured'), [], 'a page was loaded before anyone looked at it');
    assert.equal(await typed(page), '', 'something was typed into a shell');
    for (const { cols } of await calls(page, 'resize_terminal')) assert.ok(cols > 40, `a shell started ${cols} columns wide`);
    await page.keyboard.type('x');
    assert.equal(await typed(page), 'x', 'the shell on screen has no keyboard');

    await page.getByRole('button', { name: 'WEB-2', exact: true }).click();
    await page.getByRole('button', { name: 'Next page' }).waitFor();
    assert.deepEqual(await calls(page, 'fetch_url_structured'), [{ url: 'https://one.test' }]);
    assert.deepEqual(page.failures, []);
    await page.close();
  });

  test('an editor is not started again after a restart', async () => {
    const page = await open({ override: "detect_editor: () => 'nano'" });
    await page.evaluate(() => window.dispatchEvent(new CustomEvent('open-file', { detail: '/home/tester/notes.md' })));
    await page.getByRole('tab', { name: 'EDIT:notes.md' }).waitFor();
    assert.equal((await savedTabs(page)).tabs.length, 1);
    await restart(page);
    assert.deepEqual(await tabNames(page), ['TERM-1']);
    assert.equal(await typed(page), '');
    await page.close();
  });

  test('a shutdown that ends the shells first does not lose the tabs', async () => {
    const page = await open();
    await page.getByRole('button', { name: '+ SHELL' }).click();
    await page.getByRole('tab', { name: 'TERM-2' }).waitFor();
    await page.waitForTimeout(1600);
    await page.evaluate(() => {
      for (const [name, args] of window.__calls) if (name === 'attach_terminal_session') window.__emit(`terminal-closed-${args.sessionId}`, 129);
    });
    await page.waitForTimeout(300);
    await restart(page);
    assert.deepEqual(await tabNames(page), ['TERM-1', 'TERM-2']);
    await page.close();
  });

  test('closing the tab on screen after a restart shows another one', async () => {
    const page = await open();
    await page.getByRole('button', { name: '+ SHELL' }).click();
    await page.getByRole('button', { name: '+ SHELL' }).click();
    await page.getByRole('tab', { name: 'TERM-3' }).waitFor();
    await page.getByRole('button', { name: 'TERM-2', exact: true }).click();
    await savedTabs(page);
    await restart(page);
    await page.getByRole('button', { name: 'Close TERM-2' }).click();
    assert.match(await activeTab(page), /TERM-1/);
    assert.ok(await page.locator('.xterm-screen').first().isVisible(), 'the screen is empty');
    await page.close();
  });

  test('a shell opens even when nothing can be stored', async () => {
    const page = await open();
    await savedTabs(page);
    await page.addInitScript(() => {
      const { setItem } = Storage.prototype;
      Storage.prototype.setItem = function (key, value) {
        if (key === 'muthur-open-tabs') throw new DOMException('full', 'QuotaExceededError');
        setItem.call(this, key, value);
      };
    });
    await page.reload();
    await page.getByRole('tab', { name: 'TERM-1' }).waitFor({ timeout: 12_000 });
    await page.waitForTimeout(1300);
    assert.deepEqual(page.failures, []);
    await page.close();
  });

  test('saved tabs that break the start twice are left out', async () => {
    const page = await open();
    const tabs = [{ type: 'shell', folder: '/a' }, { type: 'shell', folder: '/b' }];
    await page.waitForTimeout(1300);
    await page.evaluate((value) => localStorage.setItem('muthur-open-tabs', JSON.stringify(value)), { tabs, active: 0, starts: 0 });
    await restart(page);
    assert.equal((await tabNames(page)).length, 2);
    await restart(page);
    assert.equal((await tabNames(page)).length, 2, 'one short run is not a failure yet');
    await restart(page);
    assert.deepEqual(await tabNames(page), ['TERM-1']);
    await page.close();
  });

  test('turning tab restore off deletes the list and keeps it off', async () => {
    const page = await open();
    await page.getByRole('button', { name: '+ SHELL' }).click();
    assert.equal((await savedTabs(page)).tabs.length, 2);
    await page.getByRole('button', { name: '+ SETTINGS' }).click();
    await page.getByRole('tab', { name: 'SYSTEM' }).click();
    await page.getByRole('button', { name: /^REOPEN TABS AT START/ }).click();
    await moveShell(page, '/srv');
    assert.equal(await savedTabs(page), null);
    await page.close();
  });

  test('starting from a folder opens a shell there next to the saved tabs', async () => {
    const page = await open({ override: "get_session_info: () => ({ user: 'tester', home: '/home/tester', launchFolder: '/work' })" });
    assert.equal((await calls(page, 'create_terminal_session'))[0].cwd, '/work');
    await moveShell(page, '/srv');
    await savedTabs(page);
    await restart(page);
    assert.deepEqual((await calls(page, 'create_terminal_session')).map(({ cwd }) => cwd), ['/srv', '/work']);
    assert.match(await activeTab(page), /TERM-2/);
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

  test('the page shows through the terminal, and spacing and scrollbar styles apply', async () => {
    const page = await open();
    const found = await page.evaluate(() => {
      const style = (selector) => getComputedStyle(document.querySelector(selector));
      const probe = document.createElement('div');
      probe.innerHTML = '<div class="space-y-2 p-4"><p>a</p><p>b</p></div><div class="scrollbar-thin"></div>';
      document.body.append(probe);
      const [spaced, thin] = probe.children;
      return {
        terminal: style('.xterm-scrollable-element').backgroundColor,
        padding: getComputedStyle(spaced).paddingTop,
        gap: spaced.children[1].offsetTop - spaced.children[0].offsetTop - spaced.children[0].offsetHeight,
        scrollbar: getComputedStyle(thin).scrollbarWidth,
      };
    });
    assert.equal(found.terminal, 'rgba(0, 0, 0, 0)', 'the terminal paints over the background');
    assert.equal(found.padding, '16px', 'the global reset beats the padding utilities');
    assert.equal(found.gap, 8, 'the global reset beats space-y');
    assert.equal(found.scrollbar, 'auto', 'scrollbar-width switches the styled scrollbar off');
    assert.deepEqual(page.failures, []);
    await page.close();
  });
});
