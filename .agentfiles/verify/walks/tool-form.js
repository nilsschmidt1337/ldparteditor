// Fills the fields of tools in every way: letter by letter, as a formula, with keys, wheel and drags, and from what is
// selected.
// proves: INT-358 DLG-004 DLG-006 GEA-160 GEB-036A GEB-047B
async (page, url, pictures, start) => {
  const { same: is, openFile, pasted, shot: picture, done } = await start(); const shot = (name) => picture(`form-${name}`);
  const part = '0 Test\n2 4 0 0 0 1 0 0\n2 2 0 0 0 0 1 0\n4 16 -20 0 -20 -20 0 20 20 0 20 20 0 -20\n4 16 -20 0 -20 20 0 -20 20 20 -20 -20 20 -20';
  await openFile('form.dat', part);
  const tool = async (name) => { await page.getByRole('tab', { name: 'Tools' }).click(); const back = page.getByRole('button', { name: 'All tools' }); if (await back.count()) await back.click(); await page.locator('.right').getByRole('button', { name, exact: true }).click(); await page.waitForTimeout(400); };
  const field = (name) => page.getByRole('textbox', { name, exact: true });
  const value = (name) => field(name).inputValue();
  const said = async () => { await page.waitForTimeout(400); return [await page.locator('.result').innerText(), await page.locator('.right .apply span').innerText()]; };
  await page.getByRole('tab', { name: 'Tools' }).click(); await shot('list');

  await tool('Add edges'); await shot('edges');
  is('missing edges', await said(), ['1 edge.', 'Add 1 line']);
  // the first click takes everything, the second one sets the cursor
  await field('Sharp from').click(); await page.keyboard.type('95');
  is('typed over', await value('Sharp from'), '95'); is('counts at once', await said(), ['1 edge and 1 conditional line.', 'Add 2 lines']);
  await field('Sharp from').click(); await page.keyboard.press('End'); await page.keyboard.press('Backspace'); is('cursor at the end', await value('Sharp from'), '9');
  await page.keyboard.press('ArrowUp'); is('key', await value('Sharp from'), '10');
  await field('Sharp from').hover(); await page.mouse.wheel(0, -100); await page.waitForTimeout(100); is('wheel', await value('Sharp from'), '11');
  await page.keyboard.press('Control+a'); await page.keyboard.type('500'); await page.keyboard.press('Tab'); is('limit', await value('Sharp from'), '180');
  await field('Sharp from').click(); await page.keyboard.type('30*'); await page.keyboard.press('Enter'); await page.waitForTimeout(100); await shot('wrong');
  is('wrong', await field('Sharp from').getAttribute('aria-invalid'), 'true');
  await page.keyboard.type('2'); await page.keyboard.press('Enter'); await page.waitForTimeout(100); is('formula', await value('Sharp from'), '60');
  is('its result', await said(), ['1 edge.', 'Add 1 line']);
  await page.keyboard.press('Enter'); await page.waitForTimeout(400); is('Enter applies', await page.locator('.cm-line').count(), 6);
  await page.keyboard.press('Escape'); await page.keyboard.press('Control+z');

  // Another decimal sign, what is no number, and what is too large, which Enter shows before it applies anything.
  await page.keyboard.press('Control+a'); await tool('Move by a distance'); const across = field('Distance X');
  await across.click(); await page.keyboard.type('10,5'); await page.waitForTimeout(100); is('a comma counts at once', await across.inputValue(), '10,5');
  await page.keyboard.press('Tab'); is('and is a decimal point', await across.inputValue(), '10.5');
  await across.click(); await page.keyboard.type('1/2'); await page.keyboard.press('Enter'); await page.waitForTimeout(100); is('divided', await across.inputValue(), '.5');
  await page.keyboard.press('Control+a'); await page.keyboard.type('abc'); await page.keyboard.press('Tab'); await page.waitForTimeout(100);
  is('what is no number stays with its mark', [await across.inputValue(), await across.getAttribute('aria-invalid')], ['abc', 'true']);
  await across.click(); await page.keyboard.type('.5'); await page.keyboard.press('Tab'); is('until it is one', await across.getAttribute('aria-invalid'), 'false');
  await tool('Primitive'); const count = await page.locator('.cm-line').count();
  await page.getByRole('combobox', { name: 'Shape' }).selectOption('ring'); await field('Inner radius').click(); await page.keyboard.type('99999'); await page.keyboard.press('Enter'); await page.waitForTimeout(300);
  is('Enter shows the limit first', [await field('Inner radius').inputValue(), await page.locator('.cm-line').count()], ['1000', count]);
  await page.getByRole('combobox', { name: 'Shape' }).selectOption('circle'); await page.getByRole('combobox', { name: 'Edges of a full circle' }).selectOption('own'); await field('Number of edges').click(); await page.keyboard.type('10'); await page.waitForTimeout(300);
  is('no quarter of ten edges', (await said())[0], "A circle with 10 edges can't be divided into quarters."); await page.keyboard.press('Escape');

  // axes from the selected lines, and a text to take along
  await page.locator('.cm-line').nth(1).click(); await page.keyboard.press('Shift+ArrowDown'); await page.waitForTimeout(200);
  await tool('Slanted matrix'); await shot('slant');
  is('axes', [await page.locator('.xyz input').evaluateAll((all) => all.map((one) => one.value).join(' '))], ['0 0 0 1 0 0 0 0 0 0 1 0']);
  await page.getByRole('button', { name: 'Copy' }).click(); await page.waitForTimeout(200);
  is('copied', await pasted(), '1 16 .5 .5 0 .5 0 0 0 .5 0 0 0 1 ');

  // a place, dragged by its letter, from the handles, and for the handles
  await page.locator('.cm-line').nth(3).click(); await page.waitForTimeout(200);
  await tool('Set X, Y, Z'); await shot('set');
  await field('To X').click(); await page.keyboard.type('5'); await page.waitForTimeout(200);
  is('typing marks the axis', await page.getByRole('button', { name: 'X', exact: true }).getAttribute('aria-pressed'), 'true');
  const letter = await page.locator('.xyz .axis.y').first().boundingBox();
  await page.mouse.move(letter.x + 4, letter.y + 8); await page.mouse.down(); await page.mouse.move(letter.x + 26, letter.y + 8, { steps: 6 }); await page.mouse.up();
  await page.waitForTimeout(200); is('dragged', await value('To Y'), '.05');
  await field('To Y').click(); await page.keyboard.press('Control+a'); await page.keyboard.type('10*10');
  await page.mouse.move(letter.x + 4, letter.y + 8); await page.mouse.down(); await page.mouse.move(letter.x + 26, letter.y + 8, { steps: 6 }); await page.mouse.up();
  await page.waitForTimeout(200); const dragged = await value('To Y'); is(`a drag goes on from what was typed: ${dragged}`, dragged > 100 && dragged < 101, true);
  const lines = await page.locator('.cm-content').innerText();
  await page.getByRole('button', { name: 'Take from' }).first().click(); await page.waitForTimeout(200); await shot('offers');
  await page.getByRole('button', { name: 'Put the handles here' }).click(); await page.waitForTimeout(300); await shot('handles');
  is('the part is the same', await page.locator('.cm-content').innerText(), lines);
  await field('To X').click(); await page.keyboard.type('0'); await page.getByRole('button', { name: 'Take from' }).first().click();
  await page.getByRole('button', { name: 'Handles', exact: true }).click(); await page.waitForTimeout(200); is('from the handles', await value('To X'), '5');

  await tool('Colour'); await shot('colour');
  await page.locator('.beside button').click(); await page.waitForTimeout(200); await shot('colours');
  await page.locator('.popover .swatches button').nth(4).click(); is('coloured', (await said())[1], 'Change 1 line');
  await tool('Rotate by an angle'); await shot('rotate');
  await tool('Align'); await shot('align');
  await tool('Snap to grid'); await shot('snap');
  await page.getByRole('button', { name: 'All tools' }).click(); await page.getByRole('tab', { name: 'Colours' }).click(); await shot('panel');
  await page.locator('.left .swatches button').nth(4).click(); await page.waitForTimeout(200);
  is('the panel colours the selection', (await page.locator('.cm-line').nth(3).innerText()).startsWith('4 4 '), true);

  // turning the wheel is one step for undo, and another one after something was typed
  await page.getByRole('tab', { name: 'Selection' }).click(); await page.waitForTimeout(200);
  const x = field('X of point 1'), wheel = async () => { await page.mouse.wheel(0, -100); await page.waitForTimeout(100); };
  await x.click(); await x.hover(); await wheel(); await wheel(); await page.keyboard.press('Control+a'); await page.keyboard.type('7'); await page.keyboard.press('Enter');
  await wheel(); await wheel(); is('turned', Number(await x.inputValue()) > 7, true);
  await page.evaluate(() => document.activeElement.blur()); await page.keyboard.press('Control+z'); await page.waitForTimeout(200); is('undo brings back what was typed', await x.inputValue(), '7');
  return done();
}
