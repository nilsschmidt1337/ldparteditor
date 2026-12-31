// The graphics chip goes away, as when the machine sleeps or its driver restarts, and the picture comes back.
async (page, url, pictures, start) => {
  // Keeps what the page draws with, so that it can be taken away.
  await page.context().addInitScript(() => {
    const request = globalThis.GPUAdapter?.prototype.requestDevice;
    if (request) GPUAdapter.prototype.requestDevice = async function (...wanted) { return (globalThis.device = await request.apply(this, wanted)); };
  });
  const { check, until, openFile, pixels, box, run, shot, soon, done } = await start();
  await openFile('red.dat', ['0 Red', '0 Name: red.dat', '0 BFC NOCERTIFY', '4 4 -20 0 -20 20 0 -20 20 0 20 -20 0 20']);
  await run('Top'); await soon(500);
  const { x, y, width, height } = await box('.scene');
  const isRed = async () => { const [[red, green, blue]] = await pixels(x + width / 2 + 15, y + height / 2 + 15, 1, 1); return red > green + 80 && red > blue + 80; };
  await until('drawn at first', isRed, true);
  const kind = await page.evaluate(async () => {
    if (globalThis.device) { device.destroy(); return 'WebGPU'; }
    // The browser gives back what it took itself, but what a page took only that page can.
    const canvas = document.querySelector('.scene canvas, canvas.scene'), chip = canvas.getContext('webgl2').getExtension('WEBGL_lose_context');
    const gone = new Promise((done) => canvas.addEventListener('webglcontextlost', done, { once: true })); chip.loseContext(); await gone;
    await new Promise((done) => setTimeout(done, 200)); chip.restoreContext(); return 'WebGL';
  });
  await soon(1500); await shot('graphics-again'); await until(`drawn again with ${kind}`, isRed, true);
  await run('Bottom'); await soon(500); await until('and it goes on', isRed, true);
  await page.keyboard.press('Control+a'); await soon(300); check('nothing was said', (await page.locator('.toast').count()) === 0);
  return done();
}
