// How the text looks: colours by meaning, the current line, what is selected; light, dark and in a small window.
async (page, url, pictures, start) => {
  const { same: is, openFile, run, done } = await start();
  const shot = (name) => page.screenshot({ path: `${pictures}/looks-${name}.png` });
  const settle = () => page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  const line = (number) => page.locator('.cm-line').nth(number - 1);

  await openFile('looks.dat', ['0 Looks', '0 // A comment', '0 BFC CERTIFY CCW', '2 24 0 0 0 10 0 0', '3 4 0 0 0 10 0 0 0 0 10', '4 0x2FF8800 20 0 0 30 0 0 30 0 10 20 0 10', '5 24 0 0 0 10 0 0 0 5 0 0 5 5', '1 1 0 -24 0 1 0 0 0 1 0 0 0 1 3001.dat', '2 blue 0 0 0 0 10 0', '0 !LPE DISTANCE 0 0 0 0 1 0 0'].join('\n')); await settle(); await page.waitForTimeout(500);

  // The words of a line with the same look, and the colour each look has.
  const words = (n, look) => line(n).locator(`.token-${look}`).allTextContents();
  const painted = (selector, property = 'color') => page.evaluate(([selector, property]) => getComputedStyle(document.querySelector(selector))[property], [selector, property]);
  const named = (name) => page.evaluate((name) => { const probe = document.body.appendChild(document.createElement('i')); probe.style.color = `var(--${name})`; const { color } = getComputedStyle(probe); probe.remove(); return color; }, name);
  const chips = (n) => line(n).locator('.chip').evaluateAll((all) => all.map((chip) => getComputedStyle(chip, '::before').backgroundColor));

  // proves: TXT-155 TXT-159 TXT-160 TXT-161 TXT-162
  is('comment', await words(2, 'comment'), ['0 // A comment']); is('words with a meaning', await words(3, 'word'), ['BFC', 'CERTIFY', 'CCW']);
  is('points in turns', [await words(6, 'point'), await words(6, 'other-point')], [['20 0 0', '30 0 10'], ['30 0 0', '20 0 10']]);
  is('place and rows of a file', [await words(8, 'point'), await words(8, 'other-point')], [['0 -24 0', '0 1 0'], ['1 0 0', '0 0 1']]); is('its name', await words(8, 'file'), ['3001.dat']);
  is('a quad', await words(6, 'quad'), ['4']); is('other shapes', await words(5, 'type'), ['3']);
  is('colours', [await chips(5), await chips(6)], [['rgb(180, 0, 0)'], ['rgb(255, 136, 0)']]); is('no colour without a number', await chips(9), []); is('and it is marked', await words(9, 'error'), ['blue']);

  // The current line, then the lines selected in the picture. proves: TXT-027 TXT-025c
  await line(2).click(); await settle();
  is('the current line', [await page.locator('.line-current').allTextContents(), await page.locator('.line-held').count()], [['0 // A comment'], 0]);
  await page.locator('.cm-lineNumbers .cm-gutterElement', { hasText: /^3$/ }).click(); await settle(); is('none while text is selected', await page.locator('.line-current').count(), 0);
  await line(2).click(); await page.keyboard.press('End');
  await page.locator('canvas').first().focus(); await page.keyboard.press('Control+a'); await settle();
  is('everything that is drawn is selected', await page.locator('.line-held').allTextContents().then((all) => all.map((text) => text[0])), ['2', '3', '4', '5', '1', '0']);
  await page.locator('.cm-content').focus(); await page.keyboard.type('!'); await settle();
  is('typing lets go of them', await page.locator('.line-held').count(), 0); await page.keyboard.press('Control+z'); await settle();
  await line(5).click(); await settle();

  // Hidden lines are pale but keep the swatch of their colour, and look as usual while they are selected. proves: TXT-152
  await run('Hide'); await line(6).click(); await settle(); const pale = '.line-hidden .token-type';
  is('a hidden line', await page.locator('.line-hidden').allTextContents().then((all) => all.map((text) => text[0])), ['3']);
  is('is pale', [await painted(pale), await painted(pale) === await painted('.token-type')], [await painted('.line-hidden .token-point'), false]); is('with its swatch', await chips(5), ['rgb(180, 0, 0)']); await shot('hidden');
  await line(5).click(); await settle(); is('not while it is selected', await painted(pale), await painted('.token-type')); await run('Show everything'); is('shown again', await page.locator('.line-hidden').count(), 0);

  // proves: TXT-150 TXT-151 TXT-153
  for (const colorScheme of ['light', 'dark']) {
    await page.emulateMedia({ colorScheme }); await settle();
    is(`${colorScheme}: letters`, await painted('.cm-content'), await named('ink')); is(`${colorScheme}: comments`, await painted('.token-comment'), await named('soft'));
    is(`${colorScheme}: words`, await painted('.token-word'), await named('word')); is(`${colorScheme}: files`, await painted('.token-file'), await named('ref'));
    is(`${colorScheme}: selected line`, await painted('.line-held', 'backgroundColor'), await named('heldrow'));
    is(`${colorScheme}: the points differ`, (await painted('.token-point')) !== (await painted('.token-other-point')), true);
    await line(5).click({ clickCount: 3 }); await settle(); is(`${colorScheme}: selected letters`, await painted('.cm-selectionBackground', 'backgroundColor'), { light: 'rgb(215, 212, 240)', dark: 'rgb(61, 65, 99)' }[colorScheme]); is(`${colorScheme}: cursor`, await painted('.cm-cursor', 'borderLeftColor'), await named('ink')); await line(5).click(); await settle();
    // The letters can be read: at least 4.5 to 1, comments too.
    const contrast = await page.evaluate(() => {
      const parse = (css) => css.match(/[\d.]+/g).map(Number); const canvas = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
      const light = (css) => { canvas.fillStyle = css; canvas.fillRect(0, 0, 1, 1); const [r, g, b] = [...canvas.getImageData(0, 0, 1, 1).data].map((v) => (v /= 255) <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
      let ground = document.querySelector('.cm-editor'); while (parse(getComputedStyle(ground).backgroundColor)[3] === 0) ground = ground.parentElement;
      const back = light(getComputedStyle(ground).backgroundColor);
      return ['cm-content', 'token-comment', 'token-word', 'token-file', 'token-other-point'].map((name) => { const front = light(getComputedStyle(document.querySelector(`.${name}`)).color); return (Math.max(front, back) + 0.05) / (Math.min(front, back) + 0.05); });
    });
    is(`${colorScheme}: can be read`, contrast.filter((found) => found < 4.5), []); await shot(colorScheme);
    for (const tab of ['Header', 'Problems']) { await page.getByRole('tab', { name: new RegExp(`^${tab}`) }).click(); await settle(); await shot(`${colorScheme}-${tab}`); }
    await page.getByRole('tab', { name: 'Text' }).click(); await settle();
  }
  await page.setViewportSize({ width: 700, height: 800 }); await settle(); await shot('small');
  is('nothing is cut off', await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth && [...document.querySelectorAll('.tabs-line')].every((row) => row.scrollWidth <= row.clientWidth)), true);
  return done();
}
