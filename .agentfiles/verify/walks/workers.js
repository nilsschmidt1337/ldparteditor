// Tools work beside the page: there are never more than two workers, and one that fails ends its tool with a sentence.
async (page, url, pictures, start) => {
  // Otherwise the worker comes from what the page keeps for the time without a net, and never from here.
  await page.addInitScript(() => { ServiceWorkerContainer.prototype.register = async () => {}; });
  const table = await start();
  const right = page.locator('.right'); const said = () => page.locator('.result').innerText();
  const begin = async () => { await table.openFile('cube.dat', table.cube); await page.getByRole('tab', { name: 'Tools', exact: true }).click(); await right.getByRole('button', { name: 'Add edges', exact: true }).click(); };
  const settled = () => page.waitForFunction(() => !document.querySelector('.busy') && document.querySelector('.result'), null, { timeout: 5000 }).then(() => true, () => false);
  const turn = (at) => right.getByRole('slider').first().press(at % 2 ? 'ArrowLeft' : 'ArrowRight');

  await begin(); await settled(); const usual = await said(); let most = 0;
  for (let i = 0; i < 10; i++) { await turn(i); await settled(); await table.soon(100); most = Math.max(most, page.workers().length); }
  table.check('two workers at most after ten runs', most <= 2, most);
  // Work that is dropped takes its worker with it.
  for (let i = 0; i < 10; i++) await turn(i);
  await settled(); await table.soon(500); table.check('two workers at most after dropped work', page.workers().length <= 2, page.workers().length);

  const real = await (await page.request.get(url + (await page.content()).match(/page-\w+/)[0] + '/worker.js')).text();
  const faults = {
    'can\'t be loaded': { status: 500, body: '' },
    'crashes': { contentType: 'text/javascript', body: 'onmessage = () => { throw new Error("broken"); }' },
    'answers nonsense': { contentType: 'text/javascript', body: 'onmessage = () => postMessage("nonsense")' },
    'gets nonsense': { contentType: 'text/javascript', body: `${real}\n{ const work = onmessage; onmessage = () => work({ data: 'nonsense' }); }` },
  };
  for (const [fault, response] of Object.entries(faults)) {
    await page.route('**/worker.js', (route) => route.fulfill(response)); await start();
    page.removeAllListeners('pageerror'); // Some browsers report what fails in a worker as an error of the page too.
    await begin();
    table.check(`a worker that ${fault} ends its tool`, await settled() && /^The tool failed/.test(await said()), await page.locator('.result').allInnerTexts());
    if (response.status) await table.shot('failed');
    await page.unroute('**/worker.js'); await turn(0); await settled(); await turn(1); await settled();
    table.check('the next change of a setting works again', (await page.locator('.result').allInnerTexts())[0] === usual, await page.locator('.result').allInnerTexts());
  }
  return table.done();
}
