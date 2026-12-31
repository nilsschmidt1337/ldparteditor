// Selecting by hand: every kind of thing, by a press and by a rectangle, with every key, and what a press would take.
async (page, url, pictures, start) => {
  const table = await start(), shot = (what) => table.shot(`selecting-${what}`);
  const { check, same, soon, run, click, drag, press } = table;
  await table.openFile('cube.dat', table.cube);
  const at = await table.front();
  const selected = async () => (await table.notes()).split(' · ')[0];
  const hint = () => page.locator('.sketches .held').count();

  // proves: INT-106 GEA-005: surfaces, with F3
  await page.keyboard.press('F3'); await page.mouse.move(...at(10, 10)); await soon(); await shot('hint'); check('an outline shows what a press takes', await hint() === 1, await hint());
  await click(at(10, 10)); same('a surface', await selected(), '1 quad'); await page.mouse.move(...at(60, 60)); await soon(); same('no outline beside the part', await hint(), 0);
  // proves: INT-107: lines and distances, with F4
  await page.keyboard.press('F4'); await click(at(25, 0)); same('a distance', await selected(), '1 distance');
  await click(at(-15, 0)); same('a line', await selected(), '1 line');
  // proves: INT-105 INT-005a: points, with F2, and everything that meets in a point
  await page.keyboard.press('F2'); await click(at(-20, 24)); check('points', /^\d points?$/.test(await selected()), await selected());
  await page.keyboard.press('F3'); await click(at.exact(-20, 24)); same('all surfaces at a point', await selected(), '1 quad');
  // proves: INT-108: whole files, with F5
  await page.keyboard.press('F5'); await page.mouse.move(...at(2, -2)); await soon(); check('a box around a file', await hint() === 12, await hint()); await shot('subpart');
  await click(at(2, -2)); same('a file', await selected(), 'stud.dat');

  // proves: GEA-001 GEA-002 GEA-003 INT-007: Control adds, a second press removes, Alt lets a rectangle do both
  await page.keyboard.press('F2'); await click(at(-20, 24)); const some = await selected();
  await page.keyboard.down('Control'); await click(at(20, 24)); const more = await selected(); check('Control adds', some !== more, [some, more]);
  await click(at(20, 24)); same('and removes', await selected(), some); await page.keyboard.up('Control');
  await drag(at(-25, 20), at(25, 30), () => shot('band')); const row = await selected(); same('a rectangle takes all in it', row, more);
  await page.keyboard.down('Control'); await drag(at(-25, 20), at(-15, 30)); same('Control keeps what is selected', await selected(), row);
  await page.keyboard.down('Alt'); await drag(at(-25, 20), at(-15, 30)); await page.keyboard.up('Alt'); await page.keyboard.up('Control');
  same('with Alt it is let go', await selected(), some);
  await drag(at(50, 50), at(55, 55)); check('an empty rectangle selects nothing', !/point/.test(await selected()), await selected());

  // proves: GEA-038 INT-178a: the kinds that can be selected, in a menu that stays open
  const kinds = page.getByRole('dialog', { name: 'More ways to select' });
  await press('More ways to select'); await shot('menu');
  const quads = kinds.getByRole('switch', { name: 'Quads' }); await quads.click(); await soon(); check('the menu stays', await quads.isVisible());
  await page.keyboard.press('Escape'); await page.keyboard.press('F3'); await click(at(10, 10)); check('no quads', !/1 quad/.test(await selected()), await selected());
  await page.keyboard.press('Escape'); await soon(); await click(at(10, 10)); same('Escape allows all again', await selected(), '1 quad');

  // proves: GEA-080 GEA-082 GEA-085: hiding, and undo
  await page.keyboard.press('Alt+h'); await soon(); await click(at(10, 10)); await shot('hidden'); check('what is hidden is not found', !/quad/.test(await selected()), await selected());
  await run('Show everything'); await click(at(10, 10)); same('shown again', await selected(), '1 quad');
  await page.keyboard.press('Control+z'); await page.keyboard.press('Control+z'); await click(at(10, 10)); check('undo hides again', !/quad/.test(await selected()), await selected());
  await page.keyboard.press('Control+z'); await page.keyboard.press('Control+z'); await soon();

  // proves: INT-109: Alt on the button lets go of one kind
  await run('Select everything'); const all = await selected(); await page.getByRole('button', { name: 'Select faces', exact: true }).click({ modifiers: ['Alt'] }); await soon();
  check('no quads any more', /quad/.test(all) && !/quad/.test(await selected()), [all, await selected()]);

  // proves: GEA-072 INT-090: line by line
  await page.keyboard.press('F3'); await click(at(10, 10)); same('the text of the line', await page.locator('.source').innerText(), table.cube[4]);
  await press('Next line'); same('the next line', await page.locator('.source').innerText(), table.cube[5]);
  for (let i = 0; i < 3; i++) await press('Next line'); same('round to the first', await page.locator('.source').innerText(), table.cube[3]);
  await press('Previous line'); same('and back', await page.locator('.source').innerText(), table.cube[7]); await shot('lines');

  // The text shows what was picked, and keeps its cursor. In a file so long that only some of it is seen.
  const long = ['0 Long', ...Array.from({ length: 200 }, (_, at) => `0 // ${at}`), ...table.cube.slice(1)];
  await table.openFile('long.dat', long); const near = await table.front(); const cursor = await page.locator('.place').innerText();
  const held = page.locator('.line-held'); await page.keyboard.press('F3'); same('nothing is selected yet', await held.count(), 0);
  await click(near(10, 10)); await soon(); same('the text goes to the line', await held.allInnerTexts(), [table.cube[4]]); same('its cursor stays', await page.locator('.place').innerText(), cursor); await shot('text');
  return table.done();
}
