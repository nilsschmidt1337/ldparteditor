// Single files of the device: what the browser forgets, where copies go, names that are the same, files that are gone. Files
// in the browser's own storage stand in for them, as no walk can use the windows of the system.
// proves: INT-313 INT-315 INT-321
async (page, url, pictures, start) => {
  const { check, same, until, shot, find, text, stored, ready, done } = await start();
  const status = (words) => page.getByRole('status').getByText(words).first().waitFor();
  const answer = (name) => page.getByRole('dialog').getByRole('button', { name, exact: true }).click();
  const asks = (words) => page.getByRole('dialog').getByText(words).first().waitFor();
  const tabs = () => page.locator('.open-part button[role=tab]').allInnerTexts();
  const isChanged = () => page.locator('.open-part.on .stud').count();
  const type = async (line) => { await page.locator('.cm-content').click(); await page.keyboard.press('Control+End'); await page.keyboard.type('\n' + line); };
  const kept = (words) => until('a copy of ' + words, async () => Object.entries(await stored()).some(([path, content]) => path.startsWith('safety/') && content.includes(words)), true);
  const crash = async () => { await page.goto(url + 'icon.svg'); await page.goto(url); await ready(); };
  // Files as the windows of the system give them. Nothing for `null`, as if somebody closed the window.
  const files = (files) => page.evaluate(async (files) => {
    let folder = await navigator.storage.getDirectory(); folder = await folder.getDirectoryHandle('device', { create: true });
    const made = [];
    for (const [path, content] of Object.entries(files)) {
      const names = path.split('/'); let place = folder;
      for (const name of names.slice(0, -1)) place = await place.getDirectoryHandle(name, { create: true });
      const file = await place.getFileHandle(names.at(-1), { create: true }); made.push(file);
      if (content !== null) { const stream = await file.createWritable(); await stream.write(content); await stream.close(); }
    }
    window.showOpenFilePicker = async () => made;
    window.showSaveFilePicker = async (options) => { window.suggested = options; return made[0]; };
  }, files);
  const open = async (all) => { await files(all); await page.keyboard.press('Control+o'); };
  const device = async (path) => (await stored())['device/' + path];
  const fill = async (command, name) => { await find(command); await page.getByRole('dialog').getByLabel('File name').fill(name); await page.keyboard.press('Enter'); };

  // Without the allowance of the last time it asks, and what was typed goes into the file and nowhere else.
  await open({ 'perm.dat': '0 perm\r\n' }); await until('open', tabs, ['perm.dat']); await type('0 // mine'); await kept('// mine');
  await page.addInitScript(() => {
    window.allowed = false;
    const refuse = (kind, name) => { const real = kind.prototype[name]; kind.prototype[name] = function (...rest) { return this.name !== 'perm.dat' || window.allowed ? real.apply(this, rest) : Promise.reject(new DOMException('no', 'NotAllowedError')); }; };
    refuse(FileSystemFileHandle, 'getFile'); refuse(FileSystemFileHandle, 'createWritable');
    FileSystemHandle.prototype.queryPermission = async function () { return this.name !== 'perm.dat' || window.allowed ? 'granted' : 'prompt'; };
    FileSystemHandle.prototype.requestPermission = async () => { window.allowed = true; return 'granted'; };
  });
  await crash(); await asks('Changes to perm.dat are still here'); await answer('Bring them back');
  await until('it is back', async () => (await text()).includes('// mine'), true);
  await page.keyboard.press('Control+s'); await asks('Use the file “perm.dat” again?'); await answer('Allow'); await until('saved', isChanged, 0);
  check('in its own file', (await device('perm.dat')).includes('// mine')); check('and in no project', !Object.keys(await stored()).some((path) => path.startsWith('projects/') && path.includes('perm')));

  // Somebody else wrote the file while the page was away.
  await type('0 // later'); await kept('// later'); await files({ 'perm.dat': '0 theirs\r\n' }); await crash(); await answer('Bring them back');
  await page.evaluate(() => { window.allowed = true; });
  await page.keyboard.press('Control+s'); await asks('perm.dat was changed elsewhere'); check('theirs is still there', (await device('perm.dat')).startsWith('0 theirs'));
  await answer('Keep mine'); await until('saved mine', isChanged, 0); check('now mine', (await device('perm.dat')).includes('// later'));

  // A copy goes where the window of the system says, beside the file at first.
  await files({ 'copy.dat': null }); await fill('Save as', 'copy');
  await status('Saved as copy.dat in a folder of this device');
  check('the copy is there', (await device('copy.dat')).includes('0 Name: copy.dat') || (await device('copy.dat')).includes('// later')); check('and no other', !Object.keys(await stored()).some((path) => path.startsWith('projects/') && path.includes('copy')));
  // Another name: nobody is told that something failed after closing the window, and the old file stays.
  await fill('Rename or move', 'other'); await status('The old file stays');
  await page.evaluate(() => { window.showSaveFilePicker = async () => { throw new DOMException('', 'AbortError'); }; });
  await page.keyboard.press('Control+s'); await page.waitForTimeout(200); check('no complaint', await page.getByText(/may not be used|isn't saved/).count() === 0); same('not saved yet', await isChanged(), 1);
  await files({ 'other.dat': null }); await page.keyboard.press('Control+s'); await status('Saved as other.dat. copy.dat is still there'); same('where the window begins', await page.evaluate(() => [suggested.suggestedName, suggested.startIn?.name]), ['other.dat', 'copy.dat']); await until('saved', isChanged, 0);

  // Files with the same name.
  await open({ 'a/bolt.dat': '0 a', 'b/bolt.dat': '0 b' }); await until('told apart', tabs, ['perm.dat', 'other.dat', 'bolt.dat', 'bolt.dat (2)']);
  await page.keyboard.press('Alt+o'); same('also later', await page.getByRole('dialog').getByRole('button', { name: /^bolt\.dat/ }).allInnerTexts().then((all) => all.map((one) => one.split('\n')[0]).sort()), ['bolt.dat', 'bolt.dat (2)']); await page.keyboard.press('Escape');
  // One that is gone isn't offered for ever.
  await page.keyboard.press('Alt+w'); await until('closed', tabs, ['perm.dat', 'other.dat', 'bolt.dat']);
  await page.evaluate(async () => { const folder = await (await navigator.storage.getDirectory()).getDirectoryHandle('device'); await folder.removeEntry('b', { recursive: true }); });
  await page.keyboard.press('Alt+o'); await page.getByRole('dialog').getByRole('button', { name: /^bolt\.dat \(2\)/ }).click(); await status('bolt.dat (2) isn\'t there any more');
  await page.keyboard.press('Alt+o'); same('it is forgotten', await page.getByRole('dialog').getByRole('button', { name: /^bolt\.dat \(2\)/ }).count(), 0); await page.keyboard.press('Escape');

  // A name that is only an ending is none, and capitals alone make no other file.
  await page.keyboard.press('Alt+n'); await page.getByLabel('File name').fill('.dat'); await page.keyboard.press('Enter'); await page.getByRole('dialog').getByText('Type a name').waitFor(); await page.keyboard.press('Escape');

  // One draft that nobody names keeps nothing else from being saved.
  await page.keyboard.press('Alt+Shift+n'); await type('0 // draft');
  await page.keyboard.press('Alt+n'); await page.getByLabel('File name').fill('named'); await page.keyboard.press('Enter'); await page.getByRole('dialog').waitFor({ state: 'detached' });
  await page.keyboard.press('Alt+Shift+s'); await asks('Save as'); await page.keyboard.press('Escape'); await status('Not saved: draft-1.dat');
  check('the other one is', 'projects/My parts/parts/named.dat' in await stored());
  await page.keyboard.press('Control+z');

  // Saving by itself when the time has come, though nobody does anything.
  await page.getByRole('tab', { name: 'named.dat', exact: true }).click(); await find('Save after so many minutes');
  await page.getByRole('dialog').getByRole('textbox', { name: 'Save after so many minutes' }).fill('1'); await page.keyboard.press('Enter'); await page.keyboard.press('Escape');
  // Time goes thirty times as fast from now on. The clock of playwright would stay in the browser for later walks.
  await page.evaluate(() => { const [wait, now] = [window.setTimeout, Date.now], since = now(); window.setTimeout = (act, time, ...rest) => wait(act, time / 30, ...rest); Date.now = () => since + (now() - since) * 30; });
  await type('0 // by the clock'); await page.waitForTimeout(500); same('not yet', await isChanged(), 1);
  await until('saved by the clock', isChanged, 0); check('it is there', (await stored())['projects/My parts/parts/named.dat'].includes('// by the clock'));

  // A folder that is dropped can be the project.
  await page.evaluate(async () => {
    const folder = await (await navigator.storage.getDirectory()).getDirectoryHandle('device');
    const data = new DataTransfer(); data.items.add(new File([], 'device'));
    DataTransferItem.prototype.getAsFileSystemHandle = async () => folder; DataTransferItem.prototype.webkitGetAsEntry = () => ({ isDirectory: true });
    document.querySelector('.scene').dispatchEvent(new DragEvent('drop', { dataTransfer: data, bubbles: true, cancelable: true }));
  });
  await asks('Work in the folder “device”?'); await answer('Work in it'); await page.getByRole('dialog').getByText(/Close your parts|Save changes/).first().waitFor(); await shot('device-folder'); await page.keyboard.press('Escape');

  // A browser that keeps nothing: the part is given to the user, who hears why.
  await page.addInitScript(() => { StorageManager.prototype.getDirectory = () => Promise.reject(new DOMException('no', 'SecurityError')); });
  await page.goto(url + 'icon.svg'); await page.goto(url); await ready(); await page.keyboard.press('Alt+n'); await page.getByLabel('File name').fill('lost'); await page.keyboard.press('Enter'); await page.getByRole('dialog').waitFor({ state: 'detached' });
  const given = page.waitForEvent('download'); await page.keyboard.press('Control+s'); same('it is given away', (await given).suggestedFilename(), 'lost.dat'); await status('This browser keeps no files here');
  return done();
}
