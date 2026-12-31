# Checking the app

Once per checkout: `oracle/setup` (fetches the original, a JDK and the official library into `.reference`; a link named
`.reference` to one that exists does it too) and `npm ci` in `crates/web`. `wasm-bindgen` must have the version in
`Cargo.lock`.

| What | How |
|---|---|
| Everything without a page | `cargo test --release -p <crate>`, with `-- --include-ignored` also the comparisons with the original and the speeds; `cargo clippy --workspace --exclude web --all-targets` |
| The page compiles | `cargo clippy -p web --target wasm32-unknown-unknown` |
| Build the page into `dist/` | `crates/web/build`, or `crates/web/build quick` (35 s, with logs) |
| Use the page | `.agentfiles/verify/browser start [webgpu\|webgl\|firefox]`, then `walk NAME` or `cli …`, at the end `stop` |
| Use the command line | `cargo run --release -p cli -- help`; every answer is JSON |
| Look at a part without a page | `cargo run --release -p cli -- picture FILE OUT.png --faces real --edges black --theme dark --toggle show-points`; `help` tells the rest. What a page writes over a view (axes, rulers, lengths) is not in it |
| Make a library pack | `cargo run --release -p cli -- pack dist/packs --library .reference/library` (`browser start` does it once) |
| The relay for reviews | `node --test crates/web/relay` |
| Compare with the original | add a row to `oracle/jobs.tsv`, run `oracle/record`, then a test with `oracle::Job` |
| Which behaviours of the original have no proof | `.agentfiles/behaviours/check [area …]` |

- A walk is a function `async (page, url, pictures, start)` in `walks/`. Look at the pictures it makes.
- A walk begins with `start.js`: an empty browser, helpers for commands, waiting and checks, and for the hand: places of
  the part on the page, presses, drags, colours of pixels. It must check something.
- A file window can't be used in a walk. Files come from the browser's own storage, or `showOpenFilePicker` and an input's
  `click` are replaced, see `openFile` in `start.js`, `walks/files.js` and `walks/folders.js`. Lists that load are waited
  for, never read at once.
- Each walk gets a new page. A page that would ask before it closes blocks `playwright-cli`; test that question with an
  event, as `walks/text.js` does.
- What the hand does: `views` (arrangements), `steering` (turning, zooming, letting go, both kinds of controls), `selecting`, `moving`, `adding`, `panel` (typed values of what is selected),
  `choices` (looks, colours, mouse, units). `first-steps` goes from opening a file to saving it, `messages` meets what is
  refused and reads what is said, `foreign` opens what isn't what its name says, `keys` has other keyboards.
- `access` is for everybody: the focus, screen readers, forced colours, small windows, large letters and long words. A
  new control has to pass it.
- Tools: `every-tool` uses each one once, by a row with a part, settings and the lines that come out; a new tool only needs
  a row. `tool-form` tries every kind of field, `make` what is made from nothing, `solids` solid bodies.
- `walks/drawing.js` shows all that a view can draw. Do it with `webgpu` and with `webgl`: tests only draw with Vulkan.
- `dist/cases` are the example files of the editor's tests.
- Samples of our own for the original are in `oracle/samples/`; `oracle/java/Views.java` reports what views calculate, and
  `Steer.java` gives the original's own mouse code what `samples/steering.txt` lists.
- `walks/workers.js` counts the workers beside the page and makes them fail; `walks/tool-speed.js` measures the slowest
  tools with a full build.
- `walks/versions.js` puts a newer version of the page on the host, or silences it, with `POST /host/…` (see `browser`).
  `waitForFunction` doesn't wait for promises: ask with `until`, or wait inside of `evaluate`.
- `walks/graphics.js` takes the graphics chip away. A WebGL context that a page took away itself returns only by
  `restoreContext`, also with a correct page.
- `walks/speed.js` measures the largest part (28,499 lines) with a full build. An action must stay below 16 ms,
  and opening below 250 ms.
- A full build fails if the first visit would load more than 3 MB before the library.
- The picture can't take the focus. To press a key outside of the text, call `blur()` on `document.activeElement` first.
- Moving the cursor while a tool is tried out starts the tool again; wait for its answer before the next step.
- Only one graphics device may open at a time in a test program: NVIDIA's driver hangs otherwise. Share one `Renderer`.
- Chrome gives back the storage of removed pages only when it ends. After some hundred walks it is full
  (`QuotaExceededError`, or a walk that never ends): `stop` and `start`.
- Chrome without a window draws on the processor and loses the graphics chip after each picture; `browser` avoids that.
