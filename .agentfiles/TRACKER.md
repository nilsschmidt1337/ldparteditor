# Tracker

## The unofficial library has a date in the future

It is called "2028-01-28", as the name comes from the newest `!HISTORY` line and some parts have a wrong year there.

- **Tags:** bug
- **Priority:** low
- **Status:** open
- **Area:** `release` in `crates/cli/src/pack.rs`
- **Opened:** 2026-12-29
- **Evidence:** `parts/6234010m.dat`

## Downloaded packages were partly committed

The ignore rule came after the first commit of `crates/web`, so 223 files of `node_modules` got in. They had to leave the history before the repository is published.

- **Tags:** bug
- **Priority:** medium
- **Status:** fixed: 2026-12-29
- **Area:** `.gitignore`, history
- **Opened:** 2026-12-28 at fab2282
- **Fix:** taken out of the whole history, together with paths of the computer they were made on

## Every commit named the account of a stranger

The address of the commits, `peete@users.noreply.github.com`, belongs to another person at GitHub, who would have been shown as the author of everything.

- **Tags:** bug
- **Priority:** high
- **Status:** fixed: 2026-12-29
- **Area:** settings of the repository, history
- **Fix:** the whole history has the address of the right account, which begins with its number

## The tests can't run at GitHub

22 tests draw, and there is no graphics chip there. The settings of a release made them take over half an hour besides.

- **Tags:** test, bottleneck
- **Priority:** medium
- **Status:** fixed: 2026-12-29
- **Area:** `.github/workflows/page.yml`
- **Fix:** a graphics chip in software (`mesa-vulkan-drivers`), and quick settings for everything but the page

## Three tests failed without the original program

A fresh copy has no `.reference`, and three tests of solid bodies weren't marked as needing it.

- **Tags:** bug, test
- **Priority:** medium
- **Status:** fixed: 2026-12-29
- **Area:** `crates/tools/tests/solids.rs`
- **Fix:** they are marked, and `page.yml` runs the tests in a fresh copy with every change

## Loading the page again keeps the old version

A new version starts only once every tab of the old one is closed, and reloading isn't enough, so people look for something new in the old version.

- **Tags:** bug, behavior
- **Class:** what is kept on the device decides, not its source
- **Priority:** high
- **Status:** fixed: 2026-12-29
- **Area:** `crates/web/js/sw.js`, `crates/web/js/page.js`
- **Opened:** 2026-12-29 at 2700632
- **Evidence:** the user couldn't find "New controls"; the server's log shows the old page fetching the new version and staying
- **Cause:** `sw.js` answered from the kept version first, and a newer one waited (73ddbed) so that open pages keep their worker
- **Fix:** the host's `index.html` says which version opens, the kept one only without an answer; files of all open versions stay kept; walk `versions`

## The original's controls weren't quite the original's

With "New controls" off, a view, the menu and handles waited for 4 pixels, turning up close went around another point, sides came with an animation, and the wheel did nothing during a drag, zoomed another way with Control and made 1.2 steps of a notch in Chrome on Linux. Control locked moving while a shape was added, the right button kept begun points after a drag, and a double click did nothing with the wheel button or while adding.

- **Tags:** bug
- **Class:** proven by reading, not by running the original
- **Priority:** high
- **Status:** fixed: 2026-12-29
- **Area:** `crates/editor/src/hand.rs`, `crates/viewport/src/steering.rs`, `crates/web/src/views/pointer.rs`
- **Opened:** 2026-12-29 at 2e95c5a
- **Evidence:** 392 of 568 steps of `oracle/samples/steering.txt` differed; walk `steering`
- **Fix:** the original's own mouse code runs in the oracle (`oracle/java/Steer.java`), and a test compares every step with it; improvements only come with "New controls"

## The interface isn't ready for every user

Focus gets lost after dialogs, forced colours and screen readers lack what they need, very small windows hide the picture, and Firefox shows see-through dialogs.

- **Tags:** bug
- **Class:** only seen by eye
- **Priority:** high
- **Status:** fixed: 2026-12-28
- **Area:** `crates/web`
- **Opened:** 2026-12-28 at c31d85a
- **Evidence:** `.agentfiles/findings/findings.jsonl` at ab20540: interface-6, interface-11, interface-13, interface-16 to interface-18, interface-20, interface-21, interface-24 to interface-28, views-5, views-9 to views-14

## Messages use names of the program or say nothing

Refusals name settings as the program does, hide behind dialogs, or don't come at all; names appear twice for different things.

- **Tags:** bug
- **Class:** an action that ends without a word
- **Priority:** medium
- **Status:** fixed: 2026-12-28
- **Area:** `crates/editor/src/form.rs`, `crates/web/src/app.rs`
- **Opened:** 2026-12-28 at c31d85a
- **Evidence:** `.agentfiles/findings/findings.jsonl` at ab20540: make-18, tools-14, interface-10, shapes-9, shapes-10, files-5, files-6, files-8, files-11 to files-19, whole-7 to whole-9, whole-11, whole-13, tools-10, tools-11, tools-13, tools-15, make-21, make-22, make-24 to make-27, text-7, text-9, views-4, views-6, views-8

## Placing by hand misses what the user means

Points drawn on a face land in the middle of the part, a selected point can't be moved by tools or arrows, and what is shown under the pointer is a step off.

- **Tags:** bug
- **Class:** one thing worked out in two places
- **Priority:** high
- **Status:** fixed: 2026-12-28
- **Area:** `crates/editor/src/{adding,status,movement}.rs`, `crates/tools/src/grip.rs`
- **Opened:** 2026-12-28 at c31d85a
- **Evidence:** `.agentfiles/findings/findings.jsonl` at ab20540: whole-3, whole-4, shapes-2, shapes-5 to shapes-7, shapes-11, views-1, views-3, views-7

## Some tools make wrong shapes

Extruding across a plane, T-shaped lines, turning dented pairs, subdividing small quads and some generated primitives give doubled, turned or differing shapes.

- **Tags:** bug
- **Priority:** high
- **Status:** fixed: 2026-12-28
- **Area:** `crates/tools/src/{extrude,diagonal,divide,primitive,rings,text}.rs`, `crates/ldraw/src/primitive.rs`
- **Opened:** 2026-12-28 at c31d85a
- **Evidence:** `.agentfiles/findings/findings.jsonl` at ab20540: make-3, make-7 to make-16, tools-5, tools-6, tools-8, tools-9, tools-12, shapes-3

## Files that aren't what they claim are taken

Binary and UTF-16 text, any file as STL, broken pictures and a damaged library are accepted, shown as garbage or stay broken.

- **Tags:** bug
- **Class:** an outside resource is taken for granted
- **Priority:** high
- **Status:** fixed: 2026-12-28
- **Area:** `crates/ldraw/src/document.rs`, `crates/editor/src/project/stl.rs`, `crates/web/src/library.rs`
- **Opened:** 2026-12-28 at c31d85a
- **Evidence:** `.agentfiles/findings/findings.jsonl` at ab20540: files-9, files-10, make-4, make-6, make-20, whole-10, text-6

## Checks miss or wrongly report problems

A missing file inside a subpart, a wrong name, wrong solids and unclosed blocks aren't reported; the official `!DATA` is, and its repair destroys the picture.

- **Tags:** bug
- **Priority:** high
- **Status:** fixed: 2026-12-28
- **Area:** `crates/ldraw/src/check.rs`, `crates/cli/src/desk.rs`
- **Opened:** 2026-12-28 at c31d85a
- **Evidence:** `.agentfiles/findings/findings.jsonl` at ab20540: text-5, text-8, whole-5, whole-6, make-19, files-7

## Texts and colours of the original's settings can't all be chosen

15 of 52 colours of the views and none of the 14 of the text can be changed; header and suggestions leave out own licences and several `!LPE` lines.

- **Tags:** bug
- **Class:** a test that proves a function and not what a user can do
- **Priority:** medium
- **Status:** fixed: 2026-12-28
- **Area:** `crates/editor/src/{theme,completion}.rs`, `crates/web/src/text/header.rs`
- **Opened:** 2026-12-28 at c31d85a
- **Evidence:** behaviours RND-101, WRK-039, TXT-129 to TXT-149
- **Fix:** suggestions come from the parser's own list, so none can be forgotten

## Round shapes can't be shown finer

The original draws round primitives with more edges than the library has; here only the calculation exists.

- **Tags:** bug
- **Class:** a test that proves a function and not what a user can do
- **Priority:** high
- **Status:** fixed: 2026-12-28
- **Area:** `crates/ldraw/src/primitive.rs` (`finer`), `crates/painter`
- **Opened:** 2026-12-28 at c31d85a
- **Evidence:** behaviour GEB-134; `finer` is only called by a test
- **Cause:** the proof named a function that nothing uses
- **Fix:** a switch and a quality among the settings, used by the painter; a proof counts only if the page can reach it

## Many open parts cover the search and undo

From 7 or 8 open parts the tabs run over the buttons, and tabbing to one of them moves the whole page sideways.

- **Tags:** bug
- **Class:** only seen by eye
- **Priority:** high
- **Status:** fixed: 2026-12-28
- **Area:** `crates/web/src/shell.rs`, its styles
- **Opened:** 2026-12-28 at c31d85a
- **Evidence:** `.agentfiles/findings/findings.jsonl` at ab20540: interface-2, interface-3; also seen by four other testers

## Keys depend on the keyboard and miss those of the original

Letters fail on Greek, Russian, French and Mac keyboards, `Ctrl+N` belongs to the browser, `Ctrl+Shift+Z` is given twice, and the usual keys of tools and looks (F, J, Shift+E, Alt+Num1) are missing.

- **Tags:** bug
- **Priority:** high
- **Status:** fixed: 2026-12-28
- **Area:** `crates/web/src/keyboard.rs`, `crates/editor/src/settings/keys.rs`, `crates/tools/src/lib.rs`
- **Opened:** 2026-12-28 at c31d85a
- **Evidence:** `.agentfiles/findings/findings.jsonl` at ab20540: interface-4, interface-5, interface-7, interface-15, interface-22, interface-23; `KeyStateManager.java`
- **Cause:** only the sign that a key writes is looked at
- **Fix:** keys are known by sign and place; two commands can't have the same usual keys, checked by a test

## Typed numbers are changed without a word

`10,5` becomes 10, `1/2` becomes 0, values beyond a limit are replaced and applied at once.

- **Tags:** bug
- **Class:** an action that ends without a word
- **Priority:** high
- **Status:** fixed: 2026-12-28
- **Area:** `crates/web/src/{inputs,controls}.rs`, `crates/decimal/src/formula.rs`
- **Opened:** 2026-12-28 at c31d85a
- **Evidence:** `.agentfiles/findings/findings.jsonl` at ab20540: views-2, shapes-4, make-23, make-12, interface-14, interface-9
- **Cause:** leaving a field drops what can't be read and keeps the last value that could
- **Fix:** a comma is a decimal point, fields divide exactly, what can't be used stays and is marked

## “Undo” in a message takes back something else

The button undoes the last step of whatever part is shown, not the step the message is about.

- **Tags:** bug
- **Class:** a choice by order instead of by meaning
- **Priority:** high
- **Status:** fixed: 2026-12-28
- **Area:** `crates/web/src/app.rs` (`say_done`)
- **Opened:** 2026-12-28 at c31d85a
- **Evidence:** `.agentfiles/findings/findings.jsonl` at ab20540: tools-7, tools-12, whole-12
- **Cause:** it runs the command `undo`
- **Fix:** the message names the part and the step, and goes as soon as that isn't the last one

## Replacing changes text that was not meant

“In selection” keeps old line numbers, also in another part, and Enter replaces although nothing is searched.

- **Tags:** bug
- **Class:** a choice by order instead of by meaning
- **Priority:** critical
- **Status:** fixed: 2026-12-28
- **Area:** `crates/web/src/text/finder.rs`
- **Opened:** 2026-12-28 at c31d85a
- **Evidence:** `.agentfiles/findings/findings.jsonl` at ab20540: text-1, text-2, text-4
- **Cause:** the range is made of line numbers, and the key goes round the check of the buttons
- **Fix:** the range is made of the ids of lines of one part; an empty search matches nothing

## The way back from an inlined subfile isn't the way there

Writing a block back turns the header of the subfile into remarks, and surfaces of clockwise or inverted subfiles inside out.

- **Tags:** bug
- **Class:** one thing worked out in two places
- **Priority:** critical
- **Status:** fixed: 2026-12-28
- **Area:** `crates/editor/src/project/subfile.rs`, `crates/ldraw/src/inline.rs`
- **Opened:** 2026-12-28 at c31d85a
- **Evidence:** `.agentfiles/findings/findings.jsonl` at ab20540: make-1, make-2, make-5
- **Cause:** inlining writes remarks and turns surfaces, `spread` knows of neither
- **Fix:** linked blocks keep all lines as they are; an unchanged block writes no file; a test goes there and back over the whole library

## Lines that belong to a shape are lost or left behind

Pictures on surfaces, picture blocks, steps and BFC INVERTNEXT get separated from the shapes they are for when tools replace or lines move.

- **Tags:** bug
- **Class:** something is removed without a word
- **Priority:** high
- **Status:** fixed: 2026-12-28
- **Area:** `crates/tools/src/draft.rs`, `crates/editor/src/text.rs`
- **Opened:** 2026-12-28 at c31d85a
- **Evidence:** `.agentfiles/findings/findings.jsonl` at ab20540: tools-2, tools-4; moving a reference leaves its INVERTNEXT
- **Fix:** whatever replaces, joins or moves lines goes through one place that knows what a line belongs to

## Shapes disappear when points meet or move

A quad with three usable corners is deleted instead of becoming a triangle by rounding, joining and mending, and a shape that is flat for a moment is deleted while a point moves.

- **Tags:** bug
- **Class:** something is removed without a word
- **Priority:** critical
- **Status:** fixed: 2026-12-28
- **Area:** `crates/tools/src/{sound,grip,draft,align}.rs`
- **Opened:** 2026-12-28 at c31d85a
- **Evidence:** `.agentfiles/findings/findings.jsonl` at ab20540: shapes-1, tools-1, tools-3, text-3
- **Cause:** `sound` alone decides, without knowing why a shape lost a corner
- **Fix:** moving keeps every shape; joining and rounding make a triangle if an area stays; what is removed is told

## What a tool tries out looks like the part

Text and views show the result of a tool that isn't applied, but saving stores the old part, says “Saved” and closes without a question; what is typed meanwhile is shown with other numbers.

- **Tags:** bug
- **Class:** one thing worked out in two places
- **Priority:** critical
- **Status:** fixed: 2026-12-28
- **Area:** `crates/editor/src/part.rs` (`Trial`), `crates/web/src/panels/tool.rs`
- **Opened:** 2026-12-28 at c31d85a
- **Evidence:** `.agentfiles/findings/findings.jsonl` at ab20540: whole-1, whole-2, shapes-8, make-17
- **Cause:** the text gets the document of the trial, saving that of the part
- **Fix:** the text always shows the part; only the views show the trial, marked as such; one rule for saving, closing, typing and Escape

## Saving can lose work or claim to have saved what is gone

After a restart, with quick saves on a slow drive, without storage or with a forgotten permission, a file ends up old or overwritten without a question.

- **Tags:** bug
- **Class:** a deed counts as done before it is
- **Priority:** critical
- **Status:** fixed: 2026-12-28
- **Area:** `crates/web/src/{files,safety,projects}.rs`, `crates/editor/src/project/{rescue,saving}.rs`
- **Opened:** 2026-12-28 at c31d85a
- **Evidence:** `.agentfiles/findings/findings.jsonl` at ab20540: files-1 to files-5, interface-1, interface-8, interface-12, interface-19, files-14
- **Cause:** the safety copy doesn't keep what the file last said nor count as unsaved, saves of one file have no order, every reading error counts as a missing file, storage that doesn't last counts as saved
- **Fix:** a part keeps where its file is and what it last said everywhere, also in the copy; one queue for each file; errors stay told apart; only lasting places count as saved

## Buttons and the help named commands that don't exist

"Duplicate" beside a selection only said that there is no such command, and the page with the most important keys left out points, lines, faces, subparts and "Select nothing".

- **Tags:** bug
- **Class:** a name that nobody checks
- **Priority:** high
- **Status:** fixed
- **Area:** `crates/editor/src/command.rs`, `crates/web/src/panels/selection.rs`, `crates/web/src/overlays/about.rs`
- **Opened:** 2026-12-28 at 0e3e6aa
- **Evidence:** the checks "a copy lies on top" in `walks/panel.js` and "the keys for selecting are there" in `walks/settings.js` failed
- **Cause:** the page named commands by plain texts, and a wrong one was skipped or only failed when it was pressed
- **Fix:** the page names them with `command!`, which doesn't compile if there is none; the command `duplicate` is there now, as the design has it, test `a_duplicate_lies_on_top_and_leaves_what_was_copied`

## A file that is gone for a moment was never followed again

If somebody looked exactly while another program replaced the file of an open part, the part counted as "not saved yet" from then on and missed every later change.

- **Tags:** bug
- **Class:** a passing state taken for a lasting one
- **Priority:** high
- **Status:** fixed
- **Area:** `crates/editor/src/part.rs` (`File`), `crates/editor/src/project/files.rs` (`note_file`)
- **Opened:** 2026-12-28 at 7bbefed
- **Evidence:** `walks/folders.js` failed about one run of ten; the recorded reads show `NotFoundError` at that moment
- **Cause:** a missing file made the part forget where its file was
- **Fix:** the part remembers it and follows the file as soon as it is back; test `a_part_whose_file_comes_back_follows_it_again`

## Background workers pile up and a dead one goes unnoticed

After every answer the busy worker became the spare one, and the spare one that was already waiting was dropped without being ended. A worker that died never answered, so the tool seemed to run forever.

- **Tags:** bug
- **Class:** something that was started has no owner that ends it
- **Priority:** high
- **Status:** fixed: 2026-12-28
- **Area:** `crates/web/src/work.rs`, `crates/web/js/worker.js`
- **Opened:** 2026-12-28 at 4ee1498
- **Evidence:** `.agentfiles/verify/walks/workers.js`: 12 workers before, never more than two now
- **Cause:** `own.spare = own.busy.take()` replaced a live worker; nobody listened to `onerror`, which doesn't hear rejected promises either
- **Fix:** a13370c: a worker ends when nobody holds it any more; one that fails ends its tool with a sentence and is replaced

## The picture stayed blank after the browser took WebGL away

Browsers without WebGPU take the graphics chip away when they need it, most often on phones. Nothing was drawn anymore until the page was loaded again.

- **Tags:** bug
- **Class:** an outside resource is taken for granted
- **Priority:** high
- **Status:** fixed: 2026-12-28
- **Area:** `crates/web/src/views/canvas.rs`
- **Opened:** 2026-12-28 at 36b0d6b
- **Evidence:** `.agentfiles/verify/walks/graphics.js`
- **Cause:** `wgpu` tells a lost chip only with WebGPU; with WebGL only the canvas does, and it stays lost unless the page asks for it back
- **Fix:** the page asks for it back and sets the graphics up again. The walk proves the same for WebGPU.
- **Related:** The page stopped when the graphics chip went away

## Finding what is under the pointer took longer than a frame on big parts

Every shape was compared with the pointer: 55 ms for a press on the largest part, where a frame has 16 ms.

- **Tags:** bottleneck
- **Class:** work follows the size of the file instead of what is asked
- **Priority:** high
- **Status:** fixed: 2026-12-28
- **Area:** `crates/viewport/src/pick.rs`
- **Opened:** 2026-12-27 at 23eb334
- **Evidence:** `.agentfiles/verify/walks/speed.js`, row "press"
- **Fix:** every model has a tree of its shapes (`pick/tree.rs`), made with the first question; a press takes 6 to 10 ms

## The page stopped when the graphics chip went away

Sending new shapes to a lost chip ended the whole program; it should set the graphics up again.

- **Tags:** bug
- **Class:** an outside resource is taken for granted
- **Priority:** high
- **Status:** fixed: 2026-12-27
- **Area:** `crates/viewport/src/gpu.rs`, `crates/web/src/views.rs`
- **Opened:** 2026-12-27 at 5a84f0b
- **Evidence:** `createBuffer failed … mappedAtCreation == true`
- **Cause:** buffers were filled through mapped memory, which fails on a lost chip, and nobody waited for the loss
- **Fix:** content goes through the queue; `keep_graphics` waits for `Lost` and starts again, ten times at most. `walks/graphics.js` proves it.

## The small build used features that browsers don't have

`wasm-opt --all-features` made a file that Chrome refuses, so the page stayed empty.

- **Tags:** bug
- **Priority:** high
- **Status:** fixed: 2026-12-27
- **Area:** `crates/web/build`
- **Opened:** 2026-12-27 at 5a84f0b
- **Evidence:** `Invalid import kind 127, enable with --wasm-compact-imports`
- **Fix:** only the features that the Rust compiler names in the file

## Delete did nothing after settings of the original were taken over

The key was stored as `Del`, which no browser sends. In other languages every key would have had a wrong name.

- **Tags:** bug
- **Class:** a text for people read as data
- **Priority:** high
- **Status:** fixed
- **Area:** `crates/editor/src/settings/original.rs`
- **Opened:** 2026-12-28 at 8b2abbd
- **Evidence:** the settings walk left `delete: Del` in the stored keys, and pressing Delete started no command
- **Cause:** keys were taken from the names the original shows in the language of its user
- **Fix:** they come from the numbers beside those names (`key3DKeys`, `keyTextKeys`); tests `settings_of_the_original_are_taken_over`, `keys_of_the_original_are_named_like_browsers_do`

## Pictures can't be put into a part as text, nor taken out

The original turns a PNG into `!DATA` lines and writes such lines back as a PNG. Both conversions exist and are tested, but no command leads to them, on the page or the command line. The list of behaviours counts them as proven.

- **Tags:** missing
- **Class:** a test that proves a function and not what a user can do
- **Priority:** medium
- **Status:** fixed
- **Area:** `crates/ldraw/src/texture/data.rs`, `crates/editor/src/command.rs`
- **Opened:** 2026-12-28 at 95a6e03
- **Evidence:** TXT-043 and TXT-044 are proven only by `crates/ldraw/tests/texture.rs`; the search on the page finds no such command
- **Fix:** the commands `embed-picture` and `save-embedded-pictures`, also on the command line, proven by what a user does; the size limit is the setting `picture-limit` now, which nothing could change before

## Search results with the same name crashed the page

`p/2-8sphe.dat` and `p/8/2-8sphe.dat` have the same title. Builds with checks stopped as soon as the search showed both.

- **Tags:** bug
- **Class:** things told apart by what they are called
- **Priority:** medium
- **Status:** fixed
- **Area:** `crates/web/src/overlays/search.rs`
- **Opened:** 2026-12-28 at 95a6e03
- **Evidence:** the check "the same name and title in other folders" in `walks/files.js` failed: 0 rows instead of 3
- **Cause:** the rows were told apart by icon, name and note, since d1d3c54
- **Fix:** they are told apart by where they lead

## The help for the mouse says what another button does

It says "Drag: Turn" and "Shift drag: Move the view". The left button draws a rectangle around what will be selected, and with Shift it moves what is selected; the middle one turns and the right one moves the view.

- **Tags:** bug
- **Priority:** medium
- **Status:** fixed
- **Area:** `crates/web/src/overlays/about.rs` (`CHEATS`)
- **Opened:** 2026-12-28 at 0e3e6aa
- **Fix:** the help says what the buttons do, also after they were swapped; `walks/settings.js` compares both

## Some modules are over their line budget

`editor`, `cli` and the styles were larger than planned, while the other modules were smaller.

- **Tags:** debt
- **Priority:** medium
- **Status:** fixed
- **Area:** `crates/editor`, `crates/painter`, `crates/store`
- **Opened:** 2026-12-28 at 4ee1498
- **Fix:** drawing and storing files are crates of their own now. The whole has 40,000 lines of the 42,000 that were planned; what is left in `editor` (9,058 of 6,000) is one topic, the abilities of the program

## Files could be opened before the page knew where they are

Right after the start, "Open again" said that a file doesn't exist.

- **Tags:** bug
- **Priority:** medium
- **Status:** fixed
- **Area:** `crates/web/src/projects.rs` (`places`)
- **Opened:** 2026-12-28 at 7bbefed
- **Fix:** whoever needs the places of files waits until they are there; checked by `walks/folders.js`

## Two windows can take back each other's settings

A setting that changes in one window, such as which project is open, is lost if the other window writes its settings before it has heard of that.

- **Tags:** bug
- **Class:** the whole is written where only a part of it changed
- **Priority:** medium
- **Status:** fixed
- **Area:** `crates/web/src/settings.rs` (`use_kept`, `follow`)
- **Opened:** 2026-12-28 at c7b757d
- **Evidence:** `walks/safety.js`, last part, about one run of ten: the second window stores the project "Boats", and 20 ms later the first one stores its settings with "My parts"
- **Cause:** each window writes all settings whenever its own text of them changes, also what it doesn't know the latest state of
- **Fix:** every setting is stored under its own name, so a window writes only what it changed; checked by `walks/safety.js`

## The search preferred other commands to one with exactly the old name

"Top" gave the options for selecting instead of the view from above, although everything should be found by its name in the original.

- **Tags:** bug
- **Class:** the same rule applied to only some of the names
- **Priority:** medium
- **Status:** fixed: 2026-12-28
- **Area:** `crates/editor/src/naming.rs`, `crates/web/src/overlays/search.rs`
- **Opened:** 2026-12-28 at 36b0d6b
- **Evidence:** test `commands_are_found_by_their_new_and_their_old_names`
- **Cause:** only the title could match exactly or at the beginning
- **Fix:** one rule ranks all names of commands and settings

## Every change of the largest part cost more than a frame

Undo took 16 to 25 ms and moving everything 25 to 30 ms, where a frame has 16 ms.

- **Tags:** bottleneck
- **Class:** work follows the size of the file instead of what changed
- **Priority:** medium
- **Status:** fixed: 2026-12-28
- **Area:** `crates/editor/src/project/rescue.rs`, `crates/web/src/panels/parts.rs`
- **Opened:** 2026-12-28 at 4ee1498
- **Evidence:** `.agentfiles/verify/walks/speed.js`, rows "undo" and "move everything"
- **Cause:** the safety copy was written for every step of a movement, and the list of used files went through all lines
- **Fix:** what is held is copied once it is let go, the list takes the counts that the editor has, and
  the painter compares lines without copying them. Undo now takes 13.6 ms, typing 13.1 and moving everything 14.0 (medians;
  12 to 16.4 depending on which core of the processor the browser gets).
  A second window still hears every step, so it is slower while everything of such a part moves.

## Two cursors in one line tell the editor two overlapping changes

`js/text.js` reports each changed range by itself, although both ranges belong to the same line.

- **Tags:** bug
- **Priority:** medium
- **Status:** fixed: 2026-12-28
- **Area:** `crates/web/js/text.js`
- **Opened:** 2026-12-27 at 23eb334
- **Fix:** whole changed lines are told as one change; proven in `walks/text.js`

## "Fix all" signed a part with a made-up author

Without a name in the settings it wrote "Your Name [your-name]" and then reported no problem.

- **Tags:** bug
- **Class:** a placeholder counts as an answer
- **Priority:** medium
- **Status:** fixed: 2026-12-28
- **Area:** `crates/ldraw/src/header.rs`, `crates/editor/src/text.rs`
- **Opened:** 2026-12-28 at 4ee1498
- **Evidence:** test `signs_only_with_a_real_name`
- **Cause:** the repair of a missing author always gave a text, also when there was no name
- **Fix:** 6ba85a7: it changes nothing then, and says that a name is needed

## Messages put the browser's words where a file name belongs

Opening a file that is gone said "A requested file or directory could not be found at the time an operation was processed. doesn't exist".

- **Tags:** bug
- **Class:** a text that means different things
- **Priority:** medium
- **Status:** fixed
- **Area:** `crates/web/js/device.js`, `crates/web/src/device.rs`
- **Opened:** 2026-12-28 at 9ad9f92
- **Evidence:** picture of `walks/text.js`: "It is gone doesn't exist"
- **Cause:** `StoreError::Missing` holds a path, and the message of the browser was put there
- **Fix:** every error of a file says which one it is about (`about`); without that, the browser's own sentence stands alone

## Files of an older build stayed in the page

`dist/` still had the page of a former layout, so everybody would have loaded twice as much for the time without a net.

- **Tags:** bug
- **Priority:** medium
- **Status:** fixed
- **Area:** `crates/web/build`
- **Opened:** 2026-12-28 at 9ad9f92
- **Cause:** a build only removed what it makes itself today, and the list for the time without a net has whatever is there
- **Fix:** a build begins with nothing but the packs and what links in, and fails if the first visit gets larger than 3 MB

## Shapes inside of subparts couldn't be changed, and nothing said why

Delete did nothing and tools asked to select something, although a shape was selected.

- **Tags:** bug
- **Class:** an action that ends without a word
- **Priority:** medium
- **Status:** fixed
- **Area:** `crates/editor/src/clipboard.rs`, `form.rs`, `movement.rs`
- **Opened:** 2026-12-28 at 8b2abbd
- **Evidence:** seen in part 3001.dat
- **Cause:** an edit without changes counted as done
- **Fix:** `Refusal::InSubpart` and `Problem::OnlyPoints` say it; test `what_cannot_be_deleted_or_moved_says_why`

## “Light or dark” had no effect when the look follows the device

It went through three choices, of which two looked the same.

- **Tags:** bug
- **Class:** a switch of the stored value instead of what is seen
- **Priority:** medium
- **Status:** fixed
- **Area:** `crates/web/src/app.rs`, `crates/editor/src/command/file.rs`
- **Opened:** 2026-12-28 at 8b2abbd
- **Evidence:** `walks/settings.js` checks it for both schemes of the device
- **Cause:** only the page knows what the device wants, but the editor chose
- **Fix:** `Request::SwitchLight`: the page chooses the opposite of what is seen

## Of points behind each other the hidden one was taken

The original does the same: it takes the one with the lowest coordinates.

- **Tags:** bug
- **Class:** a choice by order instead of by meaning
- **Priority:** medium
- **Status:** fixed
- **Area:** `crates/editor/src/adding.rs` (`press`)
- **Opened:** 2026-12-28 at 8b2abbd
- **Evidence:** edges drawn over a box ended at its back
- **Cause:** points that fall together on the screen were merged in the order of their keys
- **Fix:** the nearest comes first; test `of_points_behind_each_other_the_one_in_front_is_taken`

## The panel showed another edge colour than the text and the views

With a main colour other than 16, the panel showed the edge colour of 16 for a line with colour 24.

- **Tags:** bug
- **Class:** one thing worked out in two places
- **Priority:** low
- **Status:** fixed
- **Area:** `crates/ldraw/src/colour.rs`, `crates/web/src/panels/colours.rs`
- **Opened:** 2026-12-28 at 0e3e6aa
- **Evidence:** the check "one edge colour" in `walks/panel.js` failed: `rgb(51 51 51)` instead of `rgb(128 128 128)`
- **Cause:** the panel and the text each found the colour by themselves
- **Fix:** both ask `Palette::seen`

## The first opening of the largest part is just over its limit

254 ms in a new browser where 250 ms are allowed; later openings take 216 to 238 ms.

- **Tags:** bottleneck
- **Priority:** low
- **Status:** fixed
- **Area:** `crates/web`
- **Opened:** 2026-12-28 at 8e1a560
- **Evidence:** `.agentfiles/verify/walks/speed.js`, row "open"
- **Fix:** it takes 200 to 230 ms since drawing works piece by piece; `walks/speed.js` opens the part five times in a new page and fails if the middle time is over 250 ms

## One run of "Fix all" can leave problems that a repair uncovered

A repair can bring up the next problem, for example a copy that only became one, and that waits for a second run. Of 240 parts damaged at random, 156 came to rest after one run, 71 after two and 13 after three or four; none loops and none crashes.

- **Tags:** challenge
- **Priority:** low
- **Status:** fixed
- **Area:** `crates/ldraw/src/repair.rs`
- **Opened:** 2026-12-28 at 98e02f3
- **Fix:** "Fix all" goes on with what a repair brings up, all as one step for undo; test `fixing_all_goes_on_with_what_a_repair_brings_up`

## Pasting right after copying can bring what was copied before

Ctrl+V within a few milliseconds of Ctrl+C, as a macro sends it, inserts the lines that were in the clipboard before.

- **Tags:** bug
- **Class:** a deed counts as done before it is
- **Priority:** low
- **Status:** fixed
- **Area:** `crates/web/src/app.rs` (`give`), `crates/web/src/shell.rs` (`press`, `paste`)
- **Opened:** 2026-12-28 at a918a17
- **Evidence:** `walks/moving.js` with both keys at once and LDraw lines in the clipboard: 2 of about 12 runs failed
- **Cause:** `navigator.clipboard.writeText` ends some time after the key
- **Fix:** the copy, cut and paste events of the browser are used, which are done at once; checked by `walks/moving.js`

## Drawing tests hang when several graphics devices open at once

- **Tags:** challenge
- **Priority:** low
- **Status:** fixed: 2026-12-27
- **Area:** `crates/viewport/tests/picture.rs`
- **Opened:** 2026-12-27 at 5a84f0b
- **Cause:** NVIDIA's Vulkan driver blocks itself
- **Fix:** all tests of a program share one `Renderer`

## Chrome without a window can't show or keep graphics

It draws on the processor and loses the chip after each picture, or leaves the graphics out of screenshots.

- **Tags:** challenge
- **Priority:** low
- **Status:** fixed: 2026-12-27
- **Area:** `.agentfiles/verify/browser`
- **Opened:** 2026-12-27 at 5a84f0b
- **Fix:** a normal Chrome on an invisible screen (`sway`) with the real graphics chip

## The original could not be started after a worktree was removed

The list of its libraries pointed into the checkout in which `oracle/setup` had been run.

- **Tags:** bug
- **Priority:** low
- **Status:** fixed
- **Area:** `oracle/setup`
- **Opened:** 2026-12-28 at 40475c3
- **Cause:** paths were written as seen through the link `.reference`
- **Fix:** they are written as where the files really are

## Four views could show the same direction twice

Two corners were different directions, but both looked like and were named “Three quarters”.

- **Tags:** bug
- **Class:** two names for the same
- **Priority:** low
- **Status:** fixed
- **Area:** `crates/editor/src/viewing.rs` (`arrange`)
- **Opened:** 2026-12-28 at 8b2abbd
- **Evidence:** seen after a corner view
- **Cause:** directions were compared by themselves and not by their names
- **Fix:** test `new_views_look_from_where_no_other_does`

## Small flaws of the look

A stray baseplate in the pictures of basic forms, coordinates and their unit under the toolbar, an empty search that said nothing, and “Three quarters” that the search didn't know.

- **Tags:** bug
- **Class:** only seen by eye
- **Priority:** low
- **Status:** fixed
- **Area:** `crates/editor/src/gallery.rs`, `crates/web/style/views.css`, `crates/web/src/overlays/search.rs`
- **Opened:** 2026-12-28 at 8b2abbd
- **Evidence:** seen while making a part by hand
- **Cause:** each its own
- **Fix:** test `every_picture_stays_in_its_cell_however_it_is_turned` and the walks

## Conditional lines in the middle of a flat surface showed from its edge

A line that never should be seen was drawn where the surfaces beside it were seen exactly from their edge. A width of nearly nothing hid that by chance until line widths became the same from every side.

- **Tags:** bug
- **Class:** decided by a rounding error
- **Priority:** low
- **Status:** fixed: 2026-12-28
- **Area:** `crates/viewport`: `strokes.wgsl`, `pick.rs`
- **Opened:** 2026-12-28 at 99315f1
- **Evidence:** test `the_same_conditional_lines_are_seen`, line 118 of `oracle/samples/views.txt`
- **Cause:** with both control points behind the line, the sides compared were rounding errors
- **Fix:** then the place of the control points around the line decides, for drawing and pointing alike

## A press on a lone point took nothing

A press on a point that belongs to no line or surface found nothing, even with a surface right behind it.

- **Tags:** bug
- **Priority:** low
- **Status:** fixed: 2026-12-28
- **Area:** `crates/editor/src/picking.rs`
- **Opened:** 2026-12-28 at 99315f1
- **Fix:** where nothing meets in a point, whatever is nearest counts as everywhere else

## A question closes the dialog that is open

A file that the system opens while a dialog is up can bring a question, which takes the dialog's place. What was typed into a small form there is gone; nothing of a part is.

- **Tags:** bug
- **Priority:** low
- **Status:** fixed: 2026-12-28
- **Area:** `crates/web`: `overlays/open.rs`
- **Opened:** 2026-12-28 at 99315f1
- **Fix:** what is open over the page is a stack (`Overlays`), and a question goes on top of it

## Turning a view tips the part over

Dragging turns around the axes the screen had at the press, as in the original: the part leans after a sideways drag, tips to the side late in long drags, and turns faster up and down than sideways.

- **Tags:** bug, behavior
- **Priority:** high
- **Status:** fixed: 2026-12-29
- **Area:** `crates/viewport/src/steering.rs`
- **Opened:** 2026-12-29 at d832f82
- **Evidence:** walk `steering`; `MouseActions.java:381-404`
- **Fix:** "New controls" keep the part upright; the user chose that the original's stay the usual ones

## What the pointer holds in a view got stuck or lost

A drag went on under another button or after the window lost the focus, Escape gave nothing up, what was seen from near flew out of the view while it turned, and the wheel left another view the current one.

- **Tags:** bug
- **Class:** relying on being told that something ended
- **Priority:** medium
- **Status:** fixed: 2026-12-29
- **Area:** `crates/editor/src/hand.rs`, `crates/web/src/views/pointer.rs`
- **Opened:** 2026-12-29 at d832f82
- **Evidence:** walk `steering`, tests of `hand.rs`
- **Fix:** every movement compares the pressed buttons, a new press ends a lost one, and with the new controls turning takes its depth from what is seen in the middle

## What lies over a view jumped ahead of the part and was hard to read on it

Handles and axes were at the end of a turn before the part, a drag that met a named side was slowed down, and names and numbers vanished on dark parts.

- **Tags:** bug
- **Priority:** low
- **Status:** fixed: 2026-12-29
- **Area:** `crates/web/src/views/canvas.rs`, `crates/web/style/views.css`
- **Opened:** 2026-12-29 at d832f82
- **Fix:** only commands send cameras on journeys, the page draws everything from the same camera, and words have the background behind them
