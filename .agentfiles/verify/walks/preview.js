// What a tool would do is only in the picture: the text stays the part, and saving and closing ask about it.
// proves: DLG-004
async (page, url, pictures, start) => {
  const { check, same, until, shot, text, stored, openFile, write, soon, done } = await start();
  const bar = page.locator('.preview'), dialog = page.getByRole('dialog');
  const answer = (name) => dialog.getByRole('button', { name, exact: true }).click();
  const quad = '4 16 0 0 0 10 0 0 10 10 0 0 10 0', moved = quad.replace('4 16 0 0 0 10 0 0 10', '4 16 7 0 0 17 0 0 17').replace(' 0 10 0', ' 7 10 0');
  const first = ['0 Part', '0 BFC CERTIFY CCW', quad].join('\n');
  await openFile('one.dat', first);
  const held = () => page.locator('.line-held').count();
  const tryMove = async () => {
    await page.locator('.cm-line').nth(2).click(); await until('selected', held, 1);
    await page.getByRole('tab', { name: 'Tools', exact: true }).click(); await page.locator('.right').getByRole('button', { name: 'Move by a distance', exact: true }).click();
    await page.getByRole('textbox', { name: 'Distance X' }).click(); await page.keyboard.press('Control+a'); await page.keyboard.type('7'); await bar.waitFor();
  };
  await tryMove(); await soon(400); await shot('preview');
  same('the text is the part', await text(), first); same('it says which tool', await bar.locator('span').innerText(), 'Preview of “Move by a distance”');
  // Saving asks, and each answer does what it says.
  await page.keyboard.press('Control+s'); await dialog.getByText('Apply “Move by a distance” first?').waitFor(); await shot('preview-asks'); await answer('Cancel'); check('it stays', await bar.count() === 1);
  await page.keyboard.press('Alt+w'); await dialog.getByText('Apply “Move by a distance” first?').waitFor(); await answer('Cancel'); same('still open', await page.getByRole('tab', { name: 'one.dat' }).count(), 1);
  await page.keyboard.press('Control+s'); await dialog.waitFor({ state: 'visible' }).catch(() => {}); 
  if (await dialog.count()) await answer('Apply it'); await until('applied', text, [...first.split('\n').slice(0, 2), moved].join('\n'));
  await until('and saved', async () => (await stored())['one.dat'].includes(moved), true);
  // Typing goes into the part, also while a tool is tried.
  await tryMove(); await page.locator('.cm-content').click(); await page.keyboard.press('Control+End'); await page.keyboard.type('\n2 24 0 0 0 1 1 12'); await page.keyboard.press('Backspace');
  await soon(300); same('what was typed is there', (await text()).split('\n').pop(), '2 24 0 0 0 1 1 1');
  // Escape leaves the tool wherever the keys go: in the text, in a field, in the views.
  await page.keyboard.press('Escape'); await until('left from the text', () => bar.count(), 0); await until('all tools again', () => page.locator('.right').getByRole('button', { name: 'Move by a distance', exact: true }).count(), 1);
  await tryMove(); await page.keyboard.press('Escape'); await until('left from a field', () => bar.count(), 0);
  await tryMove(); await page.locator('.scene').hover(); await page.evaluate(() => document.activeElement.blur()); await page.keyboard.press('Escape'); await until('left from the views', () => bar.count(), 0); same('what is selected stays', await held(), 1);
  await tryMove(); await bar.getByRole('button', { name: 'Apply', exact: true }).click(); await until('applied from the bar', async () => (await text()).split('\n')[2], moved.replace('4 16 7 0 0 17 0 0 17', '4 16 14 0 0 24 0 0 24').replace(' 7 10 0', ' 14 10 0'));
  // Leaving it out saves the part without it.
  await tryMove(); await page.keyboard.press('Control+s'); await dialog.waitFor(); await answer('Leave it out'); await until('without it', () => bar.count(), 0);
  await until('saved as it was', async () => (await stored())['one.dat'].includes('4 16 14 0 0 24'), true);
  return done();
}
