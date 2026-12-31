// What the program says when something can't be done, and that names say what a thing does.
async (page, url, pictures, start) => {
  const table = await start(); const { same, until, run, soon, lines, press, openFile, write, find, shot } = table;
  const field = (name) => page.locator('dialog').getByRole('textbox', { name }); const toast = () => page.locator('.toast').innerText();
  const tab = (name) => page.getByRole('tab', { name, exact: true }).click(); const right = page.locator('.right');
  const says = (what, wanted) => until(what, async () => (await toast()).includes(wanted), true);
  const put = async (text) => { await page.evaluate(() => document.activeElement?.blur()); await page.evaluate((text) => { const data = new DataTransfer(); data.setData('text/plain', text); document.body.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, dataType: 'text/plain', data: text, bubbles: true, cancelable: true })); }, text); await soon(); };

  // A new file shows its beginning, one that was open shows the place where it was left.
  const many = Array.from({ length: 200 }, (_, at) => `0 // line ${at}`);
  await openFile('long.dat', ['0 Long', ...many]); await page.locator('.cm-line').first().click(); await page.keyboard.press('Control+End'); await soon();
  const scrolled = () => page.locator('.cm-scroller').evaluate((element) => element.scrollTop); const left = await scrolled(); table.check('scrolled down', left > 500, left);
  await openFile('second.dat', ['0 Second', ...many]); await until('a new file begins at its top', scrolled, 0);
  await page.getByRole('tab', { name: 'long.dat', exact: true }).click(); await until('the other one stays where it was', scrolled, left);

  // Commands for lines work at every cursor.
  await openFile('cursors.dat', ['0 a', '0 b', '0 c', '0 d', '0 e']); const line = (at) => page.locator('.cm-line').nth(at);
  await line(1).click(); await line(3).click({ modifiers: ['Control'] }); await soon(); await page.keyboard.press('Control+/');
  await until('both lines are remarks', lines, ['0 a', '0 // 0 b', '0 c', '0 // 0 d', '0 e']);
  await page.keyboard.press('Control+/'); await until('and no longer', lines, ['0 a', '0 b', '0 c', '0 d', '0 e']);
  await page.keyboard.press('Alt+ArrowDown'); await until('both have moved', lines, ['0 a', '0 c', '0 b', '0 e', '0 d']);
  await page.keyboard.type('!'); await until('with their cursors', lines, ['0 a', '0 c', '0 b!', '0 e', '0 d!']);

  // What can't be pasted says which line is wrong.
  await put('2 24 0 0 0 1 0 0\nnot a line'); await says('names the line', 'line 2 of what was copied'); same('adds nothing', (await lines()).length, 5);
  await run('Keys'); await page.locator('dialog').waitFor(); await put('2 24 0 0 0 1 0 0'); same('nothing gets behind a dialog', (await lines()).length, 5); await page.keyboard.press('Escape');

  // A message lasts by its own time: neither a menu nor a change that takes away what it offers ends it earlier.
  const end = () => page.locator('.toast').evaluate((element) => { const [stay] = element.getAnimations(); return stay.ready.then(() => Math.round(stay.startTime + stay.effect.getComputedTiming().endTime)); });
  await put('not a line'); await says('is told', 'Copy something first'); const wanted = await end(); await soon(400);
  await page.getByRole('button', { name: 'Layout' }).click(); await page.locator('.popover').waitFor(); same('ends when it would', await end(), wanted); await page.keyboard.press('Escape');
  await write('0 Flip', '4 4 -5 -20 -5 -5 -20 5 5 -20 5 5 -20 -5'); await line(1).click(); await tab('Tools'); await press('Flip direction', right); await right.locator('.apply').click();
  const undo = page.locator('.toast button'); await undo.waitFor(); const later = await end(); await soon(400); await page.evaluate(() => document.activeElement?.blur()); await page.keyboard.press('Control+z'); await until('offers nothing more', () => undo.count(), 0); same('and ends when it would', await end(), later);

  // Names and explanations of tools.
  await page.keyboard.press('Control+k'); await page.getByRole('combobox', { name: 'Search' }).fill('rotate'); await soon();
  const rows = await page.locator('.commands .row').evaluateAll((all) => all.map((row) => row.querySelector('span')?.innerText)); same('no name is there twice', rows.length, new Set(rows).size); await page.keyboard.press('Escape');
  await tab('Tools'); await write('0 Tools', '4 4 -5 -20 -5 -5 -20 5 5 -20 5 5 -20 -5', '4 16 -20 0 -20 -20 0 20 20 0 20 20 0 -20'); await line(1).click();
  await run('Look from above'); await press('Cut with a stencil', right); const seen = right.locator('.field', { hasText: 'Seen from' }).getByRole('button');
  same('from where it looks', await seen.innerText(), 'Top'); await until('cuts', () => right.locator('.result').innerText(), '1 piece and 1 cut surface.'); await shot('stencil');
  await seen.click(); await page.locator('.popover').getByRole('button', { name: 'Front', exact: true }).click(); await until('another side', () => seen.innerText(), 'Front'); await until('sees nothing to cut', () => right.locator('.result').innerText(), 'Nothing here to change.');
  await press('All tools', right); await press('Sweep along paths', right); table.check('says which colours count', /paths 1 and 2, the shape 5/.test(await right.locator('.note').innerText())); await shot('sweep'); await press('All tools', right);

  // A picture keeps its file until it gets another one.
  await write('0 Picture', '0 !LPE PNG 0 0 0 0 0 0 1 1 a.png'); await line(1).click(); await tab('Selection'); const file = page.getByRole('textbox', { name: 'File of the picture' });
  await file.fill(''); await page.keyboard.press('Tab'); await says('needs a file', 'A picture needs a file'); await until('shows the one it has', () => file.inputValue(), 'a.png');

  // Files that use another one follow its name.
  const make = async (kind, name) => { await run('New part'); await page.locator('dialog').getByLabel('What it is').selectOption({ label: kind }); await field('File name').fill(name); await page.locator('dialog .apply').click(); await until(`made ${name}`, () => page.getByRole('tab', { name: `${name}.dat` }).count(), 1); };
  await make('Subpart', 'used'); await page.locator('.cm-line').last().click(); await page.keyboard.type('4 16 0 0 0 10 0 0 10 0 10 0 0 10'); await page.keyboard.press('Control+s'); await soon(300);
  await make('Part', 'user'); await page.locator('.cm-line').last().click(); await page.keyboard.type('1 16 0 0 0 1 0 0 0 1 0 0 0 1 s\\used.dat'); await page.keyboard.press('Escape'); await page.keyboard.press('Control+s'); await soon(300);
  await press('Close user.dat'); await page.getByRole('tab', { name: 'used.dat' }).click();
  await run('Rename or move'); await field('File name').fill('new'); await page.locator('dialog .apply').click();
  await says('names those that use it', 'Save these too, as they use its new name now: user.dat'); await until('still shows the renamed one', () => page.getByRole('tab', { name: 'new.dat' }).getAttribute('aria-selected'), 'true');
  await page.getByRole('tab', { name: 'user.dat' }).click(); await until('uses the new name', async () => (await lines()).find((each) => each.startsWith('1 ')), '1 16 0 0 0 1 0 0 0 1 0 0 0 1 s\\new.dat'); await shot('renamed');

  // Messages lie over what is open, and lists say when they are empty.
  await run('Keys'); await page.locator('dialog').getByLabel('Search').fill('zzzz'); await until('nothing found', () => page.locator('dialog').getByText('Nothing found').count(), 1); await page.keyboard.press('Escape'); await page.keyboard.press('Escape'); await tab('Primitives');
  await page.getByRole('button', { name: 'Search all primitives' }).click(); await page.locator('.pictures button').first().waitFor(); await page.locator('.pictures button').first().hover();
  await until('a category has its own name', async () => /\.dat - /.test(await page.locator('.pictures').locator('xpath=..').innerText()), false);
  for (let i = 0; i < 16; i++) await run('New view below'); await says('as many views as there can be', "There can't be more than 16 views");
  return table.done();
}
