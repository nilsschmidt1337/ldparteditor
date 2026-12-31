// From opening a file to saving it: type, undo, move a point, use a tool, save.
async (page, url, pictures, start) => {
  const table = await start(), shot = (what) => table.shot(`first-steps-${what}`);
  const { check, same, press, soon, line, lines } = table;
  await table.openFile('cube.dat', table.cube); same('opened', await lines(), table.cube); await shot('open');
  await page.locator('.cm-line').nth(3).click(); await page.keyboard.press('End'); await page.keyboard.press('Enter'); await page.keyboard.type('2 24 -20 -10 -20 20 -10 -20'); await soon(300);
  same('typed', await line(4), '2 24 -20 -10 -20 20 -10 -20'); await shot('typed');
  for (let i = 0; i < 3 && (await lines()).length > table.cube.length; i++) { await page.locator('.scene').click({ position: { x: 20, y: 60 } }); await page.keyboard.press('Control+z'); await soon(200); }
  same('undone', await lines(), table.cube);
  const at = await table.front(); await press('Select points'); await table.click(at(20, 24)); await page.getByRole('switch', { name: 'Move neighbours too' }).click(); await soon(); await page.keyboard.press('g');
  await page.mouse.move(...at(20, 24)); await page.mouse.move(...at(20, 28)); await page.mouse.move(...at(20, 34)); await soon(); await shot('moved'); await page.mouse.down(); await page.mouse.up(); await soon();
  const moved = await line(4); check('a point moved', /^4 14 -20 0 20 20 0 20 20 3[0-9] 20 -20 24 20$/.test(moved), moved);
  await page.getByRole('tab', { name: 'Tools' }).click(); await press('Add edges'); await soon(800); await shot('tool');
  await page.locator('.right .apply').click(); await soon(500); const all = await lines(); check('edges were added', all.length > table.cube.length, all); await shot('applied');
  await page.keyboard.press('Control+s'); await soon(500); await shot('saved');
  const written = await page.evaluate(async () => (await (await window.showOpenFilePicker())[0].getFile()).text());
  same('saved', written.trimEnd().split(/\r?\n/), all.filter((line, i) => line || i < all.length - 1));
  return table.done();
}
