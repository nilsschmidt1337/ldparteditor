// The page in another language: every text the program says, but nothing that users write.
// proves: WRK-034
async (page, url, pictures, start) => {
  const words = {
    'New part': 'Neues Teil', 'Search': 'Suchen', 'Number or name': 'Nummer oder Name', 'My parts': 'Meine Teile', 'Undo': 'Zurück',
    'File name': 'Dateiname', 'Close {}': '{} schließen', 'Official parts': 'Offizielle Teile', '{} doesn\'t exist': '{} gibt es nicht',
    'Save changes to {}?': 'Änderungen an {} speichern?', 'Settings': 'Einstellungen', 'Language': 'Sprache', 'Setting': 'Einstellung', 'Theme': 'Aussehen',
    'Quad, line {}': 'Viereck, Zeile {}', '1 quad': '1 Viereck',
  };
  await page.route('**/languages/de.json', (route) => route.fulfill({ json: words }));
  const { check, same, until, ready, text, done } = await start();
  await page.keyboard.press('Control+,'); await page.getByRole('dialog').getByLabel('Language', { exact: true }).waitFor();
  same('the languages that are there', await page.getByRole('dialog').getByLabel('Language', { exact: true }).locator('option').allTextContents(), ['English']);
  await page.keyboard.press('Escape');
  await page.evaluate(() => { localStorage['setting:language'] = '"de"'; localStorage['setting:project'] = '"Search"'; });
  await page.reload(); await page.getByRole('button', { name: /^Offizielle Teile/ }).waitFor();
  same('the page says so', await page.evaluate(() => [document.documentElement.lang, document.documentElement.dir]), ['de', 'ltr']);
  await page.getByPlaceholder('Nummer oder Name').waitFor(); await page.getByRole('heading', { name: 'Search', exact: true }).waitFor();

  // Commands are found by their names in the language.
  await page.keyboard.press('Control+k'); await page.getByRole('combobox', { name: 'Suchen' }).fill('neues'); await page.keyboard.press('Enter');
  await page.getByLabel('Dateiname').fill('Undo'); await page.getByLabel('What people call it').fill('Search'); await page.keyboard.press('Enter');
  // Names and texts of users stay as they are, also inside of a message.
  await page.getByRole('tab', { name: 'Undo.dat', exact: true }).waitFor();
  check('the title of the part', (await text()).startsWith('0 Search')); await page.locator('.row.file small').getByText('Search', { exact: true }).waitFor();
  await page.getByRole('button', { name: 'Undo.dat schließen' }).waitFor();
  await page.locator('.cm-content').click(); await page.keyboard.press('Control+End'); await page.keyboard.type('\n4 16 0 0 0 20 0 0 20 20 0 0 20 0');
  // Around the views too.
  await page.getByRole('heading', { name: /^Viereck, Zeile \d+$/ }).waitFor();
  await page.locator('.status .notes').getByText('1 Viereck', { exact: true }).waitFor();
  await page.getByRole('button', { name: 'Undo.dat schließen' }).click();
  await page.getByRole('dialog').getByText('Änderungen an Undo.dat speichern?').waitFor(); await page.screenshot({ path: pictures + '/languages.png' });
  await page.getByRole('dialog').getByRole('button', { name: 'Cancel' }).click();

  // And back.
  await page.evaluate(() => { localStorage['setting:language'] = '"en"'; });
  await page.reload(); await ready(); await page.getByRole('button', { name: 'Undo', exact: true }).waitFor(); await page.unroute('**/languages/de.json');
  return done();
}
