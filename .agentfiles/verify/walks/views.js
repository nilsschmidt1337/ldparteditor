// The views and their places: directions, layouts, dividers, menus, closing, storing, and narrow pages.
async (page, url, pictures, start) => {
  const { check, openFile, ready, done } = await start(), shot = (name) => page.screenshot({ path: `${pictures}/views-${name}.png` });
  const open = async () => { await openFile('brick.dat', { library: 'parts/3010.dat' }); await page.waitForTimeout(1200); };
  const names = () => page.locator('.view-name').allTextContents();
  check('nothing of views without a part', (await names()).length + await page.locator('.dock, .view-tools, .status').count() === 0); await open(); await shot('one');
  check('one view', (await names()).join() === 'Three quarters', await names());
  const menu = async (at, name) => { await page.locator('.view-tools button').nth(at).click(); if (name) await page.getByRole('button', { name }).first().click(); await page.waitForTimeout(400); };
  const box = (selector, nth = 0) => page.locator(selector).nth(nth).boundingBox();
  const drag = async (from, by) => { await page.mouse.move(...from); await page.mouse.down(); await page.mouse.move(from[0] + by[0] / 2, from[1] + by[1] / 2); await page.mouse.move(from[0] + by[0], from[1] + by[1]); await page.mouse.up(); await page.waitForTimeout(150); };
  const near = (a, b) => Math.abs(a - b) <= 2;

  // proves: RND-059a: four views, and one cross of dividers
  await menu(0); await shot('layout-menu'); await page.getByRole('button', { name: 'Four views', exact: true }).click(); await page.waitForTimeout(500); await shot('four');
  check('four views', (await names()).join() === 'Three quarters,Front,Top,Left', await names());
  const lower = await box('.views .divider:not(.upright)', 1); await drag([lower.x + 60, lower.y + 8], [0, -90]);
  const tops = [(await box('.view-name', 2)).y, (await box('.view-name', 3)).y];
  check('the halves are split at the same place', near(tops[0], tops[1]) && near(tops[0], lower.y + 8 - 90 + 7), { tops, lower });
  await page.locator('.views .divider.upright').focus(); const before = (await box('.view-name', 1)).x; await page.keyboard.press('ArrowRight'); await page.waitForTimeout(100);
  check('a divider moves by keys', near((await box('.view-name', 1)).x, before + 16), before); await shot('moved');

  // proves: RND-044 RND-045 RND-046 RND-087: directions by menu, keys and the short press of the right button
  await page.locator('.view-name').nth(1).click(); await page.waitForTimeout(150); await shot('view-menu');
  await page.locator('.popover').getByRole('button', { name: 'Bottom' }).click(); await page.waitForTimeout(400);
  check('from below', (await names())[1] === 'Bottom', await names());
  await page.keyboard.press('Control+Numpad4'); await page.waitForTimeout(300); check('the key belongs to the view used last', (await names())[1] === 'Left', await names());
  const scene = await box('.scene');
  await page.mouse.click(scene.x + 100, scene.y + 100, { button: 'right' }); await page.waitForTimeout(200);
  check('the right button opens the menu', await page.getByRole('dialog', { name: 'View', exact: true }).count() === 1); await page.getByRole('switch', { name: 'Lock the direction' }).click(); await page.keyboard.press('Escape');
  await page.keyboard.press('Control+Numpad3'); await page.waitForTimeout(300); check('a locked view does not turn', (await names())[0] === 'Three quarters', await names());

  // proves: INT-351 INT-352 INT-353: the text beside, on both sides, and its size
  await menu(0, 'Four views, text beside'); await shot('text-beside');
  let [views, text] = [await box('.views'), await box('.text')]; check('text on the right', text.x > views.x + views.width - 2 && near(text.height, views.height), { views, text });
  const run = async (name) => { await page.keyboard.press('Control+k'); await page.keyboard.type(name); await page.keyboard.press('Enter'); await page.waitForTimeout(250); };
  await run('More room for the text'); check('all but what a view needs', near((await box('.views')).width, 12 * 16), await box('.views'));
  await run('More room for the text'); check('as before', near((await box('.text')).width, text.width));
  await run('Same room'); check('the same width', near((await box('.text')).width, (await box('.views')).width));
  await run('Text on the left'); [views, text] = [await box('.views'), await box('.text')]; check('text on the left', text.x < views.x, { views, text }); await shot('text-left');
  await run('Text below');

  // proves: INT-347 INT-349 INT-350: the areas, their lines, and the whole height for each list of the left side
  const left = await box('.side.left'); await drag([left.x + left.width + 0, 400], [60, 0]); check('the left side is wider', near((await box('.side.left')).width, left.width + 60), left);
  for (const name of ['Parts', 'Colours']) { await page.getByRole('tab', { name }).click(); check(`${name} has the whole height`, (await box('.side.left .panel')).height > 780); }

  // proves: RND-059 RND-060 RND-061: split, turn, close
  await menu(0, 'One view');
  await page.locator('.view-name').click(); await page.getByRole('button', { name: 'New view below' }).click(); await page.waitForTimeout(300);
  check('split', (await names()).join() === 'Three quarters,Front', await names());
  await run('Turn this view'); check('turned clockwise', (await box('.view-name', 0)).x > (await box('.view-name', 1)).x);
  await page.keyboard.press('q'); await page.keyboard.press('q'); await page.waitForTimeout(200); await shot('closed');
  await page.getByRole('button', { name: 'Show the part' }).click(); await page.waitForTimeout(700); await shot('opened');
  check('the view is back', (await names()).length === 1);

  // proves: RND-043 INT-354: layouts that are kept, and everything after a new start
  await menu(0, 'Two views'); await menu(0, 'Save this layout'); await menu(0, 'One view'); await menu(0, 'My layout 1'); check('a kept layout', (await names()).length === 2, await names());
  await run('Other direction'); await page.goto(url); await ready(); await open();
  check('the next time', (await names()).length === 2 && near((await box('.side.left')).width, left.width + 60), await names());

  // 1000 and 640 pixels
  await page.setViewportSize({ width: 900, height: 700 }); await page.goto(url); await ready(); await open(); await shot('900');
  check('the left side is closed', (await box('.side.left')).width <= 8, await box('.side.left'));
  // Every tool of the hand can be reached, however little room there is.
  const reached = () => page.evaluate(() => { const [dock, views] = ['.dock', '.views'].map((name) => document.querySelector(name).getBoundingClientRect()), inside = (a, b) => a.left >= b.left && a.right <= b.right && a.top >= b.top && a.bottom <= b.bottom; return inside(dock, views) && [...document.querySelectorAll('.dock button')].every((button) => inside(button.getBoundingClientRect(), dock)); });
  if (await page.locator('.app.no-left').count()) await page.getByRole('button', { name: 'Left side' }).click();
  for (const width of [900, 660, 390]) { await page.setViewportSize({ width, height: 800 }); await page.waitForTimeout(600); check(`tools at ${width}`, await reached()); }
  await shot('390');
  for (const name of ['Library', 'Text', 'Change']) { await page.locator('.places').getByRole('button', { name }).click(); await page.waitForTimeout(250); await shot(`390-${name}`); }
  await page.locator('.view-tools button').nth(1).click(); await page.waitForTimeout(500); await shot('390-display');
  await page.setViewportSize({ width: 1440, height: 900 });
  return done();
}
