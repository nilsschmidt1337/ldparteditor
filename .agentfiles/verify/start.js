// What walks share. `browser walk` gives it to every walk as its fourth argument:
//   const { check, shot, done, … } = await start({ name: 'Ann Example' });
// opens the page with nothing stored, as at the first visit, and answers the first questions. `start({ keeps: true })`
// leaves everything where it is. A walk ends with `return done()`, which fails if a check did or the page had an error.
// The second half is for what the hand does: places of the part on the page, and what lies over the views.
(page, url, pictures) => async ({ keeps = false, name = 'Ann Example', user = 'annex', address = '' } = {}) => {
  const failed = (page.failed ??= []); let passed = 0; page.setDefaultTimeout(10000);
  const hear = (text) => failed.push(text);
  page.removeAllListeners('pageerror'); page.on('pageerror', (error) => hear('page: ' + error.message));
  const check = (what, is, found) => { if (is) passed++; else failed.push(found === undefined ? what : `${what}: ${JSON.stringify(found)}`); return is; };
  const soon = (ms = 120) => page.waitForTimeout(ms);
  const same = (what, is, wanted) => check(`${what}: ${JSON.stringify(is)} instead of ${JSON.stringify(wanted)}`, JSON.stringify(is) === JSON.stringify(wanted));
  // Waits until something is as it should be, and notes it if it never is.
  const until = async (what, read, wanted) => {
    const goal = JSON.stringify(wanted); let is;
    for (let i = 0; i < 100; i++) { is = JSON.stringify(await read()); if (is === goal) break; await page.waitForTimeout(30); }
    return check(`${what}: ${is} instead of ${goal}`, is === goal);
  };
  const ready = () => page.getByRole('button', { name: /^Official parts [1-9]/ }).waitFor();
  if (!keeps) {
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.goto(url + 'icon.svg');
    await page.evaluate(async () => {
      localStorage.clear();
      const root = await navigator.storage.getDirectory();
      for await (const each of root.keys()) await root.removeEntry(each, { recursive: true });
      // Whatever was built last is what is looked at.
      for (const registration of await navigator.serviceWorker.getRegistrations()) await registration.unregister();
      for (const name of await caches.keys()) if (name.startsWith('page ')) await caches.delete(name);
      // The library stays, so that a walk doesn't take longer than needed.
      await new Promise((done) => { const gone = indexedDB.deleteDatabase('part-editor'); gone.onsuccess = gone.onerror = gone.onblocked = done; });
    });
  }
  await page.goto(url + address); await ready();
  if (!keeps && name) {
    await page.getByLabel('Your name', { exact: true }).fill(name); await page.keyboard.press('Tab');
    await page.getByLabel('Your name at LDraw.org').fill(user); await page.keyboard.press('Tab');
    await page.getByRole('button', { name: 'Start', exact: true }).click();
  }
  // A field for the clipboard. It takes no room, or the page would get a scrollbar for a moment and fit its views again.
  const addField = (id, value) => page.evaluate((own) => {
    const field = Object.assign(document.createElement('textarea'), { ...own, style: 'position: fixed' }); document.body.append(field); field.select();
  }, { id, value });
  const helpers = {
    check, same, until, ready, soon,
    shot: (picture) => page.screenshot({ path: `${pictures}/${picture}.png` }),
    // Runs a command by its name, as a user finds it.
    find: async (words) => { await page.keyboard.press('Control+k'); await page.getByRole('combobox', { name: 'Search' }).fill(words); await page.keyboard.press('Enter'); },
    // The lines of the text, however many of them are on the screen.
    text: () => page.locator('.cm-content').evaluate((element) => element.cmTile?.view?.state.doc.toString() ?? element.innerText),
    // Opens a file that lies in the browser's own storage, as if somebody had picked it. It has a text, lines, or the
    // content of a file of the library: `{ library: 'parts/3001.dat' }`.
    openFile: async (name, content) => {
      await page.evaluate(async ([name, wanted]) => {
        const content = wanted.library ? await (await fetch(`library/${wanted.library}`)).arrayBuffer() : [wanted].flat().join('\n');
        const file = await (await navigator.storage.getDirectory()).getFileHandle(name, { create: true });
        const writer = await file.createWritable(); await writer.write(content); await writer.close();
        window.showOpenFilePicker = async () => [file];
      }, [name, content]);
      await page.keyboard.press('Control+o'); await page.getByRole('tab', { name, exact: true }).waitFor();
    },
    // Pastes lines over the whole text.
    write: async (...lines) => {
      await addField('copied', lines.join('\n'));
      await page.keyboard.press('Control+c'); await page.evaluate(() => document.getElementById('copied').remove());
      await page.locator('.cm-line').first().click(); await page.keyboard.press('Control+a'); await page.keyboard.press('Control+v');
    },
    // What was copied, as somebody gets it who pastes it.
    pasted: async () => {
      await addField('pasted', '');
      await page.keyboard.press('Control+v');
      return page.evaluate(() => { const place = document.getElementById('pasted'); place.remove(); return place.value; });
    },
    // The files in the browser's own storage by path.
    stored: () => page.evaluate(async () => {
      const found = {};
      const walk = async (folder, before) => {
        for await (const [name, handle] of folder.entries()) {
          if (handle.kind === 'directory') await walk(handle, before + name + '/');
          else await handle.getFile().then((file) => file.text()).then((text) => (found[before + name] = text), () => {}); // It may just go away.
        }
      };
      await walk(await navigator.storage.getDirectory(), '');
      return found;
    }),
    done: () => { if (failed.length) throw new Error('\n' + failed.join('\n')); return `${passed} checks passed`; },

    // A cube without its left side, a stud, a measured distance and an edge.
    cube: ['0 Test cube', '0 Name: cube.dat', '0 BFC CERTIFY CCW', '4 4 -20 0 -20 20 0 -20 20 0 20 -20 0 20', '4 14 -20 0 20 20 0 20 20 24 20 -20 24 20',
      '1 16 0 0 0 1 0 0 0 1 0 0 0 1 stud.dat', '0 !LPE DISTANCE 24 0 0 0 30 0 0', '2 24 -20 0 -20 20 0 -20'],
    // The colours on the page in a place of this size around a point, in rows from the top.
    async pixels(x, y, width, height) {
      const picture = await page.screenshot({ clip: { x: Math.round(x - width / 2), y: Math.round(y - height / 2), width, height } });
      return page.evaluate(async (data) => {
        const image = await createImageBitmap(new Blob([Uint8Array.from(atob(data), (sign) => sign.charCodeAt(0))]));
        const canvas = new OffscreenCanvas(image.width, image.height), context = canvas.getContext('2d'); context.drawImage(image, 0, 0);
        const { data: all } = context.getImageData(0, 0, image.width, image.height); return Array.from({ length: all.length / 4 }, (_, i) => [...all.slice(i * 4, i * 4 + 3)]);
      }, picture.toString('base64'));
    },
    lines: async () => (await helpers.text()).split('\n'),
    line: async (at) => (await helpers.lines())[at],
    // Runs a command by its name, as somebody without a mouse does. In the text the keys mean something else.
    run: async (command) => { await page.evaluate(() => document.activeElement?.blur()); await helpers.find(command); await soon(200); },
    press: async (button, within = page) => { await within.getByRole('button', { name: button, exact: true }).first().click(); await soon(); },
    box: (selector, nth = 0) => page.locator(selector).nth(nth).boundingBox(),
    notes: () => page.locator('.status :is(.notes span, .zoom)').allInnerTexts().then((notes) => notes.join(' · ')),
    guide: () => page.locator('.guide :is(b, span span)').allInnerTexts().then((notes) => notes.join(' · ')),
    position: async () => (await page.locator('.status .position b').allTextContents()).map(Number),
    // Looks from the front, with room around the part, and answers with a function that finds whole numbers x and y of the
    // part on the page.
    async front() {
      const isFitted = () => helpers.notes().then((notes) => !/(^| )1 %/.test(notes));
      // Files of the library may come late, and only then the part is fitted into the view.
      await until('fitted', isFitted, true); await helpers.run('Front'); await helpers.run('Show the whole part'); await soon(400);
      // The driven mouse says that it turned by one notch, however many pixels it gives.
      await page.mouse.move(700, 200); for (let i = 0; i < 6; i++) await page.mouse.wheel(0, -100); await soon(200);
      const { x, y, width, height } = await helpers.box('.scene');
      const read = async (px, py) => { await page.mouse.move(px, py); await soon(60); return helpers.position(); };
      const [px, py, qx, qy] = [x + 60, y + 60, x + width - 60, y + height / 2];
      const [a, b] = [await read(px, py), await read(qx, qy)];
      // The page tells whole pixels only, so aim for the middle between two whole steps.
      await helpers.run('Coarse steps'); const inside = (value) => value + (value < 0 ? -0.5 : 0.5);
      const exact = (u, v) => [px + (u - a[0]) * (qx - px) / (b[0] - a[0]), py + (v - a[1]) * (qy - py) / (b[1] - a[1])];
      return Object.assign((u, v) => exact(inside(u), inside(v)), { exact });
    },
    async click(at, options) { await page.mouse.move(...at); await soon(30); await page.mouse.click(...at, options); await soon(60); },
    async drag(from, to, before = async () => {}) {
      await page.mouse.move(...from); await soon(30); await page.mouse.down();
      for (let i = 1; i <= 8; i++) await page.mouse.move(from[0] + (to[0] - from[0]) * i / 8, from[1] + (to[1] - from[1]) * i / 8);
      await soon(40); await before(); await page.mouse.up(); await soon();
    },
  };
  return helpers;
}
