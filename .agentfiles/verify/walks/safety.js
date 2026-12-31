// Nothing gets lost: the page goes away before and in the middle of saving, and another program writes the same file.
// proves: INT-314
async (page, url, pictures, start) => {
  const { check, same, until, shot, find, text, stored, ready, done } = await start();
  const mine = 'projects/My parts/parts/one.dat';
  const answer = (name) => page.getByRole('dialog').getByRole('button', { name, exact: true }).click();
  const type = async (line) => { await page.locator('.cm-content').click(); await page.keyboard.press('Control+End'); await page.keyboard.type('\n' + line); };
  const kept = (words) => until('a copy of ' + words, async () => Object.entries(await stored()).some(([path, content]) => path.startsWith('safety/') && content.includes(words)), true);
  const isChanged = () => page.locator('.open-part.on .stud').count();

  await page.keyboard.press('Alt+n');
  await page.getByLabel('File name').fill('one'); await page.keyboard.press('Enter');
  await type('0 // never saved'); await kept('never saved');
  check('the file isn\'t there yet', !(mine in await stored()));

  // The page goes away without a warning that it could show: this is what a crash leaves.
  const crash = async () => { await page.goto(url + 'icon.svg'); await page.goto(url); await ready(); };
  await crash();
  await page.getByRole('dialog').getByText('Changes to one.dat are still here.').waitFor(); await shot('safety-offer');
  await answer('Bring them back');
  await until('it is back', async () => (await text()).includes('0 // never saved'), true);
  await page.keyboard.press('Control+s'); await until('saved', isChanged, 0);

  // A save that ends at any of its steps leaves the file whole, and what was typed is offered again.
  const steps = ['createWritable', 'write', 'close'];
  for (const [at, step] of steps.entries()) {
    const old = (await stored())[mine];
    await type(`0 // round ${at}`); await kept(`round ${at}`);
    await page.evaluate((step) => {
      const target = step === 'createWritable' ? FileSystemFileHandle.prototype : FileSystemWritableFileStream.prototype;
      const real = target[step];
      target[step] = function (...rest) {
        // Copies are still written: only the part itself is stopped.
        const isPart = step !== 'createWritable' || this.name === 'one.dat';
        if (step === 'createWritable' && !isPart) return real.apply(this, rest);
        window.stopped = true; return new Promise(() => {});
      };
    }, step);
    await page.keyboard.press('Control+s');
    await until(`${step} was reached`, () => page.evaluate(() => Boolean(window.stopped)), true);
    await crash();
    same(`the file after ${step} ended early`, (await stored())[mine], old);
    await answer('Bring them back');
    await until(`round ${at} is back`, async () => (await text()).includes(`0 // round ${at}`), true);
    await page.keyboard.press('Control+s'); await until('saved', isChanged, 0);
    check(`round ${at} is saved`, (await stored())[mine].includes(`0 // round ${at}`));
  }

  // The page fails while it writes and goes on.
  await type('0 // full');
  await page.evaluate(() => {
    const real = FileSystemFileHandle.prototype.createWritable;
    FileSystemFileHandle.prototype.createWritable = async function () {
      const stream = await real.call(this);
      if (this.name === 'one.dat') {
        FileSystemFileHandle.prototype.createWritable = real;
        stream.close = () => Promise.reject(new DOMException('no space', 'QuotaExceededError'));
      }
      return stream;
    };
  });
  await page.keyboard.press('Control+s');
  await page.getByRole('status').getByText('There is no space left').waitFor();
  check('it still says that it isn\'t saved', await isChanged() === 1);
  await page.keyboard.press('Control+s'); await until('saved the second time', isChanged, 0);

  // Another program writes the file.
  const write = (words) => page.evaluate(async (words) => {
    let folder = await navigator.storage.getDirectory();
    for (const name of ['projects', 'My parts', 'parts']) folder = await folder.getDirectoryHandle(name);
    const stream = await (await folder.getFileHandle('one.dat')).createWritable(); await stream.write(words); await stream.close();
  }, words);
  await type('0 // mine');
  await write('0 Theirs\r\n0 // theirs\r\n');
  await page.keyboard.press('Control+s');
  await page.getByRole('dialog').getByText('one.dat was changed elsewhere').waitFor(); await shot('safety-elsewhere');
  await answer('Cancel'); check('nothing is replaced unasked', (await stored())[mine].includes('theirs'));
  await page.keyboard.press('Control+s'); await answer('Take the other version');
  await until('their version', text, '0 Theirs\n0 // theirs\n');
  await page.keyboard.press('Control+z'); check('one step back is mine', (await text()).includes('0 // mine'));
  await page.keyboard.press('Control+s'); await until('saved mine', isChanged, 0);
  check('mine is there', (await stored())[mine].includes('0 // mine'));

  // Without own changes, theirs are taken when the window is used again.
  await write('0 Theirs again\r\n');
  await page.evaluate(() => window.dispatchEvent(new Event('focus')));
  await until('noticed', async () => (await text()).startsWith('0 Theirs again'), true);

  // Saving by itself, after the user turned to something else.
  await page.evaluate(() => 0); await find('Save after so many minutes');
  await page.getByRole('dialog').getByRole('textbox', { name: 'Save after so many minutes' }).fill('1'); await page.keyboard.press('Enter'); await page.keyboard.press('Escape');
  await type('0 // by itself'); await page.evaluate(() => window.dispatchEvent(new Event('blur')));
  await until('saved by itself', isChanged, 0);
  check('it is in the file', (await stored())[mine].includes('0 // by itself'));

  // What was saved isn't offered again.
  await crash(); await page.waitForTimeout(300);
  check('nothing is offered', await page.getByRole('dialog').count() === 0);
  await until('and no copy stays', async () => Object.keys(await stored()).filter((path) => path.startsWith('safety/')), []);

  // Two windows work in two projects. After a crash, a part goes back into the one it was in.
  const heading = (window, name) => window.getByRole('heading', { name, exact: true }).waitFor();
  await page.getByRole('button', { name: /^one\.dat/ }).first().click(); await type('0 // at home'); await kept('at home');
  const other = await page.context().newPage(); await other.goto(url); await heading(other, 'My parts'); await other.getByRole('button', { name: /^Official parts [1-9]/ }).waitFor();
  await page.evaluate(() => { globalThis.before = localStorage['setting:appearance']; });
  await other.keyboard.press('Control+k'); await other.keyboard.type('New project'); await other.keyboard.press('Enter');
  await other.getByLabel('Name of the project').fill('Boats'); await Promise.all([other.keyboard.press('Enter'), find('Light or dark')]); await heading(other, 'Boats');
  // Neither takes back what the other one chose.
  await until('both settings are kept', () => page.evaluate(() => [localStorage['setting:project'], localStorage['setting:appearance'] !== before]), ['"Boats"', true]);
  await heading(page, 'My parts'); await page.keyboard.press('Control+z'); await type('0 // still at home'); await kept('still at home');
  await page.goto(url + 'icon.svg'); await other.close(); await page.goto(url); await heading(page, 'Boats');
  await page.getByRole('dialog').getByText('Changes to one.dat in the project My parts are still here.').waitFor(); await answer('Bring them back');
  await heading(page, 'My parts'); await until('back in its project', async () => (await text()).includes('0 // still at home'), true);
  return done();
}
