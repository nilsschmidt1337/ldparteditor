// How long the page works for each action on a big part, in milliseconds. Every action has to stay below 16, and opening
// below 250, in the middle of several times.
// It counts the time of the processor, so that other programs don't change much.
async (page, url, pictures, start) => {
  // Needs a full build; `build quick` is slower.
  const table = await start(), shot = (what) => table.shot(`speed-${what}`);
  const cdp = await page.context().newCDPSession(page); await cdp.send('Performance.enable', { timeDomain: 'threadTicks' });
  const read = async () => { const { metrics } = await cdp.send('Performance.getMetrics'); const at = (n) => metrics.find((m) => m.name === n).value * 1000; return [at('TaskDuration'), at('ScriptDuration'), at('LayoutDuration') + at('RecalcStyleDuration')]; };
  const out = { _: 'task / script / layout, each action' }, frame = () => page.waitForTimeout(16);
  const measure = async (name, times, action) => {
    await page.waitForTimeout(200); const before = await read(); for (let i = 0; i < times; i++) await action(i); await page.waitForTimeout(200); const after = await read();
    const each = after.map((v, i) => (v - before[i]) / times); out[name] = each.map((v) => v.toFixed(2)).join(' / '); table.check(`${name} is slow`, name === 'open' || each[0] < 16, out[name]); return each[0];
  };
  const move = (x, y) => async (i) => { await page.mouse.move(x + i * 3, y + i); await frame(); };
  const drag = async (name, x, y, options = {}) => {
    await page.mouse.move(x, y); await frame(); await page.mouse.down(options); await page.mouse.move(x + 6, y + 6); await measure(name, 50, move(x + 6, y + 6));
    await measure(`${name}, let go`, 1, async () => { await page.mouse.up(options); await page.waitForTimeout(100); });
  };
  const opened = [];
  for (let i = 0; i < 5; i++) {
    if (i) await start(); // Every time as somebody who opens the first part.
    opened.push(await measure('open', 1, async () => { await table.openFile('big.dat', { library: 'parts/4510086c.dat' }); await page.waitForTimeout(2500); }));
  }
  table.check('opening is slow', opened.toSorted((a, b) => a - b)[2] < 250, opened); out.open = opened.map((time) => time.toFixed(0)).join(', ');
  await shot('big');
  await drag('turn', 600, 250, { button: 'middle' }); await drag('move the picture', 600, 250, { button: 'right' });
  await measure('zoom', 10, async (i) => { await page.mouse.wheel(0, i < 5 ? 100 : -100); await frame(); });
  for (const [key, name] of [['F2', 'points'], ['F3', 'surfaces'], ['F4', 'lines'], ['F5', 'subparts']]) {
    await page.keyboard.press(key); await measure(`pointer over ${name}`, 50, move(560, 230));
    await measure(`press on ${name}`, 5, async (i) => { await page.mouse.click(620 + i * 20, 250); await page.waitForTimeout(50); });
    await drag(`rectangle around ${name}`, 420, 150);
  }
  await page.keyboard.press('F2'); await page.mouse.click(620, 250); await page.keyboard.press('g'); await page.mouse.move(640, 240); await measure('move a point', 50, move(640, 240)); await page.keyboard.press('Escape');
  await page.keyboard.press('Control+a'); await page.waitForTimeout(300); await page.keyboard.press('g'); await page.mouse.move(640, 240); await measure('move everything', 50, move(640, 240)); await shot('all'); await page.keyboard.press('Escape');
  await table.run('Four views'); await page.waitForTimeout(800); await shot('four'); await page.keyboard.press('Escape'); await page.keyboard.press('Escape');
  await drag('turn one of four views', 400, 150, { button: 'middle' }); await page.keyboard.press('F3'); await measure('pointer over surfaces in four views', 50, move(400, 150));
  await page.locator('.cm-line').nth(2).click(); await page.keyboard.press('End');
  await measure('type', 30, async () => { await page.keyboard.type('x'); await frame(); });
  // Each time in another place, so that there are as many steps.
  for (let i = 0; i < 5; i++) { await page.keyboard.press('ArrowLeft'); await page.keyboard.type('y'); }
  await measure('undo', 5, async () => { await page.keyboard.press('Control+z'); await page.waitForTimeout(50); });
  const all = JSON.stringify(out, null, 1); if (page.failed.length) page.failed.push(all);
  return `${table.done()}\n${all}`;
}
