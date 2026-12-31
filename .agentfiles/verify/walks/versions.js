// A newer version of the page: loading the page again gives it, whatever else is open, and an open page keeps working.
// Without an answer of the host the last version that was kept opens.
async (page, url, pictures, start) => {
  const host = (state) => page.request.post(`${url}host/${state}`);
  await host('');
  const { check, same, until, ready, done } = await start();
  const versions = () => page.evaluate(async () => (await caches.keys()).filter((name) => name.startsWith('page ')).map((name) => name.slice(5)));
  const shown = (tab) => tab.evaluate(() => document.querySelector('script[src*="page.js"]').getAttribute('src').slice(5, 21));
  // A version is there for later once its files are kept and its worker is the one that answers.
  const kept = (version) => page.evaluate(async (name) => {
    for (;; await new Promise((done) => setTimeout(done, 50))) {
      const { installing, waiting, active } = await navigator.serviceWorker.ready;
      if ((await caches.has(name)) && !installing && !waiting && active.state === 'activated') return;
    }
  }, 'page ' + version);
  const second = '2'.padStart(16, '0'), third = '3'.padStart(16, '0'), first = await shown(page);
  await page.evaluate(() => navigator.serviceWorker.ready);

  // Another tab stays open with the first version.
  const other = await page.context().newPage(); await other.goto(url); await other.getByRole('button', { name: /^Official parts [1-9]/ }).waitFor();
  await host(2); await page.reload(); await ready();
  same('loading again gives the newer version at once', await shown(page), second);
  await kept(second); same('the other tab still has its own', await shown(other), first);
  // The host has nothing of the first version any more, and the worker beside the page is only asked for when needed.
  same('files of the open page are still there', await other.evaluate(async (folder) => Promise.all(['worker.js', 'icons.svg'].map(async (file) => (await fetch(`${folder}/${file}`)).status)), 'page-' + first), [200, 200]);

  // The next one comes the same way, although no tab was ever closed.
  await host(3); await page.reload(); await ready(); same('and the one after it', await shown(page), third); await kept(third);

  await page.context().setOffline(true); await page.reload(); await ready(); same('without a net the newest one that was kept', await shown(page), third);
  await page.context().setOffline(false);
  await host('silent'); const begun = Date.now(); await page.reload({ waitUntil: 'commit' }); const waited = Date.now() - begun;
  same('the same if the host never answers', await shown(page), third); check('and nobody waits long for it', waited < 6000, waited);
  await host(3); await page.reload(); await ready();

  // Older versions go once nobody has them open.
  await other.close(); await page.goto('about:blank'); await page.goto(url); await ready();
  await until('only one version is kept', versions, [third]);
  await host(''); await page.evaluate(async () => { for (const each of await navigator.serviceWorker.getRegistrations()) await each.unregister(); });
  return done();
}
