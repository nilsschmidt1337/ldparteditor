// For everybody: the focus, what a screen reader is told, strong contrasts, small windows, large letters, long words.
async (page, url, pictures, start) => {
  const table = await start(); const { same, check, until, run, soon, press, openFile, write, find, shot, box } = table;
  const focus = () => page.evaluate(() => { const now = document.activeElement; return now.ariaLabel || now.innerText?.trim().split('\n')[0] || now.tagName; });
  const at = (name) => page.getByRole('button', { name, exact: true }).first().focus();
  const row = (name) => page.locator('.row', { hasText: name }).first();
  const size = async (width, height) => { await page.setViewportSize({ width, height }); await soon(300); };

  // Where the focus is after something over the page is closed.
  await openFile('one.dat', { library: 'parts/3005.dat' }); await openFile('two.dat', { library: 'parts/3001.dat' });
  for (const [what, open] of [['help', 'F1'], ['the search', 'Control+k'], ['the menu', 'Enter']]) {
    await at('Menu'); await page.keyboard.press(open); await page.locator('dialog').waitFor(); await page.keyboard.press('Escape'); await until(`after ${what}`, focus, 'Menu');
  }
  await at('Three quarters'); await page.keyboard.press('Enter'); await page.locator('.popover').waitFor(); await page.keyboard.press('Escape'); await until('after the menu of a view', focus, 'Three quarters');
  await at('Menu'); await page.keyboard.press('Enter'); await page.getByRole('menuitem', { name: /^Settings/ }).focus(); await page.keyboard.press('Enter'); await page.getByRole('dialog', { name: 'Settings' }).waitFor(); await soon(); await page.keyboard.press('Escape'); await until('after a dialog from the menu', focus, 'Menu');
  await at('Close two.dat'); await page.keyboard.press('Enter'); await until('after a part was closed', focus, 'one.dat');
  await page.getByRole('tab', { name: 'Tools', exact: true }).click(); await row('Smooth').focus(); await page.keyboard.press('Enter'); await until('after a tool was chosen', focus, 'Tools'); await page.keyboard.press('Tab'); await until('its first button is next', focus, 'All tools');
  await page.keyboard.press('Enter'); await until('and after it was left', focus, 'Tools');
  await page.locator('.cm-content').click(); await page.keyboard.press('Control+k'); await page.keyboard.press('Escape'); await until('the text goes on', () => page.evaluate(() => document.activeElement.className.includes('cm-content')), true);
  await page.mouse.click(700, 300); await soon(); await page.keyboard.press('F1'); await page.locator('dialog').waitFor(); await page.keyboard.press('Escape'); await soon(200); same('nothing had it', await focus().then((now) => now === 'one.dat' ? 'one.dat' : 'body'), 'body');

  // The search tells which one is marked, and why something can't be done.
  await find('save'); await until('why nothing can be saved', () => page.locator('dialog .toast').innerText(), 'There is no change to save here');
  const marked = () => page.evaluate(() => { const field = document.querySelector('[role=combobox]'); const row = document.getElementById(field.getAttribute('aria-activedescendant')); return [row.role, row.ariaSelected, row.querySelector('span').innerText]; });
  same('the marked one', await marked(), ['option', 'true', 'Save']); await page.keyboard.press('ArrowDown'); await soon(); check('the next one', (await marked())[2] !== 'Save', await marked()); await page.keyboard.press('Escape');

  // A message has its time, whatever comes over the page meanwhile.
  await page.keyboard.press('Control+k'); await soon(3000); await page.keyboard.press('Escape'); await page.keyboard.press('Control+k'); await soon(3200); same('a message ends in time', await page.locator('.toast').count(), 0); await page.keyboard.press('Escape');

  // Only news is read out.
  const loud = () => page.evaluate(() => [...document.querySelectorAll('[role=status], output')].map((each) => each.innerText).join('|'));
  await soon(300); const before = await loud(); await page.mouse.move(700, 300); await page.mouse.wheel(0, 300); await page.mouse.move(720, 320); await soon(); await page.locator('.cm-line').nth(4).click(); await soon(); await page.keyboard.press('ArrowRight'); await soon();
  const news = await loud(); check('moving about is no news', !/%|\d+ : \d+/.test(news), [before, news]);

  // Help begins at its beginning, where it doesn't fit.
  await size(390, 844); await page.evaluate(() => document.activeElement.blur()); await page.keyboard.press('F1'); await page.locator('dialog').waitFor(); same('help begins at the top', await page.locator('dialog').evaluate((it) => it.scrollTop), 0); await shot('access-help'); await page.keyboard.press('Escape');

  // Every window has room for the part, and for the places beside it.
  const place = (name) => page.locator('.places').getByRole('button', { name }).click();
  for (const [width, height] of [[390, 844], [844, 390], [667, 375], [320, 256], [320, 568]]) {
    await size(width, height); const name = `${width} x ${height}`; await place('Part'); await soon(200);
    const scene = await box('.scene'), nav = await box('.places'), tools = await box('.dock'), title = await box('.view-name');
    check(`${name}: the views have room`, scene.height > 120 && scene.width > 280, scene); check(`${name}: the places can be reached`, nav.y + nav.height <= height, nav); check(`${name}: the tools leave the name alone`, tools.y > title.y + title.height, [tools, title]); await shot(`access-${width}-part`);
    await place('Text'); await soon(200); check(`${name}: the text has lines`, (await page.locator('.cm-line').count()) > 2 && (await box('.lines')).height > 80, await box('.lines')); await shot(`access-${width}-text`);
    for (const [other, side] of [['Library', '.left'], ['Change', '.right']]) { await place(other); await soon(150); const area = await box(side); check(`${name}: ${other}`, area && area.height > 100 && area.width > 180 && area.x + area.width <= width + 1, area); }
    await shot(`access-${width}`);
  }
  await size(844, 390); await place('Part'); await run('Show the whole part'); await soon(400); await shot('access-low');
  await size(1440, 900);

  // The text can't take everything.
  const divider = await box('.work > .divider'); await page.mouse.move(700, divider.y + 8); await page.mouse.down(); await page.mouse.move(700, 10, { steps: 5 }); await page.mouse.up(); await soon(200);
  const top = await box('.views'), dock = await box('.dock'), named = await box('.view-name'); check('the views keep some room', dock.y > named.y + named.height, [top, dock, named]); await shot('access-text');
  const now = await box('.work > .divider'); await page.mouse.move(700, now.y + 8); await page.mouse.down(); await page.mouse.move(700, now.y + 48, { steps: 3 }); await page.mouse.up(); await soon(200); check('the line follows at once', Math.abs((await box('.views')).height - top.height - 40) < 4, await box('.views')); await run('Text below'); await soon(200);

  // Letters of another size.
  const heights = () => Promise.all(['.tabs button', '.row', '.view-tools button', '.dock button'].map(async (it) => (await box(it)).height)); const usual = await heights();
  await page.evaluate(() => { document.documentElement.style.fontSize = '24px'; }); await soon(200); const large = await heights(); check('everything grows with the letters', large.every((height, at) => Math.abs(height / usual[at] - 1.5) < 0.05), [usual, large]); await shot('access-letters');
  await page.getByRole('tab', { name: 'Parts', exact: true }).click(); const tree = page.locator('.tree'); await tree.evaluate((it) => { it.scrollTop = 0; }); await page.evaluate(() => { document.documentElement.style.fontSize = ''; });

  // Words of a longer language.
  const double = () => page.evaluate(() => { const walk = document.createTreeWalker(document.querySelector('dialog, .popover'), NodeFilter.SHOW_TEXT); const all = []; while (walk.nextNode()) all.push(walk.currentNode); all.filter((node) => node.data.trim()).forEach((node) => { node.data = `${node.data} ${node.data}`; }); });
  await run('Settings'); await double(); await soon(); const wide = await page.locator('dialog').evaluate((it) => [it.scrollWidth, it.clientWidth]); check('settings stay in their box', wide[0] <= wide[1] + 1, wide); await shot('access-words'); await page.keyboard.press('Escape'); await page.keyboard.press('Escape');
  await page.locator('.dock').getByRole('button', { name: 'Add', exact: true }).click(); await double(); await soon();
  const crossed = await page.locator('.popover .field > label:not(.input):has(small:not(:empty))').evaluateAll((all) => all.some((label) => { const range = document.createRange(); range.selectNode(label.firstChild); const words = range.getBoundingClientRect(), note = label.querySelector('small').getBoundingClientRect(); return words.right > note.left + 1 && words.bottom > note.top + 1 && words.top < note.bottom - 1; })); same('labels keep apart', crossed, false); await shot('access-add'); await page.keyboard.press('Escape');

  // Another background, and rulers.
  const readable = () => page.evaluate(() => { const canvas = new OffscreenCanvas(1, 1).getContext('2d', { willReadFrequently: true }); const light = (colour) => { canvas.fillStyle = colour; canvas.fillRect(0, 0, 1, 1); const [r, g, b] = [...canvas.getImageData(0, 0, 1, 1).data].map((part) => { const x = part / 255; return x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4; }); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
    const ground = light(getComputedStyle(document.querySelector('.scene')).backgroundColor); return Math.min(...[...document.querySelectorAll('.view-name, .view-tools button, .status')].map((it) => { const ink = light(getComputedStyle(it).color); return (Math.max(ink, ground) + 0.05) / (Math.min(ink, ground) + 0.05); })); });
  check('readable as usual', (await readable()) >= 4.4, await readable()); await run('Colours of the views and the text');
  for (const colour of ['#666666', '#000000', '#ffffff', '#fac80a']) { await page.locator('.popover').getByLabel('Background', { exact: true }).fill(colour); await soon(); check(`readable on ${colour}`, (await readable()) >= 4.4, await readable()); if (colour === '#666666') await shot('access-ground'); }
  await page.locator('.popover').getByRole('button', { name: 'Usual colours' }).click(); await page.keyboard.press('Escape');
  await run('Look from the front'); await run('Rulers'); await soon(200); const scene = await box('.scene'); for (const it of ['.view-name', '.view-tools button']) { const { x, y } = await box(it); check(`${it} is clear of the rulers`, y >= scene.y + 16 && x >= scene.x + 16, [x, y]); } await shot('access-rulers'); await run('Rulers');

  // Many views.
  for (let i = 0; i < 9; i++) await run('New view beside'); const names = await page.locator('.view-name').evaluateAll((all) => all.map((it) => it.getBoundingClientRect()).map(({ left, right }) => [left, right]).sort((a, b) => a[0] - b[0]));
  check('names of narrow views keep apart', names.every(([left], at) => !at || left >= names[at - 1][1] - 1), names); await shot('access-views'); await run('One view');

  // Colours of the system.
  await page.emulateMedia({ forcedColors: 'active' }); await page.locator('.view-tools').getByRole('button', { name: 'Display' }).click(); await soon(200); await shot('access-contrast');
  const line = (selector) => page.locator(selector).first().evaluate((it) => { const { borderTopWidth, outlineStyle } = getComputedStyle(it); return borderTopWidth !== '0px' || outlineStyle !== 'none'; });
  for (const it of ['.popover', '.tabs button.on', '.dock button.on', '.modes button.on', '.switch i']) check(`${it} has a line`, await line(it));
  const looks = await page.locator('.switch i').evaluateAll((all) => new Set(all.map((it) => getComputedStyle(it).backgroundColor)).size); same('on and off differ', looks, 2);
  await page.keyboard.press('Escape'); await run('Settings'); check('a dialog has a border', await line('dialog')); await shot('access-contrast-settings'); await page.keyboard.press('Escape'); await page.emulateMedia({ forcedColors: null });
  same('nothing goes back a page', await page.evaluate(() => getComputedStyle(document.documentElement).overscrollBehaviorX), 'none');
  same('nothing shines through', await page.evaluate(() => { const probe = document.body.appendChild(document.createElement('i')); probe.style.color = 'var(--menu)'; const colour = getComputedStyle(probe).color; probe.remove(); return colour.startsWith('rgb('); }), true);
  return table.done();
}
