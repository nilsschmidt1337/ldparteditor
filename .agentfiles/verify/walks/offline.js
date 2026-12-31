// Without a net after the first visit, installing, and what is said if the program can't start. How a newer version
// takes over is in `versions`.
// proves: RND-106 RND-106a WRK-006 RND-104
async (page, url, pictures, start) => {
  // The program takes its time here, so that the start can be seen.
  let go; const held = new Promise((done) => (go = done));
  await page.goto(url + 'icon.svg'); await page.evaluate(async () => { for (const each of await navigator.serviceWorker.getRegistrations()) await each.unregister(); });
  await page.route('**/web_bg.wasm', async (route) => { await held; await route.continue(); });
  const visit = start(); await page.getByRole('status').getByText('Starting…').waitFor(); await page.screenshot({ path: pictures + '/offline-start.png' });
  go(); const { check, same, until, ready, find, text, stored, done } = await visit; await page.unroute('**/web_bg.wasm');
  // Old files can't come together with new ones, as a folder with the name of their content has all of them.
  same('one version of everything', await page.evaluate(() => {
    const files = performance.getEntriesByType('resource').map(({ name }) => name.replace(new URL('.', location.href).href, '/').split('#')[0]).filter((name) => /\.(js|css|wasm|woff2)$|icons\.svg$/.test(name) && name !== '/sw.js');
    return [...new Set(files.map((name) => name.replace(/^\/page-[0-9a-f]{16}\/.*/, 'its folder')))];
  }), ['its folder']);
  check('the start text is gone', await page.locator('#start').count() === 0);
  await page.evaluate(() => navigator.serviceWorker.ready);

  // A part of the library is looked at once, so it is kept.
  await page.keyboard.press('Control+k'); await page.getByRole('combobox', { name: 'Search' }).fill('3005'); await page.getByRole('option', { name: 'Brick 1 x 1 3005.dat' }).click();
  await page.getByRole('tab', { name: '3005.dat', exact: true }).waitFor(); await page.waitForTimeout(800); await page.getByRole('button', { name: 'Close 3005.dat' }).click();

  await page.context().setOffline(true);
  await page.goto(url); await ready();
  await page.keyboard.press('Alt+n'); await page.getByLabel('File name').fill('wall'); await page.keyboard.press('Enter');
  await page.locator('.cm-content').click(); await page.keyboard.press('Control+End'); await page.keyboard.type('\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3005.dat'); await page.keyboard.press('Control+s');
  await until('saved without a net', async () => (await stored())['projects/My parts/parts/wall.dat']?.includes('3005.dat'), true);
  await page.waitForTimeout(500); await page.screenshot({ path: pictures + '/offline-edit.png' });
  // A tool needs the worker beside the page, which is a file of its own.
  await page.goto(url + '?open=wall.dat'); await page.getByRole('tab', { name: 'wall.dat', exact: true }).waitFor(); check('opened by its address', (await text()).includes('3005.dat'));
  same('all files of the page are kept', await page.evaluate(async () => {
    const name = (await caches.keys()).find((name) => name.startsWith('page ')), kept = await (await caches.open(name)).keys();
    return ['index.html', 'page.js', 'worker.js', 'web_bg.wasm', 'icons.svg'].filter((file) => !kept.some(({ url }) => url.endsWith('/' + file)));
  }), []);
  await page.context().setOffline(false);

  // Nothing is promised that the device has no space for.
  await page.evaluate(() => (Cache.prototype.put = () => Promise.reject(new DOMException('no space', 'QuotaExceededError'))));
  await find('Keep the whole library'); await page.getByRole('status').getByText("The library isn't complete yet: There is no space left on this device").waitFor();
  check('nothing got lost', 'projects/My parts/parts/wall.dat' in await stored());

  // It can be installed: a manifest with everything a browser wants.
  const manifest = await page.evaluate(async () => (await fetch(document.querySelector('link[rel=manifest]').href)).json());
  same('the name', manifest.name, await page.title()); same('icons', await Promise.all(manifest.icons.map(async ({ src }) => (await page.request.get(url + src)).ok())), [true, true, true]);
  // Only Chrome tells.
  if (page.context().browser().browserType().name() === 'chromium') {
    const cdp = await page.context().newCDPSession(page); same('the browser would install it', (await cdp.send('Page.getInstallabilityErrors')).installabilityErrors.map((error) => error.errorId).filter((error) => error !== 'in-incognito'), []);
  }

  // Without the graphics chip the page says so, and the text can still be changed.
  const other = await page.context().newPage(); other.setDefaultTimeout(10000);
  await other.addInitScript(() => { HTMLCanvasElement.prototype.getContext = () => null; delete Navigator.prototype.gpu; });
  await other.goto(url); await other.getByRole('status').getByText(/no graphics chip to draw with/).waitFor(); 
  await other.keyboard.press('Alt+n'); await other.getByLabel('File name').fill('blind'); await other.keyboard.press('Enter');
  await other.locator('.cm-content').click(); await other.keyboard.type('0 // still here'); await other.getByRole('tab', { name: 'blind.dat', exact: true }).waitFor(); await other.getByText('Their text and files can be used as always.').waitFor(); await other.screenshot({ path: pictures + '/offline-graphics.png' }); await other.close();

  // A browser that can't run it, or a part of it that is missing.
  const broken = async (prepare, words) => {
    const tab = await page.context().newPage(); await prepare(tab); await tab.goto(url); await tab.getByRole('status').getByText(words).waitFor({ timeout: 10000 });
    await tab.screenshot({ path: pictures + '/offline-error.png' }); await tab.close();
  };
  await broken((tab) => tab.addInitScript(() => delete window.WebAssembly), /This browser can't run the program/);
  await page.evaluate(async () => { for (const each of await navigator.serviceWorker.getRegistrations()) await each.unregister(); });
  await broken((tab) => tab.route('**/web_bg.wasm', (route) => route.abort()), /The program can't start. Check the connection/);
  // Not even its first file: the page itself says what to do.
  await broken((tab) => tab.route('**/page.js', (route) => route.abort()), /load the page again/);
  return done();
}
