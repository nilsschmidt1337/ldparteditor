// Search, the header and the problems of a part.
async (page, url, pictures, start) => {
  const { same: is, openFile, pasted, done } = await start();
  const shot = (name) => page.screenshot({ path: `${pictures}/problems-${name}.png` });
  const settle = () => page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  const press = async (keys) => { await page.keyboard.press(keys); await settle(); };
  const button = async (name, within = page) => { await within.getByRole('button', { name, exact: true }).click(); await settle(); };
  const tab = async (name) => { await page.getByRole('tab', { name }).click(); await settle(); };
  const lines = () => page.locator('.cm-line').allTextContents();
  const place = () => page.locator('.place').innerText().then((text) => text.replace(/\s+/g, ' ').trim());

  await openFile('faulty.dat', ['0 Faulty', '0 Name: faulty.dat', '0 BFC CERTIFY CCW', '4 16 0 0 0 10 0 0 0 10 0 10 10 0', '2 4 0 0 0 10 0 0', '2 4 0 0 0 0 10 0', '1 16 0 0 0 1 0 0 0 1 0 0 0 1 s/3001s01.dat', '1 16 0 0 0 1 0 0 0 1 0 0 0 1 nowhere.dat', '0 !LPE TODO holes', '3 16 0 0 0 10 0 0 0 10 0', '3 16 0 0 0 10 0 0 0 10 0'].join('\n')); await settle(); await page.waitForTimeout(300);

  // Marks in the lines. proves: TXT-156 TXT-157 TXT-158 TXT-164 TXT-165
  const mark = (n) => page.evaluate((n) => [...document.querySelectorAll('.cm-line')[n - 1].querySelectorAll('.token-error, .token-warning, .token-hint')].map((found) => found.textContent).join(''), n);
  is('a whole line is wrong', await mark(4), '4 16 0 0 0 10 0 0 0 10 0 10 10 0'); is('a colour is wrong', await mark(5), '4'); is('a file is wrong', await mark(8), 'nowhere.dat');
  await page.locator('.cm-line').nth(3).hover({ position: { x: 80, y: 8 } }); await page.locator('.tip').waitFor(); is('says what is wrong', await page.locator('.tip').innerText(), 'Its edges cross'); await shot('marks');

  // proves: INT-372
  await page.locator('.cm-line').nth(0).click(); await press('Control+f');
  is('the search has the keys', await page.evaluate(() => document.activeElement.ariaLabel), 'Find');
  await page.keyboard.type('10 0'); await settle(); is('counted', await page.locator('.finder small').innerText(), '9 found'); is('the first while typing', await place(), '4 : 16'); await shot('find');
  await press('Enter'); is('next', await place(), '4 : 25'); await press('Shift+Enter'); is('previous', await place(), '4 : 16');
  await press('Shift+Enter'); is('from the first to the last', await place(), '11 : 25');
  await press('Enter'); await page.getByLabel('Replace with').fill('20 0'); await button('Replace and next'); is('one replaced', (await lines())[3], '4 16 0 0 0 20 0 0 0 10 0 10 10 0'); is('and on', await place(), '4 : 25');
  await button('Replace all'); is('all replaced', (await lines()).filter((line) => line.includes('10 0')), []); await button('Undo', page.locator('.toast')); is('all are one step', (await lines())[3], '4 16 0 0 0 20 0 0 0 10 0 10 10 0');
  await press('Control+z'); await page.getByLabel('Find', { exact: true }).fill('FAULTY'); await settle(); is('any case', await page.locator('.finder small').innerText(), '2 found'); await button('Aa'); is('the same case', await page.locator('.finder small').innerText(), 'Nothing found');
  await button('Aa'); await page.getByLabel('Find', { exact: true }).fill('10 0'); await settle();
  await page.locator('.cm-line').nth(4).click(); await press('Home'); await press('Shift+ArrowDown'); await press('Shift+End'); await button('In selection'); is('only in the selected lines', await page.locator('.finder small').innerText(), '2 found');
  await page.getByLabel('Find', { exact: true }).focus(); await press('Escape'); is('closed', await page.locator('.finder').count(), 0); is('the text has the keys', await page.evaluate(() => document.activeElement.className.includes('cm-content')), true);

  // A tool shows in the picture what it would do. The text and its marks stay those of the part.
  const waved = () => page.locator('.cm-line:has(.token-error)').allTextContents().then((all) => all.map((text) => text[0]));
  const before = [await lines(), await waved()]; await button('Sort'); await page.locator('.preview').waitFor();
  is('the text stays', [await lines(), await waved()], before);
  // Nobody scrolls and presses between two pictures.
  const second = async () => { const line = page.locator('.cm-line').nth(1); await line.scrollIntoViewIfNeeded(); await settle(); await line.click(); await settle(); }; await button('All tools');
  await second(); await page.evaluate(() => document.activeElement.blur()); await press('i');
  await button('Add edges'); await page.locator('.preview').waitFor(); await shot('tried'); await button('Apply'); is('new lines are at the cursor', (await lines())[2], '2 24 0 10 0 10 0 0'); await press('Control+z'); await button('Add edges'); await page.locator('.preview').waitFor();
  await tab(/^Problems/); await page.locator('.problem', { hasText: 'Its edges cross' }).locator('.problem-go').click(); await page.waitForTimeout(500); is('goes to the line of the problem', await place(), '4 : 33');
  await button('All tools'); await page.evaluate(() => document.activeElement.blur()); await press('i');

  // The list. proves: TXT-033 TXT-055 TXT-091 TXT-092
  await tab(/^Problems/); await shot('list');
  is('counts', await page.locator('.problem-counts span').innerText(), '4 errors, 2 warnings, 5 hints'); const count = () => page.locator('.tabs sup').innerText();
  const row = (text) => page.locator('.problem', { hasText: text });
  is('line of a problem', await row('Its edges cross').locator('small').innerText(), '4');
  await row('Its edges cross').locator('.problem-go').click(); await settle(); is('goes there', await place(), '4 : 33'); is('and selects it', await page.locator('.line-held').count(), 1); is('it is what is written', await page.locator('.cm-content').isVisible(), true);
  await tab(/^Problems/); await button('Uncross', row('Its edges cross')); is('repaired', await row('Its edges cross').count(), 0); is('one less', await count(), '10');
  await row('Edges have colour 24').getByRole('button', { name: 'Select' }).click(); await tab('Text'); is('all of a kind are selected', await page.locator('.line-held').count(), 2);
  await tab(/^Problems/); await button('Use 24, all 2', row('Edges have colour 24')); is('all of a kind are repaired', await count(), '8');
  await button('Copy'); await page.waitForTimeout(100); is('copied', (await pasted()).includes('line 8     : The file nowhere.dat is neither in the project'), true);
  await button('Fix all'); await shot('fixed'); is('the rest is for people', await page.locator('.problem span').allInnerTexts(), ['The file nowhere.dat is neither in the project nor in the library', "Other programs don't know this command", 'To do: holes']);
  await button('Remove', row('The file nowhere.dat')); await button('Done', row('To do')); is('nothing left', await page.locator('.text-panel').innerText(), 'No problems'); await shot('none');
  await button('Show or hide the text'); is('hidden', await page.locator('.app.no-text').count(), 1); await tab('Header'); is('shown again', await page.locator('.app.no-text').count(), 0);

  // The header.
  const field = (label) => page.getByLabel(label, { exact: true });
  is('says what the file says', [await field('Description').inputValue(), await field('File name').inputValue(), await field('Kind').inputValue(), await field('Corner direction').inputValue()], ['Faulty', 'faulty.dat', 'Unofficial_Part', 'CERTIFY CCW']); await shot('header');
  await field('Description').fill('Brick  1 x  1'); await press('Enter'); 
  // proves: WRK-039: any other licence can be written
  const own = page.getByRole('textbox', { name: 'Licence, own text' }), licence = async () => (await field('Licence').evaluate((list) => list.selectedOptions[0].label));
  is('only the known ones', await own.count(), 0); await field('Licence').selectOption({ label: 'Own text…' }); await own.fill('Ask me first'); await press('Enter'); await settle();
  is('an own one', [await licence(), await own.inputValue()], ['Own text…', 'Ask me first']);
  await field('Licence').selectOption({ label: 'CC0 1.0' }); await settle(); is('a known one again', [await licence(), await own.count()], ['CC0 1.0', 0]);
  await field('Category').selectOption('Brick'); await field('Keywords').fill('one, two\nthree'); await press('Tab'); await settle();
  await field('Author').fill(''); await press('Tab'); is('says what is missing', await page.locator('.form em').allInnerTexts(), ['There is no author']); await field('Author').fill('Ann [ann1]'); await press('Tab'); await shot('header-filled');
  // What is typed counts for the commands by keys, even before the field is left.
  await field('Description').fill('Plate'); await press('Control+z'); is('undo takes back what is typed', await field('Description').inputValue(), 'Brick  1 x  1');
  await field('Author').fill(' Ann [ann1] '); await press('Tab'); is('shown as it is written', await field('Author').inputValue(), 'Ann [ann1]');
  await tab('Text'); is('written into the part', (await lines()).slice(0, 13), ['0 Brick  1 x  1', '0 Name: faulty.dat', '0 Author: Ann [ann1]', '0 !LDRAW_ORG Unofficial_Part', '0 !LICENSE Marked with CC0 1.0 : see CAreadme.txt', '', '0 BFC CERTIFY CCW', '', '0 !CATEGORY Brick', '0 !KEYWORDS one, two', '0 !KEYWORDS three', '', '4 16 10 0 0 0 0 0 0 10 0 10 10 0']);
  is('still no problems', await page.locator('.tabs sup').count(), 0);
  return done();
}
