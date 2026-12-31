// A second window with the same parts, and files that the system opens with the program while it runs.
// proves: INT-331a WRK-003a
async (page, url, pictures, start) => {
  // The system gives files to a page like this.
  await page.addInitScript(() => Object.defineProperty(window, 'launchQueue', { value: { setConsumer: (take) => (window.give = take) }, configurable: true }));
  const { check, same, until, find, text, stored, ready, done } = await start();
  const lines = (window) => window.locator('.cm-content').evaluate((element) => element.cmTile.view.state.doc.toString().split('\n'));
  const parts = (window) => window.locator('.open-part').evaluateAll((all) => all.map((part) => part.querySelector('[role=tab]').textContent + (part.querySelector('.stud') ? '*' : '')));
  await page.keyboard.press('Alt+n'); await page.getByLabel('File name').fill('one'); await page.keyboard.press('Enter');
  await page.getByRole('tab', { name: 'one.dat', exact: true }).waitFor();

  const opened = page.waitForEvent('popup'); await find('Second window');
  const second = await opened; second.setDefaultTimeout(10000); second.on('pageerror', (error) => check('second window: ' + error.message, false));
  await second.getByRole('tab', { name: 'one.dat', exact: true }).waitFor();
  const before = await lines(page); same('the same text', await lines(second), before);

  // Written in one, there in the other, and taken back from either side.
  await second.locator('.cm-content').click(); await second.keyboard.press('Control+End'); await second.keyboard.type('\n2 24 0 0 0 1 0 0\n2 24 0 0 0 0 1 0');
  const after = [...before, '2 24 0 0 0 1 0 0', '2 24 0 0 0 0 1 0'];
  await until('the first window has it', () => lines(page), after);
  same('where the cursor is', await page.locator('.side.right').getByText('Line, line 11').count(), 1);
  await page.keyboard.press('Escape'); await page.getByRole('button', { name: 'Undo', exact: true }).click();
  await until('taken back in both', async () => JSON.stringify(await lines(page)) === JSON.stringify(await lines(second)) && (await lines(second)).join() !== after.join(), true);
  while (await second.getByRole('button', { name: 'Undo', exact: true }).isEnabled()) { const was = (await lines(second)).join(); await second.getByRole('button', { name: 'Undo', exact: true }).click(); await until('one step', async () => (await lines(second)).join() !== was, true); }
  await until('as at the beginning', () => lines(page), before); same('here too', await lines(second), before);

  // Files belong to the first window. The second one asks for them.
  await second.keyboard.press('Alt+n'); await second.getByLabel('File name').fill('two'); await second.getByLabel('What people call it').fill('Second'); await second.keyboard.press('Enter');
  await until('a new part in both', () => parts(page), ['one.dat*', 'two.dat*']); await until('there too', () => parts(second), ['one.dat*', 'two.dat*']);
  same('the new one is shown', (await lines(second))[0], '0 Second');
  await second.keyboard.press('Control+s'); await until('saved', async () => (await stored())['projects/My parts/parts/two.dat']?.split('\r\n')[0], '0 Second');
  await until('both know', async () => [...await parts(page), ...await parts(second)], ['one.dat*', 'two.dat', 'one.dat*', 'two.dat']);
  await second.locator('.cm-content').click(); await second.keyboard.press('Control+Home'); await second.keyboard.type('0 // changed\n');
  await until('changed', () => parts(page), ['one.dat*', 'two.dat*']);
  // The question comes over what somebody writes in the first window, and leaves it there.
  await page.keyboard.press('Alt+n'); await page.getByLabel('File name').fill('three');
  await second.keyboard.press('Alt+w');
  await second.getByRole('status').getByText('Go on in the first window: Save changes to two.dat?').waitFor(); await second.screenshot({ path: pictures + '/windows.png' });
  await page.getByRole('dialog').getByRole('button', { name: "Don't save" }).click(); await until('closed in both', () => parts(second), ['one.dat*']);
  same('still being written', await page.getByLabel('File name').inputValue(), 'three'); await until('with the focus', () => page.evaluate(() => document.activeElement.getAttribute('aria-label') ?? document.activeElement.labels?.[0]?.innerText ?? ''), 'File name');
  await page.keyboard.press('Escape'); await until('and nothing else', () => page.getByRole('dialog').count(), 0);

  // They look the same, but each has its own places.
  await second.keyboard.press('Control+,'); await second.getByRole('dialog').getByLabel('Colours', { exact: true }).selectOption('dracula'); await second.keyboard.press('Escape');
  await until('the first window looks like it', () => page.evaluate(() => document.documentElement.dataset.theme), 'dracula');
  const hidden = (window) => window.locator('.app').evaluate((app) => app.classList.contains('no-left'));
  // A narrow window begins without its left side.
  const was = await hidden(second); await second.getByRole('button', { name: 'Left side' }).click();
  await until('own places', async () => [await hidden(page), await hidden(second)], [false, !was]);

  // The system opens a file with the program.
  await page.evaluate(async () => {
    const root = await navigator.storage.getDirectory(), file = await root.getFileHandle('given.dat', { create: true });
    const stream = await file.createWritable(); await stream.write('0 Given\r\n'); await stream.close();
    await window.give({ files: [file] });
  });
  await until('the file is open', () => parts(second), ['one.dat*', 'given.dat']); same('and shown', (await text()).split('\n')[0], '0 Given');

  // Without the first window the second one closes, and nothing is lost, not even the last key.
  await second.getByRole('tab', { name: 'one.dat', exact: true }).click(); await second.locator('.cm-content').click(); await second.keyboard.press('Control+End'); await second.keyboard.type('\n0 // last');
  await until('it is safe', async () => Object.entries(await stored()).filter(([path]) => path.startsWith('safety/')).some(([, text]) => text.includes('last')), true);
  const closed = second.waitForEvent('close'); await page.reload(); await ready(); await closed;
  await page.getByRole('dialog').getByRole('button', { name: 'Bring them back' }).click(); await until('as it was', () => parts(page), ['one.dat*']);
  await until('all of it', async () => (await text()).endsWith('0 // last'), true);
  return done();
}
