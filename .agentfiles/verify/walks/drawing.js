// What a view shows: pictures, transparency, materials, floor, grids and styles. Do it once with WebGPU and once with
// WebGL2, and compare its pictures: `browser start webgl` draws with the other one.
async (page, url, pictures, start) => {
  const table = await start(), shot = (what) => table.shot(`drawing-${what}`);
  const { check, same, soon, run } = table;
  const colour = async ([x, y]) => (await table.pixels(x + 0.5, y + 0.5, 1, 1))[0];
  const near = (a, b, by = 3) => a.every((value, i) => Math.abs(value - b[i]) <= by);
  const square = (x, z, colour) => `4 ${colour} ${x - 10} -10 ${z} ${x - 10} 10 ${z} ${x + 10} 10 ${z} ${x + 10} -10 ${z}`;

  // Red, blue, green and yellow in one picture; red and blue glass written in both orders.
  await table.openFile('drawing.dat', ['0 Drawing', '0 Name: drawing.dat', '0 !DATA four.png',
    '0 !: iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAEklEQVR4nGP4zwAE/0Ho/38GAB7vBPzpVsU+AAAAAElFTkSuQmCC',
    '0 BFC NOCERTIFY', '0 !TEXMAP START PLANAR -50 -10 0 -30 -10 0 -50 10 0 four.png', square(-40, 0, 16), '0 !TEXMAP END',
    square(0, -5, 36), square(0, 5, 33), square(40, 5, 33), square(40, -5, 36),
    '1 334 -40 40 0 10 0 0 0 10 0 0 0 10 48\\8-8sphe.dat', '1 80 0 40 0 10 0 0 0 10 0 0 0 10 48\\8-8sphe.dat', '1 297 40 40 0 10 0 0 0 10 0 0 0 10 48\\8-8sphe.dat']);
  await run('Faces: as in reality'); await run('Light'); await run('Lines: none');
  const at = await table.front(); await page.mouse.move(5, 5); await soon(300); await shot('front');
  const corners = []; for (const p of [[-47, -7], [-33, -7], [-47, 7], [-33, 7]]) corners.push(await colour(at(...p)));
  check('a picture in the file', near(corners[0], [255, 0, 0]) && near(corners[1], [0, 0, 255]) && near(corners[2], [0, 255, 0]) && near(corners[3], [255, 255, 0]), corners);
  const [one, other, empty] = [await colour(at(0, 5)), await colour(at(40, 5)), await colour(at(20, 5))];
  check('glass looks the same in any order', near(one, other, 1) && !near(one, empty, 20), { one, other, empty });

  // proves: RND-072: what is about to be added is seen before it is there. Like the original, the view that
  // shows a part as in reality leaves it out.
  await run('Faces: own colours');
  await page.keyboard.press('8'); await table.click(at(-60, 20)); await page.mouse.move(...at(60, 20)); await soon(200);
  await shot('adding'); check('a line that is about to be added', !near(await colour(at.exact(0, 20)), empty, 20), await colour(at.exact(0, 20)));
  await page.keyboard.press('Escape'); await page.keyboard.press('Escape');

  // Several views at once, each in its own place: what is seen in the middle of one is the part and not what is beside it.
  await run('Faces: own colours'); await table.openFile('views.dat', { library: 'parts/3001.dat' }); await run('Four views'); await soon(800);
  const middles = [];
  for (const [side, height] of [[0.25, 0.25], [0.75, 0.25], [0.25, 0.75], [0.75, 0.75]]) {
    const { x, y, width, height: high } = await table.box('.scene');
    const [middle, beside] = [[0, 0], [0.22, 0.18]].map(([dx, dy]) => [x + (side + dx) * width, y + (height + dy) * high]);
    middles.push([await colour(middle), await colour(beside)]);
  }
  await shot('four'); check('each view in its place', middles.every(([middle, beside]) => !near(middle, beside, 20)), middles);
  await page.getByRole('button', { name: 'Display' }).first().click(); await soon(800); await shot('previews');
  const drawn = await page.locator('.modes canvas').evaluateAll((all) => all.map((canvas) =>
    canvas.getContext('2d').getImageData(0, 0, canvas.width, canvas.height).data.filter((value, at) => at % 4 === 3 && value > 0).length / canvas.width / canvas.height));
  check('small pictures of all styles', drawn.length > 10 && drawn.every((part) => part > 0.03), drawn);
  await page.keyboard.press('Escape'); await run('One view');

  // Pictures to look at.
  await run('Faces: as in reality'); await run('Light'); await soon(300); await shot('materials');
  await page.evaluate(() => localStorage.clear());
  for (const scheme of ['light', 'dark']) {
    await page.emulateMedia({ colorScheme: scheme }); await start();
    await table.openFile('head.dat', { library: 'parts/3626cpx0.dat' }); await run('Faces: as in reality'); await soon(600); await shot(`${scheme}-head`);
    await table.openFile('brick.dat', { library: 'parts/3001.dat' }); await run('Faces: own colours'); await soon(500); await shot(`${scheme}-brick`);
    await run('Points'); await run('Mesh lines'); await run('Stud logo'); await soon(300); await shot(`${scheme}-points`);
    await run('Points'); await run('Mesh lines'); await run('Axes'); await run('Rulers'); await run('Grid'); await soon(300); await shot(`${scheme}-axes`);
    await run('For glasses in red and cyan'); await soon(300); await shot(`${scheme}-glasses`);
    await run('For glasses in red and cyan'); await page.locator('.cm-line').filter({ hasText: /^1 16/ }).first().click(); await soon(300); await shot(`${scheme}-held`);
  }
  await page.emulateMedia({ colorScheme: null });
  return table.done();
}
