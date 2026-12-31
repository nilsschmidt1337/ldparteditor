// How long the slowest tools work in the browser, in milliseconds from when the worker gets the work to its answer, best of
// three. The page hears it as soon as it has drawn the form. The limits are those of the plan; tests measure the same
// without a browser. Needs a full build.
async (page, url, pictures, start) => {
  const rows = [
    // part of the library, its lines, tool, limit
    ['4510086c', 28499, 'Add edges', 5000],
    ['4510086c', 28499, 'Join close points', 1900],
    ['u9411-f1', 1293, 'Add edges', 13],
    ['u9411-f1', 1293, 'Edges where parts cross', 850],
    ['u9411-f1', 1293, 'Close T-junctions', 800],
    ['u9411-f1', 1293, 'Use fewer triangles', 150],
  ];
  // The worker itself tells how long it works; the one that the page keeps for the time without a net doesn't.
  await page.addInitScript(() => { ServiceWorkerContainer.prototype.register = async () => {}; });
  await page.route('**/worker.js', async (route) => {
    const response = await route.fetch();
    await route.fulfill({ response, body: `${await response.text()}
      { const work = onmessage, answer = postMessage.bind(self); let started;
        onmessage = (event) => { started = performance.now(); work(event); };
        self.postMessage = (said) => { if (typeof said === 'string') console.log('worked', performance.now() - started); answer(said); }; }` });
  });
  let work = []; page.on('console', (message) => { const [, time] = message.text().match(/^worked (.+)/) ?? []; if (time) work.push(Number(time)); });
  const table = await start(); const told = []; const right = page.locator('.right'); let open;
  for (const [part, count, tool, limit] of rows) {
    if (part !== open) { await table.openFile(`${part}.dat`, { library: `parts/${part}.dat` }); await table.soon(1500); await page.getByRole('tab', { name: 'Tools', exact: true }).click(); open = part; }
    await table.run('Select all'); const times = [];
    for (let i = 0; i < 3; i++) {
      work = []; await right.getByRole('button', { name: tool, exact: true }).click();
      await page.waitForFunction(() => !document.querySelector('.busy') && document.querySelector('.result'), null, { timeout: 60000 }); times.push(work[0]); if (i === 2) told.push(`${await page.locator('.result').innerText()}`);
      await right.getByRole('button', { name: 'All tools' }).click();
    }
    const best = Math.min(...times); told.push(`${tool}, ${count} lines: ${best.toFixed(0)} of ${limit}`); table.check(told.at(-1), best <= limit, times);
  }
  return [...told, table.done()];
}
