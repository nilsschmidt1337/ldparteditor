// The panel for what is selected: a point, a shape, a subpart and a picture behind the part.
async (page, url, pictures, start) => {
  const table = await start(), shot = (what) => table.shot(`panel-${what}`);
  const { check, same, run, press, soon, line, lines } = table;
  const panel = page.locator('aside, .panel').last(), field = (name) => page.getByRole('textbox', { name, exact: true });
  const type = async (name, value) => { await field(name).fill(value); await field(name).press('Enter'); await soon(); };
  await table.openFile('cube.dat', table.cube);
  const at = await table.front();
  // proves: INT-357: a single point has fields, and moves in every line that uses it
  await page.keyboard.press('F2'); await table.click(at(20, 24)); await shot('point');
  same('where the point is', await Promise.all(['X', 'Y', 'Z'].map((name) => field(name).inputValue())), ['20', '24', '20']);
  await type('Y', '30'); same('it moved', await line(4), '4 14 -20 0 20 20 0 20 20 30 20 -20 24 20');
  await type('X', '10*2+4'); same('formulas count', await line(4), '4 14 -20 0 20 20 0 20 24 30 20 -20 24 20');
  await type('X', '20'); await type('Y', '0');
  check('another point is there already', (await page.getByText('There is another point already.').count()) === 1); await shot('taken');
  same('so nothing moved', await line(4), '4 14 -20 0 20 20 0 20 20 30 20 -20 24 20');
  await press('Join both points'); same('now both are one', await line(4), '3 14 -20 0 20 20 0 20 -20 24 20');
  for (let i = 0; i < 4; i++) await run('Undo');
  same('undo goes back step by step', await line(4), table.cube[4]);
  // proves: GEA-197 WRK-114: a copied point can be put somewhere else
  await table.click(at(20, 24)); await press('Copy'); await table.click(at(-20, 24)); await press('Paste');
  check('it asks before it joins', (await page.getByText('There is another point already.').count()) === 1);
  await table.click(at(20, 24)); check('and only for that point', (await page.getByText('There is another point already.').count()) === 0);
  await page.keyboard.press('Escape'); same('nothing happened', await line(4), table.cube[4]);
  // proves: INT-097a: each change of a field is one step, and everything follows
  await page.keyboard.press('F3'); await table.click(at(10, 12)); await shot('shape');
  await type('Y of point 3', '40'); await type('Y of point 4', '40'); same('two changes', await line(4), '4 14 -20 0 20 20 0 20 20 40 20 -20 40 20');
  same('the text of the line follows', await page.locator('.source').innerText(), '4 14 -20 0 20 20 0 20 20 40 20 -20 40 20');
  await run('Undo'); same('one step back', await line(4), '4 14 -20 0 20 20 0 20 20 40 20 -20 24 20');
  same('the field follows', await field('Y of point 4').inputValue(), '24'); await run('Undo');
  await field('Y of point 3').focus(); await page.keyboard.press('ArrowUp'); await soon(); check('an arrow key goes one step', (await line(4)) !== table.cube[4]); await run('Undo');
  // What is typed counts for the arrow keys before it is finished, and what is no number doesn't stay.
  await field('Y of point 3').fill('30'); await page.keyboard.press('ArrowUp'); await soon(); check('from what is typed', /^3[01]/.test(await field('Y of point 3').inputValue()), await field('Y of point 3').inputValue()); await run('Undo');
  await type('Y of point 3', '1+'); same('what is no number is marked', await field('Y of point 3').getAttribute('aria-invalid'), 'true'); await page.keyboard.press('Tab'); same('and stays to be corrected', await field('Y of point 3').inputValue(), '1+'); same('and changes nothing', await line(4), table.cube[4]); await page.keyboard.press('Shift+Tab'); await page.keyboard.press('Escape'); same('or to be given up', await field('Y of point 3').inputValue(), '24');
  await page.getByTitle('Show all colours').click(); await soon(); same('the colour leads to all colours', await page.getByRole('tab', { name: 'Colours' }).getAttribute('aria-selected'), 'true'); await page.getByRole('tab', { name: 'Parts' }).click();
  await page.locator('.cm-line').nth(6).click(); await soon(300); await type('Length', '50'); same('a length', await line(6), '0 !LPE DISTANCE 24 0 0 0 50 0 0'); await run('Undo');
  await page.locator('.cm-line').nth(5).click(); await soon(300); await shot('subpart'); await type('Position X', '5'); same('a subpart', await line(5), '1 16 5 0 0 1 0 0 0 1 0 0 0 1 stud.dat'); await run('Undo');
  await page.keyboard.press('F3'); await table.click(at(10, 12)); await press('Duplicate'); same('a copy lies on top', await line(8), table.cube[4]); await table.until('and is what is selected', () => page.locator('.cm-line').evaluateAll((all) => all.flatMap((each, at) => (each.classList.contains('line-held') ? [at] : []))), [8]); await run('Undo');
  // An edge has the edge colour of the main colour, in the panel as in the text and the views.
  await page.keyboard.press('Escape'); await page.getByRole('tab', { name: 'Colours' }).click(); await page.getByRole('button', { name: 'Black, 0', exact: true }).last().click();
  await page.locator('.cm-line').nth(7).click(); await soon(300);
  const shown = (place) => page.locator(`${place} .chip`).last().evaluate((chip) => chip.style.getPropertyValue('--chip'));
  same('one edge colour', await shown('.panel'), await shown('.cm-content')); await page.getByRole('tab', { name: 'Parts' }).click();
  await page.keyboard.press('Escape'); await page.locator('.tree .row', { hasText: 'stud.dat' }).getByText('stud.dat', { exact: true }).click(); await soon();
  same('a used file selects the lines that use it', await table.notes().then((notes) => notes.split(' · ')[0]), 'stud.dat');
  // proves: INT-100: a picture file is chosen and shown
  await page.evaluate(async () => {
    const canvas = document.createElement('canvas'); [canvas.width, canvas.height] = [40, 30]; const draw = canvas.getContext('2d');
    draw.fillStyle = '#00f'; draw.fillRect(0, 0, 40, 30); draw.fillStyle = '#0f0'; draw.fillRect(0, 0, 20, 15);
    const blob = await new Promise((done) => canvas.toBlob(done)), root = await navigator.storage.getDirectory(), handle = await root.getFileHandle('front.png', { create: true });
    const w = await handle.createWritable(); await w.write(blob); await w.close(); window.showOpenFilePicker = async () => [handle];
  });
  await run('Choose the file of the background picture'); await soon(500); await shot('picture');
  same('a line for it', await line(8), '0 !LPE PNG 0 0 0 0 0 0 1 1 front.png');
  // proves: INT-102 INT-103 INT-104: its place, angles and size
  const fields = { 'Position X': '-40', 'Position Y': '1', 'Position Z': '30', 'Turned around Y': '10', 'Turned around X': '5', 'Turned around Z': '15', 'Half of the size X': '40', 'Half of the size Y': '30' };
  for (const [name, value] of Object.entries(fields)) await type(name, value);
  same('all fields', await line(8), '0 !LPE PNG -40 1 30 10 5 15 40 30 front.png'); await shot('picture-placed');
  await run('Undo'); same('each is one step', await line(8), '0 !LPE PNG -40 1 30 10 5 15 40 1 front.png');
  await press('Delete'); same('it is gone', (await lines()).length, 8);
  // Every digit and the sign can be read, also of long numbers.
  await table.openFile('long.dat', ['2 24 -119.2388 -23.5 147.0711 -100.5 -12.25 130.375']); await page.keyboard.press('Control+a'); await soon(300); await shot('long');
  const cut = await page.locator('.xyz input').evaluateAll((all) => all.filter((input) => input.scrollWidth > input.clientWidth).map((input) => input.value)); same('nothing is cut off', cut, []);
  return table.done();
}
