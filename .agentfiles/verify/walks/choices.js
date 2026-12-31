// Everything that is chosen once: how the views look, how the mouse works, and the units.
async (page, url, pictures, start) => {
  const table = await start(), shot = (what) => table.shot(`choices-${what}`);
  const { check, same, run, press, soon, line, lines } = table;
  const field = (name) => page.getByRole('textbox', { name, exact: true }), row = (name) => page.getByRole('button', { name, exact: true });
  const type = async (name, value) => { await field(name).fill(value); await field(name).press('Enter'); await soon(); };
  const zoom = async () => Number((await table.notes()).match(/([\d.]+) %/)[1]);
  await table.openFile('cube.dat', table.cube);
  const at = await table.front();
  // Every way to draw has a small picture of the part.
  await press('Display'); await soon(500); await shot('display');
  const filled = await page.locator('.modes canvas').evaluateAll((all) => all.map((canvas) => canvas.getContext('2d').getImageData(0, 0, canvas.width, canvas.height).data.some((part) => part)));
  same('small pictures', filled, filled.map(() => true)); check('for all ways to draw', filled.length === 16, filled.length);
  // proves: RND-021: the width of the lines
  const edge = async () => (await table.pixels(...at.exact(-10, 0), 1, 24)).filter(([r, g, b]) => r + g + b < 200).length;
  const thin = await edge(); await type('Width of the lines', '9'); await soon(200); const thick = await edge();
  check('wider lines', thick >= thin + 5, { thin, thick }); await type('Width of the lines', '1.5');
  // proves: RND-036: how far the lines of the grid are apart
  await page.getByRole('switch', { name: 'Grid', exact: true }).click(); await soon(200);
  const grid = async () => { const [x, y, width] = [250, 100, 400]; const all = await table.pixels(x + width / 2, y, width, 1); const [r, g, b] = all[0]; return all.filter((pixel, i) => i && pixel.join() !== all[i - 1].join()).length; };
  const wide = await grid(); await type('Distance in the grid', '20'); await soon(200); const narrow = await grid(); await shot('grid');
  check('the grid is closer', narrow > wide * 1.8, { wide, narrow });
  await page.getByRole('switch', { name: 'Grid', exact: true }).click(); await soon(300);
  // proves: GEB-134 GEB-134A: round shapes with finer curves
  const outline = () => table.pixels(...at.exact(0, -2), 160, 60);
  // A browser may round the same colour another way when it draws again.
  const isLike = (one, other) => one.every((pixel, i) => pixel.every((part, j) => Math.abs(part - other[i][j]) <= 2));
  const coarse = await outline(); await page.getByRole('switch', { name: 'Finer round shapes', exact: true }).click(); await soon(300); check('rounder', !isLike(await outline(), coarse));
  await type('Edges of a circle', '50'); same('a multiple of 8', await field('Edges of a circle').inputValue(), '48'); await type('Edges of a circle', '999'); same('no more', await field('Edges of a circle').inputValue(), '96'); await shot('finer');
  await page.getByRole('switch', { name: 'Finer round shapes', exact: true }).click(); await soon(300); check('as in the file', isLike(await outline(), coarse));
  // proves: WRK-140: said once, when surfaces are first shown as the standard wants it
  const said = () => page.getByText('Surfaces only look right here if the part says 0 BFC CERTIFY').count();
  await page.locator('.modes button', { hasText: 'As in reality' }).click(); await soon(); same('a note for the first time', await said(), 1);
  await page.locator('.modes button', { hasText: 'Own colours' }).click(); await soon();
  await page.reload(); await table.ready(); await table.openFile('cube.dat', table.cube); await table.front(); await press('Display');
  await page.locator('.modes button', { hasText: 'As in reality' }).click(); await soon(); same('and never again', await said(), 0); await page.locator('.modes button', { hasText: 'Own colours' }).click();
  // proves: RND-101 RND-100: every colour of the views, kept for the next time
  await row('Colours of the views and the text').click(); await soon(200); await shot('tones');
  const back = async () => (await table.pixels(...at.exact(-60, -20), 1, 1))[0], stud = async () => (await table.pixels(...at.exact(0, -3), 1, 1))[0];
  const before = [await back(), await stud()];
  // The colours of the text are among them.
  const ink = () => page.evaluate(() => { const text = document.querySelector('.cm-content').closest('.text-panel, .text, .cm-editor'); return [getComputedStyle(text).backgroundColor, getComputedStyle(document.querySelector('.cm-line')).color]; });
  const usual = await ink();
  await page.getByLabel('Background of the text').fill('#203010'); await page.getByLabel('Letters and numbers').fill('#ffeedd'); await soon();
  await page.getByLabel('Background', { exact: true }).fill('#102030'); await page.getByLabel('Main colour of the part').fill('#ff0000'); await soon(300);
  same('the background', await back(), [16, 32, 48]); const [red, green] = await stud(); check('a pure colour for the part', red > 120 && green < 20, await stud());
  await page.keyboard.press('Escape'); await page.reload(); await table.ready(); await table.openFile('cube.dat', table.cube); await table.front();
  same('the next time', (await table.pixels(...at.exact(-60, -20), 1, 1))[0], [16, 32, 48]);
  same('the text too', await ink(), ['rgb(32, 48, 16)', 'rgb(255, 238, 221)']);
  await press('Display'); await row('Colours of the views and the text').click(); await row('Usual colours').click(); await soon(300); await page.keyboard.press('Escape');
  same('the usual text', await ink(), usual);
  same('the usual ones again', (await table.pixels(...at.exact(-60, -20), 1, 1))[0], before[0]);
  // proves: INT-088: one length in every unit
  await run('Unit converter'); await type('Studs', '2'); await shot('units');
  same('all units', await Promise.all(['LDU', 'Millimetres', 'Inches'].map((name) => field(name).inputValue())), ['40', '16', '.625']); await page.keyboard.press('Escape');
  // proves: RND-052: the wheel turned round
  await page.mouse.move(700, 300); const first = await zoom(); await page.mouse.wheel(0, 100); await soon(200); const second = await zoom(); await page.mouse.wheel(0, -100); await soon(200);
  await run('Other direction for the wheel'); await page.mouse.move(700, 300); await page.mouse.wheel(0, 100); await soon(200); const third = await zoom(); await page.mouse.wheel(0, -100); await soon(200);
  check('the other direction', (second - first) * (third - first) < 0, { first, second, third }); await run('Other direction for the wheel');
  // proves: INT-035: k, m and l are the buttons of the mouse
  const spot = await table.front(); await page.keyboard.press('F3'); await page.mouse.move(...spot(10, 12)); await soon(100);
  await page.keyboard.press('k'); await soon(); check('k selects', /line-held/.test(await page.locator('.cm-line').nth(4).getAttribute('class')));
  await page.keyboard.down('m'); await page.mouse.move(700, 250); await page.mouse.move(760, 290); await page.keyboard.up('m'); await soon(); same('m turns', await page.locator('.view-name').innerText(), 'Free');
  await run('Front'); await soon(400); const place = await table.box('.scene'); await page.mouse.move(700, 250); await soon(); const here = await table.position();
  await page.keyboard.down('l'); await page.mouse.move(800, 250); await soon(); await page.keyboard.up('l'); await page.mouse.move(700, 250); await soon(); const there = await table.position();
  check('l moves the picture', here[0] - there[0] > 5, { here, there });
  // Every menu is all on the page, however narrow that is.
  for (const width of [1440, 610, 500, 410, 360]) {
    await page.setViewportSize({ width, height: 900 }); await soon(200);
    for (const name of ['Display', 'More ways to select', 'Place of the handles', 'Snap']) {
      await press(name); const { x, width: wide } = await table.box('.popover'); if (x < 0 || x + wide > width) check(`${name} in ${width}`, false, { x, wide }); await page.keyboard.press('Escape');
    }
  }
  check('all menus fit', true); await page.setViewportSize({ width: 1440, height: 900 }); await soon(200);
  // The arrow keys go through more than the search can show at once.
  await page.evaluate(() => document.activeElement?.blur()); await page.keyboard.press('Control+k'); for (let i = 0; i < 25; i++) await page.keyboard.press('ArrowDown'); await soon();
  // While the box grows to its size, places are not whole pixels.
  await page.evaluate(() => Promise.all(document.getAnimations().filter((one) => one.animationName === 'pop').map((one) => one.finished)));
  const list = await table.box('.commands .list'), chosen = await table.box('.commands .row.on'); check('the chosen row is seen', chosen.y >= list.y && chosen.y + chosen.height <= list.y + list.height, { list, chosen }); await page.keyboard.press('Escape');
  // proves: INT-122: a file of the library is added where one presses, once
  await table.front(); await run('Add a subpart'); await soon(200); await shot('ask'); await page.keyboard.type('stud4.dat'); await page.keyboard.press('Enter'); await soon(400);
  await page.mouse.move(700, 200); await soon(); const [x, y, z] = await table.position(); await page.mouse.click(700, 200); await soon(400);
  const added = (await lines())[8]; check('a subpart', /^1 16 \S+ \S+ \S+ 1 0 0 0 1 0 0 0 1 stud4\.dat$/.test(added ?? ''), added); const count = (await lines()).length;
  await page.mouse.click(760, 220); await soon(300); same('only one', (await lines()).length, count);
  return table.done();
}
