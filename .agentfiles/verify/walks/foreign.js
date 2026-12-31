// Files that aren't what their names say: text of other programs, no text at all, cut-off models and broken pictures.
// proves: GEB-140 INT-100
async (page, url, pictures, start) => {
  const table = await start(); const { check, same, until, shot, run, text, soon, done } = table;
  const status = (words) => page.getByRole('status').getByText(words).first().waitFor();
  const tabs = () => page.locator('.open-part button[role=tab]').allInnerTexts();
  // Files as the windows of the system give them, by their bytes.
  const give = (name, bytes) => page.evaluate(async ([name, bytes]) => {
    const folder = await (await navigator.storage.getDirectory()).getDirectoryHandle('device', { create: true });
    const file = await folder.getFileHandle(name, { create: true }), stream = await file.createWritable();
    await stream.write(new Uint8Array(bytes)); await stream.close(); window.showOpenFilePicker = async () => [file];
  }, [name, bytes]);
  const saved = async (name) => (await table.stored())['device/' + name];
  const open = async (name, content) => { await give(name, content); await page.keyboard.press('Control+o'); };
  const letters = (words) => [...words].map((letter) => letter.charCodeAt(0)), wide = (words) => [0xFF, 0xFE, ...letters(words).flatMap((code) => [code & 255, code >> 8])];

  // Text of Windows with two bytes for each letter becomes what other programs for parts read.
  await open('wide.dat', wide('0 Größe\r\n2 24 0 0 0 1 0 0')); await until('open', tabs, ['wide.dat']); same('its words', (await text()).split('\n')[0], '0 Größe');
  await page.locator('.cm-content').click(); await page.keyboard.press('Control+End'); await page.keyboard.type('\n0 // new'); await page.keyboard.press('Control+s'); await status('Saved');
  same('saved for all', await saved('wide.dat'), '0 Größe\r\n2 24 0 0 0 1 0 0\r\n0 // new\r\n');
  // What is no text isn't opened.
  await open('binary.dat', Array.from({ length: 2000 }, (_, at) => (at * 7919) % 256)); await status('binary.dat: This is no text file'); same('not open', await tabs(), ['wide.dat']);

  // A page can't look into the folder of a part, so somebody has to show it what lies there.
  await open('parent.dat', letters('0 Parent\r\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 child.dat')); await until('its tab', tabs, ['wide.dat', 'parent.dat']); await page.getByRole('tab', { name: /^Problems/ }).click();
  const lost = page.locator('.problem', { hasText: 'The file child.dat is neither in the project nor in the library' }); await lost.waitFor(); await give('child.dat', letters('0 Child\r\n3 16 0 0 0 10 0 0 0 10 0'));
  await lost.getByRole('button', { name: 'Choose it' }).click(); await until('the other part', tabs, ['wide.dat', 'parent.dat', 'child.dat']);
  await page.getByRole('tab', { name: 'parent.dat', exact: true }).click(); await until('nothing is missing', () => lost.count(), 0);
  for (const name of ['child.dat', 'parent.dat']) await page.getByRole('button', { name: `Close ${name}` }).click(); await until('closed', tabs, ['wide.dat']); await page.getByRole('tab', { name: 'Text', exact: true }).click();

  // Models that are none, or not whole.
  await open('letters.stl', letters('hello, I am not a model\n'.repeat(20))); await status('letters.stl: This is no STL file, or it is cut off');
  const model = (said, there) => [...Array(80).fill(32), said, 0, 0, 0, ...Array.from({ length: there }, (_, at) => [...new Uint8Array(new Float32Array([0, 0, 1, 0, 0, at, 10, 0, at, 0, 10, at]).buffer), 0, 0]).flat()];
  await open('half.stl', model(192, 95)); await status('only 95 of its 192 triangles are there'); same('still only one', await tabs(), ['wide.dat']);
  await open('whole.stl', model(3, 3)); await status('3 triangles'); await until('a part of it', tabs, ['wide.dat', 'whole.dat']);

  // A picture behind the part. One that can't be shown changes nothing.
  await table.openFile('sketch.dat', '0 Sketch'); await run('Front');
  const choose = async (name, content) => { await give(name, content); await run('Choose the file of the background picture'); };
  await choose('text.png', letters('no picture')); await status("text.png can't be shown"); same('no line', await text(), '0 Sketch');
  const red = await page.evaluate(async () => {
    const canvas = new OffscreenCanvas(40, 40), pen = canvas.getContext('2d'); pen.fillStyle = '#ff0000'; pen.fillRect(0, 0, 40, 40);
    return [...new Uint8Array(await (await canvas.convertToBlob({ type: 'image/png' })).arrayBuffer())];
  });
  await choose('red.png', red); await until('its line', async () => (await text()).split('\n').at(-1), '0 !LPE PNG 0 0 0 0 0 0 1 1 red.png');
  await page.locator('.cm-content').click(); await page.keyboard.press('Control+End'); await page.keyboard.press('Shift+Home'); await page.keyboard.type('0 !LPE PNG 0 0 0 0 0 0 40 40 red.png');
  const isRed = async () => { await run('Look straight at the background picture'); await soon(400); const box = await table.box('.scene'); const [[r, g, b]] = await table.pixels(box.x + box.width / 2, box.y + box.height / 2, 1, 1); return r > 200 && g < 60 && b < 60; };
  check('it shows', await isRed()); await shot('foreign-picture'); await page.keyboard.press('Control+s'); await soon(400);
  await page.reload(); await table.ready(); await page.getByRole('dialog').getByRole('button', { name: 'Throw them away' }).click(); await table.openFile('sketch.dat', ['0 Sketch', '0 !LPE PNG 0 0 0 0 0 0 40 40 red.png', '0 !LPE PNG 0 0 0 0 0 0 40 40 gone.png']); await soon(400);
  check('and also the next time', await isRed()); await page.getByRole('tab', { name: /^Problems/ }).click();
  await page.getByText('There is no picture gone.png here').waitFor(); same('the other one is known', await page.getByText('There is no picture red.png here').count(), 0); await shot('foreign-missing');
  return done();
}
