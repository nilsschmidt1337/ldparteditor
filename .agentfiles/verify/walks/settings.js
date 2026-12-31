// First start, settings, keys, look, settings of the original as a file, help, errors.
// proves: INT-235 WRK-004 WRK-010 WRK-042 WRK-076 RND-062 RND-102 INT-236 INT-238 INT-243 INT-244 INT-248 INT-249 TXT-032 INT-232 INT-233 INT-234 RND-103
async (page, url, pictures, start) => {
  const { check, same, until, shot, find, text, stored, ready, done } = await start({ name: '' });
  const dialog = page.getByRole('dialog');
  const root = (name) => page.evaluate((name) => getComputedStyle(document.documentElement).getPropertyValue(name).trim(), name);
  const background = () => page.locator('.app').evaluate((app) => getComputedStyle(app).backgroundColor);
  // Gives the page a file as if somebody chose it.
  const choose = async (name, content) => page.evaluate(async ([name, content]) => {
    const root = await navigator.storage.getDirectory(), file = await root.getFileHandle(name, { create: true });
    const stream = await file.createWritable(); await stream.write(Uint8Array.from(content)); await stream.close();
    window.showOpenFilePicker = async () => [file];
  }, [name, [...content]]);

  // The first start says what is missing, and can be left for later.
  // "Later" leaves the questions, and the settings have them whenever they are wanted.
  await page.getByRole('button', { name: 'Later' }).click(); await page.getByText('Begin with a part').waitFor();
  await page.keyboard.press('Control+,'); same('no name yet', await dialog.getByLabel('Your name', { exact: true }).inputValue(), ''); await page.keyboard.press('Escape');
  await page.evaluate(() => localStorage.clear()); await page.goto('about:blank'); await page.goto(url); await ready();
  const begin = page.getByRole('button', { name: 'Start', exact: true });
  check('a name is needed', await begin.isDisabled());
  await page.getByText('Your real name is missing.').waitFor(); await shot('settings-first');
  await page.getByLabel('Your name', { exact: true }).fill('Ann Example'); await page.keyboard.press('Tab');
  check('that is enough', await begin.isEnabled());
  await page.getByLabel('Others may use your parts').selectOption({ label: 'Free for everyone (CC0)' }); await begin.click();
  await page.keyboard.press('Alt+n'); await page.getByLabel('File name').fill('one'); await page.keyboard.press('Enter');
  await until('both are in the header', async () => (await text()).split('\n').slice(2, 5).filter((_, at) => at !== 1), ['0 Author: Ann Example', '0 !LICENSE Marked with CC0 1.0 : see CAreadme.txt']);

  // How it looks. Every choice counts at once.
  // Whatever the device wants, the command shows the other one at once.
  for (const [colorScheme, wanted] of [['light', ['dark', 'light']], ['dark', ['light', 'dark']]]) {
    await page.emulateMedia({ colorScheme }); await page.keyboard.press('Control+,'); await dialog.getByLabel('Colours', { exact: true }).selectOption({ label: 'Like the device' }); await page.keyboard.press('Escape');
    for (const next of wanted) { await find('Light or dark'); await until('the other colours', () => page.evaluate(() => document.documentElement.dataset.theme), next); }
  }
  await page.emulateMedia({ colorScheme: null }); await page.keyboard.press('Control+,'); await dialog.getByLabel('Colours', { exact: true }).selectOption({ label: 'Like the device' }); await page.keyboard.press('Escape');
  await page.keyboard.press('Control+,');
  await dialog.getByLabel('Colours', { exact: true }).selectOption('light'); const light = await background();
  await dialog.getByLabel('Colours', { exact: true }).selectOption('dark'); const dark = await background();
  await dialog.getByLabel('Colours', { exact: true }).selectOption('dracula'); const dracula = await background();
  check(`three looks: ${light} ${dark} ${dracula}`, new Set([light, dark, dracula]).size === 3); await shot('settings-dracula');
  await dialog.getByLabel('Size of pictures on buttons').getByRole('tab', { name: '24' }).click();
  await until('larger pictures', () => page.locator('.top .icon').first().evaluate((icon) => icon.clientWidth), 24);
  const canvas = () => page.getByLabel('The part in 3D').evaluate((canvas) => canvas.width / canvas.clientWidth);
  const usual = await canvas();
  await dialog.getByLabel('Sharpness of the drawing').fill('2'); await page.keyboard.press('Enter');
  await until('twice as fine', async () => Math.round(await canvas() / usual * 10), 20);
  await dialog.getByLabel('Sharpness of the drawing').fill('0'); await page.keyboard.press('Tab');
  await until('0 is no sharpness, so it is the least one', () => dialog.getByLabel('Sharpness of the drawing').inputValue(), '0.1');
  for (const name of ['Pasted shapes don\'t move their neighbours', 'Neither does pasted text', 'Changed blocks of subfiles go to their files at once', 'Keep the files of a review']) {
    const field = dialog.getByRole('switch', { name }), was = await field.getAttribute('aria-checked');
    await field.click(); check(name, await field.getAttribute('aria-checked') !== was);
  }
  await page.keyboard.press('Escape');
  await page.reload(); await ready(); await dialog.getByText('Changes to one.dat are still here').waitFor(); await dialog.getByRole('button', { name: 'Throw them away' }).click();
  same('it stays', [await background(), await root('--icon')], [dracula, '1.5rem']);

  // Keys: another one for a command, one that is taken, and the usual one again.
  await find('Keys'); await dialog.getByLabel('Search').fill('new part');
  await dialog.getByRole('button', { name: /^New part/ }).click(); await page.keyboard.press('Control+o');
  await page.getByRole('status').getByText(/Ctrl\+O/).waitFor();
  await dialog.getByRole('button', { name: /^New part/ }).click(); await page.keyboard.press('Alt+Shift+u');
  await dialog.getByText('Alt+Shift+U').waitFor(); await shot('settings-keys'); await page.keyboard.press('Escape');
  await page.keyboard.press('Alt+Shift+u'); await dialog.getByText('What people call it').waitFor(); await page.keyboard.press('Escape');
  await find('Keys'); await dialog.getByLabel('Search').fill('new part'); await dialog.getByRole('button', { name: 'Usual keys for New part' }).click();
  await dialog.getByText('Alt+N').waitFor(); await page.keyboard.press('Escape');

  // Pasted text is free of what it touches, if that is set. One typed letter is no paste.
  await page.keyboard.press('Alt+n'); await page.getByLabel('File name').fill('one'); await page.keyboard.press('Enter');
  const neighbours = async (act = (field) => field.getAttribute('aria-checked')) => {
    const menu = page.getByRole('button', { name: 'Place of the handles' }); await menu.click();
    const found = await act(page.getByRole('switch', { name: 'Move neighbours too' })); await menu.click(); return found;
  };
  await neighbours((field) => field.click());
  await find('Neither does pasted text'); if (await dialog.getByRole('switch').getAttribute('aria-checked') === 'false') await dialog.getByRole('switch').click(); await page.keyboard.press('Escape');
  await page.locator('.cm-content').click(); await page.keyboard.press('Control+End'); await page.keyboard.type('\n0 // x');
  same('typed', await neighbours(), 'true'); await page.locator('.cm-content').click();
  await page.keyboard.press('Control+a'); await page.keyboard.press('Control+c'); await page.keyboard.press('Control+End'); await page.keyboard.press('Control+v');
  await until('pasted', neighbours, 'false');

  // Changed blocks go to files that exist, if that is set.
  await page.keyboard.press('Alt+n'); await page.getByLabel('File name').fill('two'); await page.keyboard.press('Enter');
  await page.getByRole('tab', { name: 'one.dat', exact: true }).click(); await find('Changed blocks of subfiles'); if (await dialog.getByRole('switch').getAttribute('aria-checked') === 'false') await dialog.getByRole('switch').click(); await page.keyboard.press('Escape');
  await page.locator('.cm-content').click(); await page.keyboard.press('Control+End'); await page.keyboard.type('\n0 !LPE INLINE 1 16 0 0 0 1 0 0 0 1 0 0 0 1 two.dat\n0 From the block\n0 !LPE INLINE_END');
  await page.getByRole('tab', { name: 'two.dat', exact: true }).click(); await until('the other file has it', async () => (await text()).startsWith('0 From the block'), true);

  // Settings as a file, there and back, and those of the original program.
  const download = page.waitForEvent('download'); await find('Save the settings to a file');
  const chunks = []; for await (const chunk of await (await download).createReadStream()) chunks.push(chunk);
  const own = Buffer.concat(chunks); same('the name is in it', JSON.parse(own).author.name, 'Ann Example');
  await find('Reset all settings'); await dialog.getByRole('button', { name: 'Cancel' }).click();
  same('nothing happened', await root('--icon'), '1.5rem');
  await find('Reset all settings'); await dialog.getByRole('button', { name: 'Reset', exact: true }).click();
  await until('as at the first start', () => root('--icon'), '1rem');
  await choose('settings.json', own); await find('Load settings from a file'); await until('all of them again', () => root('--icon'), '1.5rem');
  await choose('other.json', Buffer.from('{ no')); await find('Load settings from a file');
  await page.getByRole('status').getByText('There are no settings in other.json').waitFor();
  const original = await page.evaluate(async (url) => [...new Uint8Array(await (await fetch(url)).arrayBuffer())], url + 'cases/original/settings.gz');
  await choose('settings.gz', original); await find('Load settings from a file');
  await page.getByRole('status').getByText('The settings of settings.gz are in use').waitFor();
  await page.keyboard.press('Control+,'); await until('the name of the original', () => dialog.getByLabel('Your name at LDraw.org').inputValue(), 'annex'); await page.keyboard.press('Escape');

  // Another file for the colours, and the official ones again.
  await choose('LDConfig.ldr', Buffer.from('0 !COLOUR Only CODE 4 VALUE #123456 EDGE #000000')); await find('Use another colour file');
  await page.getByRole('status').getByText('The file LDConfig.ldr is used now, with 1 colour').waitFor();
  await page.getByRole('tab', { name: 'Colours', exact: true }).click(); await page.getByRole('button', { name: 'Only, 4' }).first().waitFor();
  await page.reload(); await ready(); await dialog.getByRole('button', { name: 'Bring them back' }).click();
  await page.getByRole('tab', { name: 'Colours', exact: true }).click(); await page.getByRole('button', { name: 'Only, 4' }).first().waitFor();
  await find('Use the official colours'); await page.getByRole('button', { name: 'Red, 4' }).first().waitFor();
  await choose('nothing.ldr', Buffer.from('0 nothing')); await find('Use another colour file');
  await page.getByRole('status').getByText('There are no colours in nothing.ldr').waitFor();

  // Help, what went wrong, and who made it.
  await page.keyboard.press('F1'); await dialog.getByText('The most important keys').waitFor(); await dialog.getByText('Ctrl S', { exact: true }).waitFor();
  const keys = await dialog.locator('section', { hasText: 'Selecting' }).locator('kbd').allInnerTexts();
  check('the keys for selecting are there', keys.join() === 'F2,F4,F3,F5,Ctrl A,Ctrl Shift A', keys);
  const drags = () => dialog.locator('.row', { hasText: /drag/ }).allInnerTexts().then((all) => all.map((row) => row.replace(/\s*\n\s*/, ': ')));
  same('what the mouse does', await drags(), ['Turn: Middle drag', 'Move the view: Right drag', 'Move what is selected: Shift drag']);
  await page.keyboard.press('Escape'); await find('Turn with the right mouse button'); await page.keyboard.press('F1');
  same('with changed buttons', (await drags()).slice(0, 2), ['Turn: Right drag', 'Move the view: Middle drag']);
  await page.evaluate(() => { window.print = () => (window.printed = true); }); await dialog.getByRole('button', { name: 'Print or save as PDF' }).click();
  check('it can be printed', await page.evaluate(() => window.printed)); await page.emulateMedia({ media: 'print' }); await shot('settings-print'); await page.emulateMedia({ media: null });
  await page.keyboard.press('Escape');
  await find('What went wrong'); await dialog.getByRole('paragraph').getByText('There are no colours in nothing.ldr').waitFor(); await page.keyboard.press('Escape');
  await find('About this program'); await dialog.getByText('LDPartEditor by Nils Schmidt').waitFor(); await shot('settings-about');
  await dialog.getByRole('button', { name: 'CC BY 4.0' }).click(); await dialog.getByText('Creative Commons').first().waitFor(); await page.keyboard.press('Escape');
  // A slider that begins just above zero still gives whole numbers.
  await find('Settings'); const bend = page.getByRole('slider', { name: 'Bend of a quad that is worth a warning' }); await bend.focus(); const steps = [];
  for (const key of ['ArrowRight', 'ArrowLeft', 'ArrowLeft']) { await page.keyboard.press(key); await page.waitForTimeout(100); steps.push(await page.getByRole('textbox', { name: 'Bend of a quad that is worth a warning' }).inputValue()); }
  same('steps of a slider', steps, ['2', '1', '0.01']); await page.keyboard.press('ArrowRight'); await page.keyboard.press('Escape');

  // A browser that has no room for the settings.
  await page.evaluate(() => { Storage.prototype.setItem = () => { throw new DOMException('full', 'QuotaExceededError'); }; });
  await find('Light or dark'); await page.getByRole('status').getByText("The browser doesn't keep your settings").waitFor({ timeout: 5000 });
  return done();
}
