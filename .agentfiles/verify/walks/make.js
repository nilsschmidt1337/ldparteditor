// Makes primitives, rings and cones, and a text on the page, and checks the lines they give.
// proves: GEB-118 GEB-119 GEB-120 GEB-121 GEB-122 GEB-123 GEB-124 GEB-126 GEB-126A GEB-133 GEA-154 GEA-157
async (page, url, pictures, start) => {
  const { same: is, openFile, shot: picture, done } = await start(); const shot = (name) => picture(`make-${name}`);
  await openFile('make.dat', '0 Test\n0 BFC CERTIFY CCW');
  const right = page.locator('.right');
  const tool = async (name) => { await page.getByRole('tab', { name: 'Tools' }).click(); const back = page.getByRole('button', { name: 'All tools' }); if (await back.count()) await back.click(); await right.getByRole('button', { name, exact: true }).click(); await page.waitForTimeout(400); };
  const type = async (name, value) => { await right.getByRole('textbox', { name, exact: true }).fill(value); };
  const pick = async (name, label) => { const list = right.getByRole('combobox', { name, exact: true }); if (await list.count()) await list.selectOption({ label }); else await right.getByRole('tablist', { name, exact: true }).getByRole('tab', { name: label, exact: true }).click(); };
  const settled = async () => { await page.waitForFunction(() => !document.querySelector('.busy')); await page.waitForTimeout(150); };
  const said = async () => { await settled(); return await page.locator('.result').innerText(); };
  const path = async () => { await settled(); return [await right.locator('.taken code').innerText(), await right.locator('.taken small').innerText()]; };
  const lines = async () => (await page.locator('.cm-content').innerText()).split('\n').filter(Boolean);

  await tool('Primitive');
  is('a quarter of a circle at first', await path(), ['p/1-4edge.dat', 'Official size']); is('its edges', await said(), '4 edges.'); await shot('primitive');
  await pick('Edges of a full circle', '48, high'); is('finer', await path(), ['p/48/1-4edge.dat', 'Official size']); is('finer edges', await said(), '12 edges.');
  await pick('Edges of a full circle', 'Other'); await type('Number of edges', '20'); is('any number', await path(), ['p/20/1-4edge.dat', 'Not an official size']);
  await pick('Edges of a full circle', '16, normal'); await pick('Part of the circle', 'All of it'); is('whole', await said(), '16 edges.');
  await pick('Part of the circle', 'Other'); await type('Edges of this part', '3'); is('some edges', await path(), ['p/3-16edge.dat', 'Official size']);
  await pick('Shape', 'Ring'); await type('Inner radius', '7'); await type('Width', '2'); is('ring', await said(), '3 surfaces.'); is('its file', await path(), ['p/3-16ring7w2.dat', 'Not an official size']);
  await pick('Shape', 'Torus'); await pick('Part of the circle', 'All of it'); await pick('Part of the tube', 'Whole tube'); await type('Radius', '5'); await type('Radius of the tube', '2');
  await pick('Part of the tube', 'Inside'); await type('Radius', '2'); is('no inside in a narrow torus', await said(), 'The inside of a torus needs a radius larger than that of its tube.'); await type('Radius', '5'); await pick('Part of the tube', 'Whole tube');
  is('torus', [...await path(), await said()], ['p/t01q4000.dat', 'Official size', '256 surfaces and 512 conditional lines.']); await shot('torus');
  await right.getByRole('switch', { name: 'Other number of edges for the tube' }).click(); await type('Edges around the tube', '8'); is('coarser tube', [...await path(), await said()], ['p/tm01q4000.dat', 'Official size', '128 surfaces and 256 conditional lines.']);
  // from above, as the original could show it
  await page.locator('.view-name').first().click().catch(() => {}); await page.waitForTimeout(200); await shot('views');
  await page.keyboard.press('Escape');
  await tool('Primitive'); await right.getByRole('button', { name: 'Open as a part of its own' }).click(); await page.waitForTimeout(400);
  is('opened', [await page.locator('.open-part.on').innerText(), ...(await lines()).slice(0, 4)], ['tm01q4000.dat', '0 Mixed-Mode Torus Tube  1 x 0.4000 x 1.0000', '0 Name: tm01q4000.dat', '0 Author: Primitive Generator 2', '0 !LDRAW_ORG Unofficial_Primitive']); await shot('own');
  await page.getByRole('tab', { name: 'make.dat' }).click(); await page.waitForTimeout(300);

  await tool('Rings and cones'); is('rings', await said(), '4 primitives.'); await shot('rings');
  await type('First radius', '3'); is('other rings', await said(), '3 primitives.');

  await tool('Text as surfaces'); is('no text yet', await said(), 'There is no text yet.'); await type('Text', 'LEGO'); await page.waitForTimeout(300); is('text', await said(), '254 surfaces.'); await shot('text');
  await page.locator('.right .apply').click(); await page.waitForTimeout(400); is('its lines', (await lines()).slice(0, 7), ['0 Test', '0 BFC CERTIFY CCW', '0 !LPE Font         : JetBrains Mono Regular', '0 !LPE Font size    : 32', '0 !LPE Height (LDU) : 100',
    '3 0x2191919 17.318 -97.331 0 17.318 0 0 29.362 -10.938 0', '3 0x2191919 29.362 -10.938 0 17.318 0 0 73.307 0 0']); await shot('written');

  // Work that takes long shows that, and ends as soon as nobody wants it any more.
  const before = (await lines()).length; await tool('Text as surfaces'); await type('Font size', '1000'); await type('Coarseness of curves', '0'); await type('Text', '8SOG&@'.repeat(60)); await page.waitForSelector('.busy');
  is('it says that it works', await page.locator('.right .apply').getAttribute('aria-busy'), 'true'); await shot('busy'); await right.getByRole('button', { name: 'All tools' }).click(); is('stopped', await page.locator('.busy').count(), 0);
  await tool('Text as surfaces'); await type('Text', 'I'); await page.waitForFunction(() => /surface/.test(document.querySelector('.result')?.innerText)); is('ready for other work', await page.locator('.busy').count(), 0);
  await page.getByRole('button', { name: 'All tools' }).click(); is('nothing was written', (await lines()).length, before);
  return done();
}
