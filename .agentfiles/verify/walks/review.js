// Looking at somebody's part that waits for its release, and back to the own work.
// proves: INT-214 INT-214a INT-215 WRK-096 WRK-099 ADD-011 WRK-097
async (page, url, pictures, start) => {
  const { check, same, until, shot, find, text, stored, openFile, done } = await start();
  const tabs = () => page.locator('.open-part button[role=tab]').allInnerTexts();
  const says = (words) => page.getByRole('status').getByText(words).waitFor();
  const project = (name) => page.getByRole('heading', { name, exact: true }).waitFor();
  const theirs = {
    'parts/9001.dat': '0 Wing with Stripe\r\n0 Name: 9001.dat\r\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 s\\9001s01.dat\r\n1 16 40 0 0 1 0 0 0 1 0 0 0 1 3005.dat\r\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 nowhere.dat\r\n',
    'parts/s/9001s01.dat': '0 ~Wing without Stripe\r\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 new-form.dat\r\n4 16 0 0 0 20 0 0 20 20 0 0 20 0\r\n',
    'p/new-form.dat': '0 New Form\r\n4 1 0 0 0 0 0 20 0 20 20 0 20 0\r\n',
  };
  const asked = [];
  // The relay to LDraw.org, which is no part of the page.
  await page.route('**/relay/**', (route) => { const path = route.request().url().split('/relay/')[1]; asked.push(path); return path in theirs ? route.fulfill({ body: theirs[path], contentType: 'text/plain' }) : route.fulfill({ status: 404 }); });
  const review = async (name, isKept) => {
    await find('Review someone'); await page.getByLabel('Name of the part').fill(name);
    const keep = page.getByRole('switch', { name: 'Keep its files as a project' }); if ((await keep.getAttribute('aria-checked') === 'true') !== isKept) await keep.click();
    await page.getByRole('dialog').getByRole('button', { name: "Review someone's part" }).click();
  };
  await page.keyboard.press('Alt+n'); await page.getByLabel('File name').fill('mine'); await page.keyboard.press('Enter');
  await page.locator('.cm-content').click(); await page.keyboard.press('Control+End'); await page.keyboard.type('\n0 // mine');
  await page.getByRole('button', { name: 'Right side' }).click();

  // Nothing changes if there is no such part.
  await review('8888', true); await says("8888.dat isn't among the parts that wait for their release, or LDraw.org can't be reached"); same('all as before', await tabs(), ['mine.dat']);
  same('every folder was looked into', asked.sort(), ['p/48/8888.dat', 'p/8/8888.dat', 'p/8888.dat', 'parts/8888.dat', 'parts/s/8888.dat']);

  // The part with everything that isn't released. The own work is asked about first.
  await review('9001', true); await page.getByRole('dialog').getByRole('button', { name: 'Save', exact: true }).click(); await project('Review of 9001');
  await until('all files are open', tabs, ['new-form.dat', '9001s01.dat', '9001.dat']); same('the part itself is shown', (await text()).split('\n')[0], '0 Wing with Stripe');
  check('released files stay where they are', !asked.some((path) => path.endsWith('3005.dat')));
  const files = await stored(); same('kept as a project', Object.keys(files).filter((path) => path.startsWith('projects/Review of 9001/')).sort(), ['p/new-form.dat', 'parts/9001.dat', 'parts/s/9001s01.dat'].map((path) => 'projects/Review of 9001/' + path));
  same('as it was at LDraw.org', files['projects/Review of 9001/parts/9001.dat'], theirs['parts/9001.dat']);
  check('the own work is saved', files['projects/My parts/parts/mine.dat'].includes('0 // mine')); await page.waitForTimeout(500); await shot('review');
  same('four views side by side', await page.locator('.view-name').allInnerTexts(), ['Three quarters', 'Front', 'Front', 'Front']);

  // Back, without a question, whatever was tried in it.
  await page.locator('.cm-content').click(); await page.keyboard.type('x'); await page.getByRole('button', { name: 'End the review' }).click();
  await project('My parts'); same('the files of the review are closed', await tabs(), []); same('no button any more', await page.getByRole('button', { name: 'End the review' }).count(), 0);
  await openFile('other.dat', ['0 Other']); same('one view as before', await page.locator('.view-name').count(), 1); await page.getByRole('button', { name: 'Close other.dat' }).click(); check('the places are as before', await page.locator('.app').evaluate((app) => app.classList.contains('no-right')));
  await page.keyboard.press('Alt+o'); await page.getByRole('dialog').getByRole('button', { name: /^Review of 9001/ }).first().waitFor(); await page.keyboard.press('Escape');

  // Another look at it finds what was corrected meanwhile, unless the user wants the files of LDraw.org. An own part stays.
  await page.evaluate(async () => {
    let at = await navigator.storage.getDirectory(); for (const name of ['projects', 'Review of 9001', 'parts']) at = await at.getDirectoryHandle(name);
    const stream = await (await at.getFileHandle('9001.dat')).createWritable(); await stream.write('0 Wing, corrected\r\n'); await stream.close();
  });
  await review('9001', true); await page.getByRole('dialog').getByText('The project has these with other content: 9001.dat').waitFor(); await page.getByRole('dialog').getByRole('button', { name: 'Cancel', exact: true }).click();
  await until('as it was corrected', async () => (await text()).split('\n')[0], '0 Wing, corrected');
  await page.keyboard.press('Alt+n'); await page.getByLabel('File name').fill('own'); await page.keyboard.press('Enter'); await page.getByRole('tab', { name: 'own.dat', exact: true }).waitFor();
  await page.locator('.cm-content').click(); await page.keyboard.press('Control+End'); await page.keyboard.type('\n0 // own');
  await page.getByRole('button', { name: 'End the review' }).click(); await project('My parts'); await until('the own part is still open', tabs, ['own.dat']);
  await page.keyboard.press('Alt+w'); await page.getByRole('dialog').getByRole('button', { name: "Don't save" }).click(); await until('closed', tabs, []);

  // Without keeping it, nothing of it stays. Beginning a project ends it, too.
  await review('9001.dat', false); await until('open again', async () => (await tabs()).length, 3);
  same('no files of it', Object.keys(await stored()).filter((path) => path.includes('9001') && !path.startsWith('projects/Review of 9001/') && !path.startsWith('safety/')), []);
  await find('New project'); await page.getByLabel('Name of the project').fill('Boats'); await page.keyboard.press('Enter');
  await project('Boats');
  await until('the review is over', () => page.getByRole('button', { name: 'End the review' }).count(), 0);

  // Without the relay the unofficial parts of the page are looked at.
  await page.unroute('**/relay/**'); await page.evaluate(async () => {
    let at = await navigator.storage.getDirectory(); for (const name of ['unofficial', 'parts']) at = await at.getDirectoryHandle(name, { create: true });
    const stream = await (await at.getFileHandle('9002.dat', { create: true })).createWritable(); await stream.write('0 Waits here\n4 16 0 0 0 20 0 0 20 20 0 0 20 0\n'); await stream.close();
  });
  await find('Look for changed files'); await says(/1 new/); await review('9002', false); await until('from the library of the page', tabs, ['9002.dat']);
  await find('What went wrong'); await page.getByRole('dialog').getByText(/8888.dat isn't among the parts/).waitFor();
  return done();
}
