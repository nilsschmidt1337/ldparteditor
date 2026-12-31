// What a part author does with files: new, save, open, subfile, rename, close with questions, copies, projects, STL.
// proves: INT-286 INT-324 INT-325 INT-317 INT-318 INT-319 INT-320 INT-323 INT-333 INT-334 INT-335 FMT-092a INT-331
async (page, url, pictures, start) => {
  const { check, same, until, shot, find, text, stored, ready, done } = await start();
  const tab = (name) => page.getByRole('tab', { name, exact: true });
  const tabs = () => page.locator('.open-part button[role=tab]').allInnerTexts();
  const answer = (name) => page.getByRole('dialog').getByRole('button', { name, exact: true }).click();
  const fill = async (fields) => {
    for (const [label, value] of Object.entries(fields)) await page.getByRole('dialog').getByLabel(label).fill(value);
    await page.keyboard.press('Enter');
    await page.getByRole('dialog').waitFor({ state: 'detached' });
  };
  const type = async (line) => { await page.locator('.cm-content').click(); await page.keyboard.press('Control+End'); await page.keyboard.type(line); };
  const saved = async () => { await page.keyboard.press('Control+s'); await page.locator('.open-part.on .stud').waitFor({ state: 'detached' }); };
  const mine = 'projects/My parts/parts/';

  // A new part has a header and a place, and is in the tree before it is saved.
  await page.keyboard.press('Alt+n');
  await fill({ 'File name': 'one', 'What people call it': 'First thing' });
  same('its header', (await text()).split('\n').slice(0, 5), ['0 First thing', '0 Name: one.dat', '0 Author: Ann Example [annex]', '0 !LDRAW_ORG Unofficial_Part', '0 !LICENSE Licensed under CC BY 4.0 : see CAreadme.txt']);
  check('the tree says it is new', await page.getByTitle('New, not saved yet').count() === 1);
  await type('3 4 0 0 0 10 0 0 0 0 10\n3 1 0 0 0 0 0 10 0 10 0');
  check('nothing is written before saving', !(mine + 'one.dat' in await stored()));
  await saved();
  check('saved with the ends of lines that LDraw wants', (await stored())[mine + 'one.dat']?.endsWith('\r\n3 1 0 0 0 0 0 10 0 10 0\r\n'));

  // A subfile from a line, in its place.
  await page.locator('.cm-line', { hasText: '3 1 0 0 0' }).click();
  await find('Subfile from the selection');
  await fill({ 'File name': 'ones01' });
  await tab('one.dat').click();
  check('it stands for the line: ' + (await text()).split('\n').slice(-3), (await text()).includes('\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 s\\ones01.dat'));
  await until('both are open', tabs, ['one.dat', 'ones01.dat']);
  await find('Save everything');
  await page.locator('.open-part .stud').first().waitFor({ state: 'detached' });
  check('the subfile is in its folder', (await stored())['projects/My parts/parts/s/ones01.dat']?.startsWith('0 ~\r\n0 Name: s\\ones01.dat'));

  // The order of the tabs, with the pointer and with keys, and the whole path.
  const [a, b] = [await tab('one.dat').boundingBox(), await tab('ones01.dat').boundingBox()];
  await page.mouse.move(a.x + 5, a.y + 5); await page.mouse.down(); await page.mouse.move(b.x + b.width - 5, b.y + 5, { steps: 8 }); await page.mouse.up();
  await until('dragged', tabs, ['ones01.dat', 'one.dat']);
  await page.keyboard.press('Alt+Shift+PageUp');
  await until('and back by keys', tabs, ['one.dat', 'ones01.dat']);
  same('its path', await page.locator('.open-part').nth(1).getAttribute('title'), 'My parts/parts/s/ones01.dat');

  // The tree opens files, also ones that were closed.
  await page.getByRole('button', { name: 'Close ones01.dat' }).click();
  await until('closed without a question, as it is saved', tabs, ['one.dat']);
  await page.getByRole('group', { name: 'Files' }).getByRole('button', { name: /^ones01.dat ~/ }).click();
  await until('opened again', tabs, ['one.dat', 'ones01.dat']);
  await shot('files-open');

  // Closing something that isn't saved asks. Each answer does what it says.
  await type('\n0 // a word');
  await page.keyboard.press('Alt+w'); await answer('Cancel'); await until('cancelled', async () => (await tabs()).length, 2);
  await page.keyboard.press('Alt+w'); await answer('Don\'t save'); await until('dropped', tabs, ['one.dat']);
  check('the file is as it was', !(await stored())['projects/My parts/parts/s/ones01.dat'].includes('a word'));
  await type('\n0 // a word');
  await page.keyboard.press('Alt+w'); await answer('Save'); await until('saved and closed', tabs, []);
  check('the file has the change', (await stored())[mine + 'one.dat'].includes('0 // a word'));

  // Under another name the old file stays; renamed, others follow.
  await page.getByRole('button', { name: /^one.dat/ }).first().click(); await tab('one.dat').waitFor();
  await find('Save as'); await fill({ 'File name': 'two' });
  await page.waitForFunction(() => !document.querySelector('.stud'));
  let files = await stored();
  check('with its subfile: ' + files[mine + 'two.dat'], files[mine + 'two.dat']?.includes('s\\ones01.dat'));
  check('both files are there', files[mine + 'one.dat'] && files[mine + 'two.dat']?.includes('0 Name: two.dat'));
  const copy = page.waitForEvent('download');
  await find('Save as'); await fill({ 'File name': 'all.zip' });
  same('a name with zip gives a copy with all files', (await copy).suggestedFilename(), 'all.zip');
  const chunks = []; for await (const chunk of await (await copy).createReadStream()) chunks.push(chunk);

  // A file by its number, from the library. It can't be changed there, so saving makes an own one.
  await page.keyboard.press('Control+k'); const words = page.getByRole('combobox', { name: 'Search' });
  await words.fill('2-8sphe'); await page.waitForTimeout(200); await words.fill('2-8sphe.dat'); await page.waitForTimeout(200);
  same('the same name and title in other folders', await page.getByRole('option', { name: /2-8sphe\.dat$/ }).count(), 3);
  await words.fill('3005'); await shot('files-search');
  await page.getByRole('option', { name: 'Brick 1 x 1 3005.dat' }).click(); await tab('3005.dat').waitFor();
  check('its text', (await text()).startsWith('0 Brick  1 x  1\n0 Name: 3005.dat'));
  await page.goto(url + '?open=3024.dat'); await ready(); await tab('3024.dat').waitFor();
  check('an address opens a file', (await text()).startsWith('0 Plate  1 x  1'));

  // Projects are apart from each other.
  await find('New project'); await fill({ 'Name of the project': 'Cars' });
  await page.getByRole('heading', { name: 'Cars' }).waitFor();
  check('nothing of the other project', await page.getByRole('button', { name: /^one.dat/ }).count() === 0);
  await page.keyboard.press('Alt+n'); await fill({ 'File name': 'wheel1', 'What people call it': 'Wheel' }); await saved();
  check('in its own folder', 'projects/Cars/parts/wheel1.dat' in await stored());
  await page.keyboard.press('Alt+o'); await shot('files-projects');
  await page.getByRole('dialog').getByRole('button', { name: /^My parts/ }).first().click(); await answer('Close them');
  await page.getByRole('heading', { name: 'My parts' }).waitFor();
  await until('the first project again', () => page.getByRole('button', { name: /^one.dat/ }).count(), 1);

  // A browser that lets nobody write into files of the device takes copies into the project, one by one or as an archive.
  await page.evaluate(() => { delete window.showOpenFilePicker; });
  // The browser's own window can't be used here, so its input gets the files right away.
  const open = async (...files) => {
    await page.evaluate((files) => {
      HTMLInputElement.prototype.click = function () { const data = new DataTransfer(); for (const [name, content] of files) data.items.add(new File([Uint8Array.from(content)], name)); this.files = data.files; this.dispatchEvent(new Event('change')); };
    }, files.map(([name, content]) => [name, [...Buffer.from(content)]]));
    await page.keyboard.press('Control+o');
  };
  await find('New project'); await fill({ 'Name of the project': 'Copies' }); await page.getByRole('heading', { name: 'Copies' }).waitFor();
  await open(['all.zip', Buffer.concat(chunks)]); await until('what nothing else in it needs is open', tabs, ['3024.dat', 'two.dat']);
  await until('all of the archive', async () => Object.keys(await stored()).filter((path) => path.startsWith('projects/Copies/')).sort(), ['projects/Copies/parts/s/ones01.dat', 'projects/Copies/parts/two.dat']);
  await open(['three.dat', '0 Third\r\n0 !LDRAW_ORG Unofficial_Primitive\r\n'], ['four.dat', '0 Fourth\r\n']); await until('two files at once', tabs, ['3024.dat', 'two.dat', 'three.dat', 'four.dat']);
  const there = await stored(); check('each in its folder', ['p/three.dat', 'parts/four.dat'].every((path) => 'projects/Copies/' + path in there));
  await type('0 // changed'); await saved(); check('saved in the browser', (await stored())['projects/Copies/parts/four.dat'].includes('// changed'));
  await open(['two.dat', '0 Another two']); await page.getByRole('dialog').getByText('The project has these with other content: two.dat').waitFor(); await answer('Cancel');
  same('it stays as it was', (await stored())['projects/Copies/parts/two.dat'].includes('Another'), false);
  // Of several files, each can be replaced or kept.
  await page.evaluate(async (paths) => { for (const path of paths) { const names = path.split('/'), name = names.pop(); let folder = await navigator.storage.getDirectory(); for (const part of names) folder = await folder.getDirectoryHandle(part); const writer = await (await folder.getFileHandle(name)).createWritable(); await writer.write('0 Mine'); await writer.close(); } }, ['projects/Copies/parts/two.dat', 'projects/Copies/parts/s/ones01.dat']);
  await open(['all.zip', Buffer.concat(chunks)]); await answer('Choose'); const asked = page.getByRole('dialog').getByText(/^1 of 2: /); await asked.waitFor(); const first = (await asked.innerText()).match(/has (\S+) with/)[1]; await answer('Keep it'); await page.getByRole('dialog').getByText(/^2 of 2: /).waitFor(); await answer('Replace'); await page.getByRole('dialog').waitFor({ state: 'detached' });
  const kept = async () => Object.entries(await stored()).filter(([path, content]) => path.startsWith('projects/Copies/') && content === '0 Mine').map(([path]) => path.split('/').pop()); await until('one is kept', kept, [first]);
  return done();
}
