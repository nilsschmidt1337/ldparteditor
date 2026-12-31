// Keys on every keyboard, the menu of the views without a mouse, and more open parts than there is room for.
// proves: INT-331 INT-331a
async (page, url, pictures, start) => {
  const { check, same, until, find, run, soon, text, box, shot, write, press, done } = await start();
  const free = () => page.evaluate(() => document.activeElement?.blur());
  // What the browser says about a key on another keyboard.
  const type = async (key, code, held = {}) => { await free(); await page.evaluate(([key, code, held]) => document.body.dispatchEvent(new KeyboardEvent('keydown', { key, code, bubbles: true, cancelable: true, ...held })), [key, code, held]); await soon(); };
  const parts = () => page.locator('.open-part').count(), shown = () => page.locator('.open-part.on').innerText();

  // The place of a key counts where its sign is no Latin one, and its sign where it is.
  await type('ν', 'KeyN', { altKey: true }); same('new part in Greek', await page.getByLabel('File name').count(), 1); await page.getByLabel('File name').fill('first'); await page.keyboard.press('Enter'); await until('open', parts, 1);
  await type('˜', 'KeyN', { altKey: true }); same('new part on a Mac', await page.getByLabel('File name').count(), 1); await page.keyboard.press('Escape');
  await write('0 One', '2 24 0 0 0 8 0 0'); await until('written', async () => (await text()).includes('0 One'), true);
  await type('w', 'KeyZ', { ctrlKey: true }); check('Ctrl+W on a French keyboard is not undo', (await text()).includes('0 One'));
  await type('z', 'KeyW', { ctrlKey: true }); check('Ctrl+Z on a French keyboard is undo', !(await text()).includes('0 One'));
  await write('2 24 0 0 0 8 0 0'); await until('written', text, '2 24 0 0 0 8 0 0');

  // Tools with one key.
  await run('Select everything'); await type('v', 'KeyV', { altKey: true }); await until('split at once', text, '2 24 0 0 0 4 0 0\n2 24 4 0 0 8 0 0');

  // Shift with the space bar can be seen, and what loses its keys gets them back.
  await find('Keys'); const dialog = page.getByRole('dialog'), row = (name) => dialog.locator('.row').filter({ has: page.getByText(name, { exact: true }) });
  const search = dialog.getByRole('searchbox'); await search.fill('Flip direction at once'); await row('Flip direction at once').click(); await page.keyboard.press('Shift+Space');
  await until('the name of the space bar', () => row('Flip direction at once').locator('kbd').innerText(), 'Shift+Space');
  await dialog.getByRole('button', { name: 'Usual keys for Flip direction at once' }).click(); await until('the usual keys', () => row('Flip direction at once').locator('kbd').innerText(), 'J');
  await page.keyboard.press('Escape');

  // The menu of a view, without a mouse.
  for (const key of ['ContextMenu', 'Shift+F10']) {
    await page.locator('.scene').first().focus(); await page.keyboard.press(key); await until(`${key} opens the menu`, () => page.locator('.popover').count(), 1); await page.keyboard.press('Escape'); await until('closed', () => page.locator('.popover').count(), 0);
  }

  // Thirty open parts: only their own strip rolls.
  for (let at = 2; at <= 30; at++) { await free(); await page.keyboard.press('Alt+n'); await page.getByLabel('File name').fill(at === 9 ? 'a-name-that-is-much-longer-than-any-tab-should-ever-be' : `part-${at}`); await page.keyboard.press('Enter'); await until('one more', parts, at); }
  await shot('keys-many');
  const inside = async (selector) => { const strip = await box('.open-parts'), { x, width } = await box(selector); return x >= strip.x - 1 && x + width <= strip.x + strip.width + 1; };
  const calm = async (when) => same(`the page stays where it is ${when}`, await page.evaluate(() => [document.querySelector('.app').scrollLeft, document.documentElement.scrollLeft]), [0, 0]);
  check('the shown part is in sight', await inside('.open-part.on')); await calm('with many parts');
  const strip = await box('.open-parts'), button = await box('.search-button'); check('the search is free', strip.x + strip.width <= button.x, { strip, button });
  await press('Right side'); await press('Right side'); await page.locator('.search-button').click(); await page.keyboard.press('Escape');
  await page.mouse.move(strip.x + 100, strip.y + 10); await page.mouse.wheel(0, -20000); await soon(300); check('the wheel rolls them', await inside('.open-part >> nth=0'));
  check('long names are shortened', (await box('.open-part >> nth=8')).width <= 221);
  same('no list rolls sideways', await page.locator('.panel, .panel *').evaluateAll((all) => all.filter((each) => each.scrollWidth > each.clientWidth + 1 && getComputedStyle(each).overflowX !== 'visible' && getComputedStyle(each).overflowX !== 'hidden').map((each) => each.className)), []);
  await page.getByRole('button', { name: 'Left side' }).focus(); for (let i = 0; i < 40; i++) await page.keyboard.press('Tab'); await calm('while the focus moves');
  await page.setViewportSize({ width: 700, height: 800 }); await soon(300); await calm('in a narrow window'); check('the search stays', (await box('.search-button')).x < 700); await shot('keys-narrow');
  same('one is shown', await shown() !== '', true);
  return done();
}
