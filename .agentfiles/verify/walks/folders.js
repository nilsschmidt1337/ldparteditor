// Folders of the device as projects and libraries, changes by other programs, files that are dropped, changing projects.
// The browser's own window for folders can't be used, so a folder of its own storage stands for one of the device.
// proves: WRK-035 WRK-036 WRK-040 WRK-041 WRK-043 WRK-012 WRK-016 WRK-017 WRK-070 INT-327 INT-254 INT-285 INT-326
async (page, url, pictures, start) => {
  const { check, same, until, shot, find, text, stored, ready, done } = await start();
  const answer = (name) => page.getByRole('dialog').getByRole('button', { name, exact: true }).click();
  const says = (words) => page.getByRole('status').getByText(words).waitFor();
  const tabs = () => page.locator('.open-part button[role=tab]').allInnerTexts();
  // A question may follow at once.
  const fill = async (fields) => { for (const [label, value] of Object.entries(fields)) await page.getByRole('dialog').getByLabel(label).fill(value); await page.keyboard.press('Enter'); await page.getByRole('dialog').getByLabel(Object.keys(fields)[0]).waitFor({ state: 'detached' }); };
  const type = async (line) => { await page.locator('.cm-content').click(); await page.keyboard.press('Control+End'); await page.keyboard.type(line); };
  // Another program writes files.
  const put = (files) => page.evaluate(async (files) => {
    for (const [path, content] of Object.entries(files)) {
      let folder = await navigator.storage.getDirectory(); const names = path.split('/'), name = names.pop();
      for (const each of names) folder = await folder.getDirectoryHandle(each, { create: true });
      const stream = await (await folder.getFileHandle(name, { create: true })).createWritable(); await stream.write(content); await stream.close();
    }
  }, files);
  const choose = (path) => page.evaluate((path) => {
    window.showDirectoryPicker = async () => { let folder = await navigator.storage.getDirectory(); for (const name of path.split('/')) folder = await folder.getDirectoryHandle(name); return folder; };
  }, path);
  const project = (name) => page.getByRole('heading', { name, exact: true }).waitFor();
  const count = (name) => page.getByRole('button', { name: new RegExp(`^${name}`) }).innerText().then((text) => Number(text.match(/\d+$/)[0]));
  await put({
    'device/ldraw/LDConfig.ldr': '0 !COLOUR Main_Colour CODE 16 VALUE #FFFF80 EDGE #333333\n0 !COLOUR Lonely CODE 4 VALUE #C91A09 EDGE #333333\n',
    'device/ldraw/parts/77001.dat': '0 Own brick\n0 Name: 77001.dat\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 s\\77001s01.dat\n',
    'device/ldraw/parts/s/77001s01.dat': '0 ~Side\n0 Name: s\\77001s01.dat\n4 16 0 0 0 20 0 0 20 20 0 0 20 0\n',
    'device/ldraw/p/rect.dat': '0 Rectangle\n4 16 1 0 1 1 0 -1 -1 0 -1 -1 0 1\n',
    'device/waiting/parts/88001.dat': '0 Waits for its release\n4 4 0 0 0 20 0 0 20 20 0 0 20 0\n',
    'device/Trains/parts/engine.dat': '0 Engine\r\n0 Name: engine.dat\r\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 77001.dat\r\n',
    'device/none/readme.txt': 'nothing',
  });

  // The official library, and the unofficial one that belongs in it.
  await choose('device/none'); await find('Choose the folder of the official library'); await says('There is no folder “parts” in “none”');
  await choose('device/ldraw'); await find('Choose the folder of the official library');
  await until('only its files', () => count('Official parts'), 3);
  await until('with its own folder for unofficial files', () => page.evaluate(async () => { const at = await navigator.storage.getDirectory(); const folder = await (await at.getDirectoryHandle('device')).getDirectoryHandle('ldraw'); return folder.getDirectoryHandle('Unofficial').then(() => true, () => false); }), true);
  await page.getByRole('tab', { name: 'Colours', exact: true }).click(); await page.getByRole('button', { name: 'Lonely, 4' }).first().waitFor(); await page.getByRole('tab', { name: 'Parts', exact: true }).click();
  await choose('device/waiting'); await find('Choose the folder of the unofficial library'); await until('the unofficial files', () => count('Unofficial parts'), 1);

  // A folder as a project: everything in it is there, and everything new goes into it.
  await choose('device/Trains'); await find('Work in a folder of this device'); await project('Trains');
  await page.getByRole('button', { name: 'engine.dat Engine' }).click(); await until('open', tabs, ['engine.dat']);
  await type('\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 88001.dat'); await page.waitForTimeout(300); await shot('folders-project');
  await page.keyboard.press('Control+s'); await until('written into the folder', async () => (await stored())['device/Trains/parts/engine.dat'].endsWith('88001.dat\r\n'), true);
  await page.keyboard.press('Alt+n'); await fill({ 'File name': 'coach' }); await page.keyboard.press('Control+s');
  await until('a new file in it', async () => 'device/Trains/parts/coach.dat' in await stored(), true);
  await page.reload(); await project('Trains'); await until('all folders are there the next time', async () => [await count('Official parts'), await count('Unofficial parts')], [3, 1]);

  // Whoever is faster than the page only waits a little.
  await page.reload(); await page.getByRole('button', { name: /^engine\.dat/ }).first().click(); await until('open again', tabs, ['engine.dat']);

  // Another program adds a file, changes an open one and takes one away.
  await put({ 'device/Trains/parts/tender.dat': '0 Tender\n', 'device/Trains/parts/engine.dat': '0 Stronger engine\r\n' });
  await page.evaluate(async () => { let at = await navigator.storage.getDirectory(); for (const name of ['device', 'Trains', 'parts']) at = await at.getDirectoryHandle(name); await at.removeEntry('coach.dat'); });
  await find('Look for changed files'); await until('the open part says it', text, '0 Stronger engine\n');
  await page.getByRole('button', { name: 'tender.dat Tender' }).waitFor(); await until('gone', () => page.getByRole('button', { name: /^coach/ }).count(), 0);

  // Another project. Every changed part is asked about, and what stays open goes along.
  await type('0 // more'); await page.keyboard.press('Alt+n'); await fill({ 'File name': 'signal', 'What people call it': 'Signal' });
  await find('New project'); await fill({ 'Name of the project': 'My parts' });
  await page.getByRole('dialog').getByText('There is a project My parts already').waitFor(); await answer('Another name');
  await fill({ 'Name of the project': 'Stations' });
  await page.getByRole('dialog').getByText('Save changes to engine.dat?').waitFor(); await answer('Cancel'); await project('Trains');
  await find('New project'); await fill({ 'Name of the project': 'Stations' }); await answer('Save');
  // The other one has only its header, but somebody gave it a name.
  await page.getByRole('dialog').getByText('Save changes to signal.dat?').waitFor(); await answer('Don\'t save');
  await page.getByRole('dialog').getByText('Close your parts?').waitFor(); await answer('Keep them open'); await project('Stations');
  check('saved before', (await stored())['device/Trains/parts/engine.dat'].includes('// more')); same('still open', await tabs(), ['engine.dat', 'signal.dat']);
  await find('Save everything'); await until('in the new project', async () => Object.keys(await stored()).filter((path) => path.startsWith('projects/Stations/')).sort(), ['projects/Stations/parts/engine.dat', 'projects/Stations/parts/signal.dat']);
  await find('Rename the project'); await fill({ 'Name of the project': 'Stops' }); await project('Stops');
  await until('all files have moved', async () => Object.keys(await stored()).filter((path) => path.startsWith('projects/St')).sort(), ['projects/Stops/parts/engine.dat', 'projects/Stops/parts/signal.dat']);
  await page.keyboard.press('Alt+o'); const engine = page.getByRole('dialog').getByRole('button', { name: /^engine\.dat/ });
  await until('what was open in it is there by its new name', async () => (await engine.allInnerTexts()).map((text) => text.split('\n').pop()), ['Stops', 'Trains']);
  await page.keyboard.press('Escape');

  // A library whose folder is gone gives way to the usual one.
  await page.evaluate(async () => (await (await navigator.storage.getDirectory()).getDirectoryHandle('device')).removeEntry('ldraw', { recursive: true }));
  await page.reload(); await ready(); await until('the usual library in its place', async () => await count('Official parts') > 30000, true);
  await find('Use the usual libraries again'); await ready(); await until('the library of the page', async () => await count('Official parts') > 30000, true);

  // Two files with the same name are told apart, also the next time.
  await put({ 'device/a/bolt.dat': '0 Bolt of A\n', 'device/b/bolt.dat': '0 Bolt of B\n' });
  for (const [folder, name] of [['a', 'bolt.dat'], ['b', 'bolt.dat (2)']]) {
    await page.reload(); await project('Stops'); await ready();
    await page.evaluate((folder) => { window.showOpenFilePicker = async () => { let at = await navigator.storage.getDirectory(); for (const name of ['device', folder]) at = await at.getDirectoryHandle(name); return [await at.getFileHandle('bolt.dat')]; }; }, folder);
    await page.keyboard.press('Control+o'); await until('open from ' + folder, tabs, [name]);
  }
  await page.keyboard.press('Alt+o'); await page.getByRole('dialog').getByRole('button', { name: /^bolt\.dat/ }).nth(1).click();
  await until('both are open', tabs, ['bolt.dat (2)', 'bolt.dat']); await until('the first one again', text, '0 Bolt of A\n');

  // Any name can be the one of a project.
  await find('New project'); await fill({ 'Name of the project': 'Library' }); await until('beside the library itself', () => page.getByRole('heading', { name: 'Library', exact: true }).count(), 2);

  // Files that are dropped on the page: parts are opened, an STL file becomes one, others are named.
  for (const name of await tabs()) { await page.keyboard.press('Alt+w'); if (await page.getByRole('dialog').isVisible()) await answer("Don't save"); }
  await until('all closed', tabs, []); await page.getByText('Begin with a part').waitFor();
  const drop = (at, files) => page.evaluate(async ([at, files]) => {
    const data = new DataTransfer(); for (const [name, content] of files) data.items.add(new File([content], name));
    // Files of another program have handles; these have none, as in a browser without them.
    for (const type of ['dragover', 'drop']) document.querySelector(at).dispatchEvent(new DragEvent(type, { dataTransfer: data, bubbles: true, cancelable: true }));
  }, [at, files]);
  await drop('.views', [['bell.dat', '0 Bell\r\n4 16 0 0 0 20 0 0 20 20 0 0 20 0\r\n']]); await until('on the empty page', tabs, ['bell.dat']);
  const stl = 'solid a\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 10 0 0\nvertex 0 10 0\nendloop\nendfacet\nendsolid a\n';
  await drop('.views', [['clock.dat', '0 Clock\r\n'], ['photo.jpg', 'x'], ['gear.stl', stl]]); await until('on a view', tabs, ['bell.dat', 'clock.dat', 'gear.dat']);
  check('one triangle', (await text()).split('\n').filter((line) => line.startsWith('3 ')).length === 1);
  await find('What went wrong'); await page.getByRole('dialog').getByText('photo.jpg: This program opens .dat, .zip and .stl files').waitFor(); await page.keyboard.press('Escape');
  await page.keyboard.press('Alt+o'); await page.getByRole('dialog').getByRole('button', { name: /bell\.dat/ }).waitFor(); await page.keyboard.press('Escape');

  // The text and the pictures always belong to the same part. The text can be put away and shown again.
  await page.getByRole('tab', { name: 'bell.dat', exact: true }).click(); await until('its text', async () => (await text()).split('\n')[0], '0 Bell');
  await page.locator('.cm-line', { hasText: '4 16' }).click(); await page.locator('.side.right').getByText(/line 2/).waitFor();
  const lines = page.locator('.lines'); await page.getByRole('button', { name: 'Show or hide the text', exact: true }).click(); await until('put away', () => lines.isVisible(), false);
  await find('Text'); await until('shown again', () => lines.isVisible(), true); same('the same part', (await text()).split('\n')[0], '0 Bell');
  return done();
}
