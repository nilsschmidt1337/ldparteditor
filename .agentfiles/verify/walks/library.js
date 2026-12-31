// The left side: the tree and its search, the pictures of the basic forms, and colours.
// proves: INT-332 INT-345 INT-361 FMT-097 ADD-004a WRK-045 RND-115 RND-111 RND-113 RND-114 FMT-099 ADD-001 GEB-045C
async (page, url, pictures, start) => {
  const { check, same, until, shot, find, text, done } = await start();
  const tab = (name) => page.getByRole('tab', { name, exact: true }).click();
  const tree = page.getByRole('group', { name: 'Files' });
  const lines = async () => (await text()).split('\n').filter((line) => line.startsWith('1 '));
  const picture = (box) => page.screenshot({ clip: box }).then((shot) => shot.toString('base64'));
  await page.keyboard.press('Alt+n'); await page.getByLabel('File name').fill('wall'); await page.keyboard.press('Enter');

  // All of the library by kind, with only as many lines on the page as can be seen.
  await tree.getByRole('button', { name: /^Official parts/ }).click();
  await tree.getByRole('button', { name: /^Parts \d/ }).click();
  await until('a long list', () => tree.evaluate((tree) => tree.scrollHeight > 500000), true);
  check('few lines on the page', await tree.getByRole('button').count() < 80);
  await tree.evaluate((tree) => (tree.scrollTop = 400000)); await page.waitForTimeout(200); await shot('library-tree');
  check('lines far below', /\d.*\.dat/.test(await tree.getByRole('button').nth(20).innerText()));
  await tree.evaluate((tree) => (tree.scrollTop = 0));
  const search = page.getByLabel('Search the parts');
  await tree.getByRole('button', { name: /^Parts \d/ }).click(); await until('folded again', () => tree.evaluate((tree) => tree.scrollHeight < 2000), true);
  await search.fill('brick 2 x 4'); await tree.getByRole('button', { name: '3001.dat Brick 2 x 4', exact: true }).waitFor();
  await search.fill('\\d+p0\\d\\.dat'); await until('as an expression', async () => /^\d+p0\d\.dat/.test(await tree.getByRole('button').first().innerText()), true);
  await search.fill('no such thing'); await page.getByText('Nothing found').waitFor();
  await search.fill('');
  // Keys go through the lines.
  await tree.getByRole('button', { name: /^Unofficial/ }).focus(); await page.keyboard.press('ArrowDown');
  check('down to the next line', (await page.evaluate(() => document.activeElement.innerText)).startsWith('Official parts'));

  // Common forms, as a whole circle or a part of it.
  await tab('Primitives');
  const share = page.getByLabel('Part of a circle'); await share.focus(); await page.keyboard.press('Home');
  await page.getByRole('button', { name: 'Cylinder', exact: true }).hover();
  await until('a quarter', () => page.locator('.below .note').innerText(), '1-4cyli.dat - Cylinder 0.25');
  await page.waitForTimeout(400); await shot('library-common');
  // Only what the library has is offered: there is no cone for three quarters.
  const cone = page.getByRole('button', { name: 'Cone', exact: true }); same('a cone for a quarter', await cone.count(), 1);
  await share.focus(); await page.keyboard.press('ArrowRight'); await page.keyboard.press('ArrowRight');
  await until('no cone for three quarters', () => cone.count(), 0); await page.keyboard.press('Home'); await until('again', () => cone.count(), 1);
  // The second press adds it, by pointer and by keys.
  const disc = page.getByRole('button', { name: 'Disc', exact: true });
  await disc.focus(); await page.keyboard.press('Enter');
  check('marked', (await disc.getAttribute('class')) === 'on'); same('nothing added yet', await lines(), []);
  await page.keyboard.press('Enter');
  await until('added', lines, ['1 16 0 0 0 1 0 0 0 1 0 0 0 1 1-4disc.dat']);
  await page.keyboard.press('Control+z');

  // Carried into the view, back out of it, and let go in it.
  const [from, view] = [await disc.boundingBox(), await page.getByLabel('The part in 3D').boundingBox()];
  await page.mouse.move(from.x + 20, from.y + 20); await page.mouse.down();
  await page.mouse.move(view.x + 400, view.y + 300, { steps: 4 }); await until('over the view', async () => (await lines()).length, 1);
  await page.mouse.move(from.x + 20, from.y + 20, { steps: 4 }); await until('gone again', lines, []);
  await page.mouse.move(view.x + 400, view.y + 300, { steps: 4 }); await page.mouse.up();
  await until('it stays', async () => (await lines()).length, 1);
  check('at a place of the grid', /^1 16( -?(\d+|\d*\.\d\d?)){3} 1 0 0 0 1 0 0 0 1 1-4disc\.dat$/.test((await lines())[0]));
  await page.mouse.move(view.x + 200, view.y + 200); same('nothing is carried any more', (await lines()).length, 1);
  await tab('Parts'); await tree.getByRole('button', { name: '1-4disc.dat', exact: true }).focus(); await page.keyboard.press('ArrowDown');
  check('down from a line with two buttons', (await page.evaluate(() => document.activeElement.innerText)).startsWith('Unofficial parts')); await tab('Primitives');
  await page.keyboard.press('Control+z'); await until('one step back', lines, []);

  // All forms: categories unfold, and fold again.
  await page.getByRole('button', { name: 'Search all primitives' }).click();
  const forms = page.locator('.thumbnails > button');
  const folded = await forms.count(); check('categories first', folded > 10 && folded < 60);
  const ring = forms.filter({ hasText: /^Ring$/ }).first();
  same('folded', await ring.getAttribute('aria-expanded'), 'false');
  await ring.click(); await until('its forms', async () => await forms.count() > folded + 20, true);
  await shot('library-forms');
  await ring.click(); await until('folded again', () => forms.count(), folded);
  const words = page.getByLabel('Search the primitives');
  await words.fill('4-4cyl[io]'); await until('hits without categories', async () => (await forms.allInnerTexts()).sort().filter((name) => !name.includes('\\')), ['4-4cyli', '4-4cyli2', '4-4cylo']);
  check('all are forms', await page.locator('.thumbnails [aria-expanded]').count() === 0);
  await words.fill('4-4cyl['); await until('a wrong expression shows the categories', () => forms.count(), folded);
  await words.fill('');

  // Larger, smaller, scrolled and turned.
  const width = () => forms.first().evaluate((tile) => tile.clientWidth);
  const before = await width();
  await page.getByRole('button', { name: 'Smaller pictures' }).click(); await page.getByRole('button', { name: 'Smaller pictures' }).click(); await page.getByRole('button', { name: 'Smaller pictures' }).click();
  await until('smaller', async () => await width() < before, true);
  const scroll = page.locator('.pictures .scroll'), panel = await scroll.boundingBox();
  await page.mouse.move(panel.x + 60, panel.y + 200);
  await page.keyboard.down('Control'); for (let i = 0; i < 3; i++) await page.mouse.wheel(0, 100); await page.keyboard.up('Control');
  await until('larger again with the wheel', width, before);
  await page.mouse.wheel(0, 100000); await until('scrolled to the end and no farther', () => scroll.evaluate((box) => Math.round(box.scrollTop + box.clientHeight - box.scrollHeight)), 0);
  await forms.last().focus(); await page.keyboard.press('Home'); await page.keyboard.press('PageUp'); await page.waitForTimeout(400);
  await page.mouse.wheel(0, -100000); await until('and back', () => scroll.evaluate((box) => box.scrollTop), 0);
  await page.waitForTimeout(600);
  const tile = await forms.first().boundingBox(), seen = await picture(tile);
  // On Linux the middle button also pastes what was selected last.
  await page.locator('.cm-line').first().click(); await page.keyboard.press('Shift+End'); await page.waitForTimeout(200); const written = await text();
  await page.mouse.move(panel.x + 60, panel.y + 200); await page.mouse.down({ button: 'middle' }); await page.mouse.move(panel.x + 100, panel.y + 220, { steps: 4 }); await page.mouse.up({ button: 'middle' });
  await page.waitForTimeout(200); await shot('library-turned');
  same('nothing is pasted', await text(), written);
  const turned = await picture(tile); check('the pictures are turned', turned !== seen);
  await forms.first().focus(); await page.keyboard.press('Shift+ArrowLeft'); await page.waitForTimeout(200); check('also by keys', await picture(tile) !== turned);

  // Colours: what is selected, or how the part is shown.
  await tab('Colours');
  await page.getByText('Shows the main colour as Light Grey, 7').waitFor();
  check('every colour of the library', await page.locator('.swatches button').count() > 200);
  await page.getByRole('button', { name: 'Red, 4', exact: true }).last().click();
  await page.getByText('Shows the main colour as Red, 4').waitFor(); await shot('library-colours');
  await page.locator('.cm-content').click(); await page.keyboard.press('Control+End'); await page.keyboard.type('\n4 16 0 0 0 20 0 0 20 20 0 0 20 0');
  await page.getByText('Colours the selection').waitFor();
  const last = async () => (await text()).split('\n').at(-1);
  await page.getByRole('button', { name: 'Blue, 1', exact: true }).last().click();
  await until('blue', last, '4 1 0 0 0 20 0 0 20 20 0 0 20 0');
  await page.getByLabel('Mix your own').fill('#12ab34'); await until('a mixture', last, '4 0x212AB34 0 0 0 20 0 0 20 20 0 0 20 0');
  await page.getByRole('button', { name: 'Main colour 16' }).click(); await until('the main colour', last, '4 16 0 0 0 20 0 0 20 20 0 0 20 0');
  await page.getByRole('button', { name: 'All colours by name' }).click(); await page.keyboard.press('Escape');
  await page.getByRole('dialog').waitFor({ state: 'detached' }); same('closed without a choice', await last(), '4 16 0 0 0 20 0 0 20 20 0 0 20 0');
  await page.getByRole('button', { name: 'All colours by name' }).click();
  await page.getByRole('dialog').getByLabel('Search').fill('bright green'); await page.getByRole('dialog').getByRole('button', { name: /^Bright Green \d/ }).click();
  await until('by its name', last, '4 10 0 0 0 20 0 0 20 20 0 0 20 0');
  // Another colour on an own button. The selection keeps its colour.
  const own = page.locator('.swatches').first().getByRole('button');
  await own.nth(2).click({ modifiers: ['Control'] }); await page.getByText('Press the colour that goes there').waitFor();
  await page.getByRole('button', { name: /^Dark Pink, 5/ }).last().click();
  await until('the button has it', () => own.nth(2).getAttribute('aria-label'), 'Dark Pink, 5'); same('the line stays', await last(), '4 10 0 0 0 20 0 0 20 20 0 0 20 0');
  await page.reload(); await page.getByRole('button', { name: 'Throw them away' }).click(); await tab('Colours');
  await until('also the next time', () => own.nth(2).getAttribute('aria-label'), 'Dark Pink, 5');
  return done();
}
