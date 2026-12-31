// Uses every tool once on the page: writes a part, selects lines of it, fills the form, reads the sentence, applies it
// and reads the part. One row per tool. The other walks have the tools that make something from nothing.
// proves: GEB-009 GEA-114a
async (page, url, pictures, start) => {
  const square = '4 16 -20 0 -20 -20 0 20 20 0 20 20 0 -20';
  const wall = '4 16 -20 0 -20 20 0 -20 20 20 -20 -20 20 -20';
  const across = '4 16 0 -10 -30 0 -10 30 0 10 30 0 10 -30';
  const outline = ['2 24 0 0 0 20 0 0', '2 24 20 0 0 20 0 20', '2 24 20 0 20 0 0 20', '2 24 0 0 20 0 0 0'];
  const rows = [
    // tool, part, first and last selected line, settings, lines of the part afterwards, from where it is seen
    ['Set X, Y, Z', [square], [1, 1], { 'To Y': '8' }, '4 16 -20 8 -20 -20 8 20 20 8 20 20 8 -20'],
    ['Swap axes', ['2 24 1 2 3 4 5 6'], [1, 1], {}, '2 24 2 1 3 5 4 6'],
    ['Move by a distance', ['2 24 1 2 3 4 5 6'], [1, 1], { 'Distance X': '1./4' }, '2 24 1.25 2 3 4.25 5 6'],
    ['Rotate by an angle', ['2 24 0 1 0 0 2 0'], [1, 1], { Angle: '90' }, '2 24 0 0 1 0 0 2'],
    ['Scale by a factor', ['2 24 1 2 3 4 5 6'], [1, 1], { 'Factor X': '2' }, '2 24 2 2 3 8 5 6'],
    ['Round numbers', ['2 24 1.23456 0 0 2.34567 0 0'], [1, 1], {}, '2 24 1.235 0 0 2.346 0 0'],
    ['Align', ['2 24 1 0 0 2 0 0', '2 24 5 1 0 6 1 0'], [1, 2], {}, '2 24 1 0 0 2 0 0 | 2 24 1 1 0 2 1 0'],
    ['Space evenly', ['2 24 0 0 0 0 1 0', '2 24 1 0 0 1 1 0', '2 24 9 0 0 9 1 0'], [1, 3], {}, '2 24 0 0 0 0 1 0 | 2 24 4.5 0 0 4.5 1 0 | 2 24 9 0 0 9 1 0'],
    ['Snap to grid', ['2 24 1.23456 0 0 2.34567 0 0'], [1, 1], {}, '2 24 1.23 0 0 2.35 0 0'],
    ['Colour', [square], [1, 1], { Colour: 4 }, '4 4 -20 0 -20 -20 0 20 20 0 20 20 0 -20'],
    ['Random colours', [square, wall], [1, 2], {}, '4 0x2E4C21E -20 0 -20 -20 0 20 20 0 20 20 0 -20 | 4 0x20BA499 -20 0 -20 20 0 -20 20 20 -20 -20 20 -20'],
    ['Remove colours', ['3 4 0 0 0 1 0 0 0 1 0'], [1, 1], {}, '3 16 0 0 0 1 0 0 0 1 0'],
    ['Flip direction', [square], [1, 1], {}, '4 16 -20 0 -20 20 0 -20 20 0 20 -20 0 20'],
    ['Sweep along paths', ['2 1 0 0 0 0 0 40', '2 2 0 10 0 0 10 40', '2 4 0 0 0 0 1 0', '2 5 -5 0 0 5 0 0'], [1, 4], {}, '2 1 0 0 0 0 0 40 | 2 2 0 10 0 0 10 40 | 2 4 0 0 0 0 1 0 | 2 5 -5 0 0 5 0 0 | 4 16 50 0 0 -50 0 0 -50 0 40 50 0 40'],
    ['Combine solids', ['0 !LPE CSG_QUALITY 3', '0 !LPE CSG_CIRCLE disc 4 0 0 0 10 0 0 0 1 0 0 0 10', '0 !LPE CSG_COMPILE disc'], [2, 2], {},
      '0 !LPE CSG_QUALITY 3 | 0 !LPE CSG_CIRCLE disc 4 0 0 0 10 0 0 0 1 0 0 0 10 | 0 // Inlined: 0 !LPE CSG_COMPILE disc | 3 4 8.6602545 .001 -5 -8.6602545 .001 -5 0 .001 10 | 3 4 0 0 10 -8.6602545 0 -5 8.6602545 0 -5 | 3 4 0 0 10 8.6602545 .001 -5 0 .001 10 | 3 4 0 0 10 8.6602545 0 -5 8.6602545 .001 -5 | 3 4 8.6602545 0 -5 -8.6602545 .001 -5 8.6602545 .001 -5 | 3 4 8.6602545 0 -5 -8.6602545 0 -5 -8.6602545 .001 -5 | 3 4 -8.6602545 0 -5 0 .001 10 -8.6602545 .001 -5 | 3 4 -8.6602545 0 -5 0 0 10 0 .001 10 | 0 // Inlined end: 0 !LPE CSG_COMPILE disc'],
    ['Extrude', ['2 24 0 0 0 10 0 0'], [1, 1], { 'Distance or position': '8' }, '2 24 0 0 0 10 0 0 | 4 16 0 0 0 10 0 0 10 8 0 0 8 0 | 2 24 0 0 0 0 8 0 | 2 24 10 0 0 10 8 0'],
    ['Edges where parts cross', [square, across], [1, 2], {}, `${square} | ${across} | 2 24 0 0 20 0 0 -20`],
    ['Points where lines cross', ['2 24 -10 0 0 10 0 0', '2 24 0 0 -10 0 0 10'], [1, 2], {}, '2 24 -10 0 0 10 0 0 | 2 24 0 0 -10 0 0 10 | 0 !LPE VERTEX 0 0 0'],
    ['Cut where faces cross', [square, across], [1, 1], {},
      `3 16 -20 0 -20 -20 0 20 0 0 20 | 3 16 20 0 20 20 0 -20 0 0 -20 | 3 16 -20 0 -20 0 0 20 0 0 -20 | 3 16 20 0 20 0 0 -20 0 0 20 | ${across}`],
    ['Cut with a stencil', ['4 4 -5 -5 -20 5 -5 -20 5 5 -20 -5 5 -20', '4 16 -20 -20 0 20 -20 0 20 20 0 -20 20 0'], [1, 1], {},
      '4 4 -5 -5 -20 5 -5 -20 5 5 -20 -5 5 -20 | 4 4 5 -5 0 5 5 0 -5 5 0 -5 -5 0', 'Front'],
    ['Pattern from lines', outline, [1, 4], {}, [...outline, '3 16 0 0 0 20 0 0 20 0 20', '3 16 0 0 0 20 0 20 0 0 20'].join(' | ')],
    ['Sort into halves', [square, '2 24 0 0 5 1 0 5'], [1, 1], {},
      `0 !LPE TODO SymSplitter: Section in front of the plane. | 2 24 0 0 5 1 0 5 | 0 !LPE TODO SymSplitter: Section between the plane. | ${square} | 0 !LPE TODO SymSplitter: Section behind the plane.`],
    ['Find overlapping faces', [square, '4 16 -10 0 -10 -10 0 10 10 0 10 10 0 -10'], [1, 1], {}, `${square} | 4 16 -10 0 -10 -10 0 10 10 0 10 10 0 -10`],
    ['Join close points', ['2 24 0 0 0 10 0 0', '2 24 10.001 0 0 20 0 0'], [1, 1], {}, '2 24 0 0 0 10.0005 0 0 | 2 24 10.0005 0 0 20 0 0', 'Look from above'],
    ['Join points', ['3 16 0 0 0 20 0 0 0 0 20', '2 24 20 4 0 40 7 0', '2 24 20 0 0 20 4 0'], [3, 3], {}, '3 16 0 0 0 20 2 0 0 0 20 | 2 24 20 2 0 40 7 0'],
    ['Close T-junctions', ['3 16 0 0 0 20 0 0 10 0 20', '3 16 0 0 0 10 0 0 5 0 -9', '3 16 10 0 0 20 0 0 15 0 -9'], [1, 1], {}, '4 16 5 0 -9 0 0 0 10 0 20 10 0 0 | 4 16 15 0 -9 10 0 0 10 0 20 20 0 0'],
    ['Use fewer triangles', ['3 16 0 0 0 10 0 0 0 0 10', '3 16 10 0 0 20 0 0 0 0 10', '3 16 0 0 0 0 0 -10 10 0 0', '3 16 10 0 0 0 0 -10 20 0 0'], [1, 1], {}, '3 16 0 0 0 20 0 0 0 0 10 | 3 16 0 0 0 0 0 -10 20 0 0'],
    ['Remove broken shapes', ['2 24 1 1 1 1 1 1', '3 16 0 0 0 1 0 0 2 0 0', square], [1, 1], {}, square],
    ['Lines to conditional lines', ['3 16 0 0 0 20 0 0 0 0 20', '3 16 0 0 0 0 10 -20 20 0 0', '2 24 0 0 0 20 0 0'], [3, 3], {}, '3 16 0 0 0 20 0 0 0 0 20 | 3 16 0 0 0 0 10 -20 20 0 0 | 5 24 0 0 0 20 0 0 0 0 20 0 10 -20'],
    ['Turn diagonal', ['3 16 -20 0 -20 -20 0 20 20 0 20', '3 16 20 0 20 20 0 -20 -20 0 -20'], [1, 2], {}, '3 16 -20 0 20 20 0 20 20 0 -20 | 3 16 20 0 -20 -20 0 -20 -20 0 20'],
    ['Split lines', ['2 24 0 0 0 10 0 0'], [1, 1], { Parts: '4' }, '2 24 0 0 0 2.5 0 0 | 2 24 2.5 0 0 5 0 0 | 2 24 5 0 0 7.5 0 0 | 2 24 7.5 0 0 10 0 0'],
    ['Join into rectangles', ['3 16 -20 0 -20 -20 0 20 20 0 20', '3 16 20 0 20 20 0 -20 -20 0 -20'], [1, 1], {}, '4 16 -20 0 20 20 0 20 20 0 -20 -20 0 -20'],
    ['Split into triangles', [square], [1, 1], {}, '3 16 -20 0 -20 -20 0 20 20 0 20 | 3 16 20 0 20 20 0 -20 -20 0 -20'],
    ['Subdivide', [square], [1, 1], {}, '3 16 -20 0 0 0 0 0 0 0 -20 | 3 16 0 0 20 0 0 0 -20 0 0 | 3 16 20 0 0 0 0 0 0 0 20 | 3 16 0 0 -20 0 0 0 20 0 0'],
    ['Smooth', ['3 16 0 -8 0 20 0 0 0 0 20', '3 16 0 -8 0 0 0 20 -20 0 0', '3 16 0 -8 0 -20 0 0 0 0 -20', '3 16 0 -8 0 0 0 -20 20 0 0'], [1, 4], { Strength: '.5' }, '3 16 0 -4 0 20 0 0 0 0 20 | 3 16 0 -4 0 0 0 20 -20 0 0 | 3 16 0 -4 0 -20 0 0 0 0 -20 | 3 16 0 -4 0 0 0 -20 20 0 0', 'Front'],
    ['Sort lines', ['3 16 0 0 0 1 0 0 0 1 0', '2 24 0 0 0 1 0 0'], [1, 2], {}, '2 24 0 0 0 1 0 0 | 3 16 0 0 0 1 0 0 0 1 0'],
  ];
  const table = await start(); await table.openFile('tools.dat', ['0 Tools']);
  await page.getByRole('tab', { name: 'Tools', exact: true }).click();
  const right = page.locator('.right'); const line = (n) => page.locator('.cm-line').nth(n);
  for (const [tool, part, [first, last], settings, wanted, seen] of rows) {
    if (seen) await table.run(seen);
    await table.write('0 Tools', ...part); await page.waitForTimeout(150);
    await line(first).click(); for (let n = first; n < last; n++) await page.keyboard.press('Shift+ArrowDown'); await page.waitForTimeout(150);
    const back = page.getByRole('button', { name: 'All tools' }); if (await back.count()) await back.click();
    await right.getByRole('button', { name: tool, exact: true }).click(); await page.waitForTimeout(150);
    for (const [name, value] of Object.entries(settings)) {
      if (name === 'Colour') { await page.locator('.beside button').click(); await page.locator('.popover').getByRole('button', { name: `, ${value}`, exact: false }).first().click(); continue; }
      await right.getByRole('textbox', { name, exact: true }).click(); await page.keyboard.type(value); }
    await page.waitForTimeout(250);
    const sentence = await page.locator('.result').innerText(); const button = await page.locator('.right .apply span').innerText();
    await page.screenshot({ path: `${pictures}/tool-${tool.toLowerCase().replace(/[^a-z]+/g, '-')}.png` });
    await page.locator('.right .apply').click(); await page.waitForTimeout(200);
    const found = (await page.locator('.cm-line').allInnerTexts()).slice(1).map((text) => text.trim()).join(' | ');
    table.check(`${tool}: ${sentence} [${button}]`, found === wanted, { found, wanted });
  }

  // What a tool does follows every value, and trying it leaves the part alone.
  const shown = async () => (await line(1).innerText()).trim(); const choose = async (tool) => { await right.getByRole('button', { name: tool, exact: true }).click(); await table.soon(300); };
  await table.write('0 Tools', ...rows.find(([tool]) => tool === 'Smooth')[1]); await table.soon(200); await page.keyboard.press('Control+a'); await table.soon();
  const seenAs = [];
  for (const strength of ['1', '.25', '-1']) { await choose('Smooth'); await right.getByRole('textbox', { name: 'Strength', exact: true }).fill(strength); await table.soon(300); await table.shot(`smooth-${strength}`);
    table.same('only the picture shows it', await shown(), '3 16 0 -8 0 20 0 0 0 0 20'); await page.locator('.right .apply').click(); await table.soon(); seenAs.push(await shown()); await page.evaluate(() => document.activeElement.blur()); await page.keyboard.press('Control+z'); await table.soon(); }
  table.same('smoothed as strongly as the form says', seenAs, ['3 16 0 0 0 20 0 0 0 0 20', '3 16 0 -6 0 20 0 0 0 0 20', '3 16 0 -16 0 20 0 0 0 0 20']);
  await choose('Smooth'); await table.press('All tools', right); table.same('nothing has changed', await shown(), '3 16 0 -8 0 20 0 0 0 0 20');
  // A tool remembers its settings, also after a new start.
  const rect = right.getByRole('switch', { name: 'Make rect primitives' });
  await choose('Join into rectangles'); table.same('no rect primitives at first', await rect.isChecked(), false); await rect.click(); await table.soon(1500);
  page.once('dialog', (dialog) => dialog.accept()); await start({ keeps: true }); await table.press('Throw them away'); await table.openFile('tools.dat', [square]); await table.run('Join into rectangles'); table.same('rect primitives from now on', await rect.isChecked(), true);
  return table.done();
}
