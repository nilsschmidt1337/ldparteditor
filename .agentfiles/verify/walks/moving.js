// Moving by hand: handles, the pointer without a button, arrow keys, where the handles are, steps, and the clipboard.
async (page, url, pictures, start) => {
  const table = await start(), shot = (what) => table.shot(`moving-${what}`);
  const { check, same, soon, run, click, drag, press, line } = table;
  await table.openFile('cube.dat', table.cube);
  const at = await table.front(); const key = async (...keys) => { for (const k of keys) await page.keyboard.press(k); await soon(80); };
  const yellow = '4 14 -20 0 20 20 0 20 20 24 20 -20 24 20'; const quad = () => line(4); const back = async () => { await key('Control+z'); same('undo puts it back', await quad(), yellow); };
  const by = (x, y, z) => yellow.split(' ').map((v, i) => i < 2 ? v : +v + [x, y, z][(i - 2) % 3]).join(' ');
  // Only this surface moves.
  await press('Place of the handles'); await page.getByRole('switch', { name: 'Move neighbours too' }).click(); await key('Escape', 'F3');
  await click(at(10, 10)); same('selected', (await table.notes()).split(' · ')[0], '1 quad');

  // proves: GEB-062: what dragging does
  const mode = async () => page.locator('.dock button.on').last().getAttribute('title');
  for (const [k, name] of [['2', 'Move'], ['3', 'Rotate'], ['4', 'Scale']]) { await key(k); same(`${k} is ${name}`, await mode(), name); await shot(`handles-${name}`); }
  await key('c'); check('all at once', await page.locator('.sketches').count() === 1); await shot('handles-all'); await key('1'); same('no handles', await page.locator('.sketches .handle-x').count(), 0);

  // proves: INT-040 INT-041: a handle on the page
  await key('2'); const handle = await page.locator('.sketches .area.handle-x').last().boundingBox(); const [hx, hy] = [handle.x + handle.width / 2, handle.y + handle.height / 2]; const unit = at.exact(1, 0)[0] - at.exact(0, 0)[0];
  await drag([hx, hy], [hx + 6.3 * unit, hy + 40], () => shot('dragged')); same('along x', await quad(), by(6, 0, 0)); await back();

  // proves: INT-047 INT-050 INT-051 RND-071: without a button, on one axis and on two
  // The movement begins where the pointer moves first after the key.
  const from = at(30, 30), first = at(31, 30);
  const follow = async (start, to, ...keys) => { await page.mouse.move(...from); await key(start); await page.mouse.move(...first); await key(...keys); await page.mouse.move(...to); await soon(60); await shot(`instant-${start}${keys.join('')}`); await page.mouse.click(...to); await soon(60); };
  await follow('g', at.exact(37, 34)); same('it follows', await quad(), by(5, 3, 0)); same('it stays in this mode', await mode(), 'Move'); await back();
  await follow('g', at.exact(37, 34), 'x'); same('only x', await quad(), by(5, 0, 0)); await back();
  await follow('g', at.exact(37, 34), 'Control+Shift+x'); same('not x', await quad(), by(0, 3, 0)); await back();
  await page.mouse.move(...from); await key('g'); await page.mouse.move(...first); await page.mouse.move(...at(40, 40)); await soon(); await key('Escape'); same('Escape puts it back', await quad(), yellow);
  // proves: INT-048 INT-049
  await follow('r', at(-30, 10)); check('it turned', await quad() !== yellow, await quad()); same('Rotate stays', await mode(), 'Rotate'); await back();
  await follow('s', at(90, 50)); check('it got larger or smaller', await quad() !== yellow, await quad()); same('Scale stays', await mode(), 'Scale'); await back();

  // proves: GEB-068 GEB-067 GEB-061: arrow keys
  await key('2', 'F6', 'ArrowRight'); same('one step along x', await quad(), by(1, 0, 0)); await back();
  await key('F11', 'ArrowUp', 'ArrowUp'); same('two steps along y and z', await quad(), by(0, 2, 2)); await key('Control+z'); await back();
  await key('F6', 'Control+ArrowRight'); same('a copy', (await table.lines()).filter((text) => text.startsWith('4 14')).length, 2); await back();
  await key('Escape'); await click(at(10, 10)); await key('2');

  // proves: INT-054 INT-055 INT-056 INT-058 INT-059 INT-060 INT-061 INT-062 INT-063 INT-076: where the handles are and how they point
  const place = async (name) => { await press('Place of the handles'); await page.locator('.popover').getByRole('button', { name, exact: true }).click(); await soon(80); };
  const turned = async (name, wanted) => { await key('3', 'F8', 'ArrowRight'); const now = await quad(); check(name, wanted(now), now); await back(); await key('2'); };
  await key('Shift+R'); await turned('around the middle', (now) => now.includes('12'));
  await place('To the origin'); await turned('around the origin', (now) => now.split(' ').slice(2).every((v) => [0, 20, 24].includes(Math.abs(+v))));
  const moved = async (name, wanted, axis = 'F6') => { await key(axis, 'ArrowRight'); same(name, await quad(), by(...wanted)); await back(); };
  // The handles turn with what they turn, and stay like that after undo.
  await place('To the axes of the part');
  for (const [name, axis, wanted] of [['Turn the x handle round', 'F6', [-1, 0, 0]], ['Turn the y handle round', 'F7', [0, -1, 0]], ['Turn the z handle round', 'F8', [0, 0, -1]], ['Swap the x and y handles', 'F6', [0, 1, 0]], ['Swap the x and z handles', 'F6', [0, 0, 1]], ['Swap the y and z handles', 'F7', [0, 0, 1]]]) {
    await place(name); await moved(name, wanted, axis); await place('To the axes of the part'); await moved('the axes of the part', [axis === 'F6' ? 1 : 0, axis === 'F7' ? 1 : 0, axis === 'F8' ? 1 : 0], axis);
  }
  // proves: INT-072 INT-074 INT-075: like what is near. The yellow surface looks along z.
  await key('Shift+R');
  for (const name of ['Like the nearest surface', 'Like the surfaces at the nearest edge', 'Like the surfaces at the nearest point']) { await place(name); await key('F8', 'ArrowRight'); const now = await quad(); check(name, name.endsWith('edge') ? now !== yellow : now === by(0, 0, 1) || now === by(0, 0, -1), now); await back(); }
  await key('Shift+R');

  // proves: INT-081 INT-082 INT-083 INT-084 GEB-073: steps
  const field = (name) => page.locator('.popover').getByRole('textbox', { name });
  const set = async (name, value) => { await press('Snap'); await field(name).fill(value); await page.keyboard.press('Enter'); await soon(60); await key('Escape'); };
  await set('Move', '2.5'); await key('F6', 'ArrowRight'); same('a step of 2.5', await quad(), by(2.5, 0, 0)); await back();
  await set('Turn °', '180'); await turned('half a turn', (now) => now.startsWith('4 14 20 24 20'));
  await set('Scale ×', '3'); await key('4', 'F6', 'ArrowRight'); same('three times as wide', (await quad()).split(' ')[2], '-60'); await back();
  await press('Snap'); await page.locator('.popover').getByRole('button', { name: 'Usual steps of this size' }).click(); await key('Escape', 'Escape'); await click(at(10, 10)); await key('2', 'F6', 'ArrowRight'); same('the usual step', await quad(), by(1, 0, 0)); await back();

  // proves: GEB-054 GEB-057: copy, cut and paste
  const count = (await table.lines()).length; await key('Control+c'); await soon(); await key('Control+v'); await soon(200); same('pasted', (await table.lines()).length, count + 1);
  // What was copied last is pasted, however fast the keys follow each other.
  await page.evaluate(() => navigator.clipboard.writeText('1 4 1 2 3 1 0 0 0 1 0 0 0 1 old.dat')); await key('Control+c', 'Control+v'); await soon(200); same('not what was copied before', [(await table.lines()).length, (await table.lines()).some((one) => one.includes('old.dat'))], [count + 2, false]); await key('Control+z');
  await key('Control+x'); await soon(); same('cut', (await table.lines()).length, count); await key('Control+z', 'Control+z'); same('as before', (await table.lines()).length, count);

  // proves: GEB-053 INT-068: a file goes to the handles, and loses its scale if wanted
  const file = () => line(5); await key('Escape', 'Escape', '1', 'F5'); await click(at(2, -2)); same('a file is selected', (await table.notes()).split(' · ')[0], 'stud.dat');
  await page.getByRole('textbox', { name: 'Matrix 1 1' }).fill('2'); await page.keyboard.press('Enter'); await soon(); same('twice as wide', await file(), '1 16 0 0 0 2 0 0 0 1 0 0 0 1 stud.dat');
  await run('Handles to the nearest point'); await place('To the handles'); const there = await file(); check('it is at the handles', !there.startsWith('1 16 0 0 0 ') && there.includes(' 2 0 0 0 1 0 0 0 1 stud'), there);
  await run('Selected subpart to the handles, without'); same('without its scale', (await file()).split(' ').slice(5).join(' '), '1 0 0 0 1 0 0 0 1 stud.dat');
  await key('Control+z', 'Control+z', 'Control+z'); same('as before', await file(), table.cube[5]);
  // proves: GEA-190a: pressing twice puts the handles on the only selected file. It turns around its own origin then.
  await key('Shift+R'); await click(at(2, -2)); await page.mouse.dblclick(...at(2, -2)); await soon(); await key('3', 'F6', 'ArrowRight'); const now = await file(); await shot('twice');
  check('it turned around its origin', now.startsWith('1 16 0 0 0 1 0 0 ') && now !== table.cube[5], now);
  return table.done();
}
