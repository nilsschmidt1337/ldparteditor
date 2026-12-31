# Architecture

A part editor for LDraw files as a web page, with the same abilities on the command line. It is a rewrite of
LDPartEditor by Nils Schmidt (MIT). "The original" means that program, version 1.9.07-dev, commit `58369f1f`.

## Primitives

- **Document**: an ordered list of lines, each with a lasting id, its exact text and its meaning. It never changes; an
  edit gives a new one that shares every untouched line. The original kept four copies of a part and reconciled them
  with timers, which caused most of its slowness and lost edits. Here text, drawing and tools all read the one Document.
- **Edit**: replace, insert or remove lines by id. Typing, dragging, tools and reloading all produce Edits, so undo,
  merging and "what changed" exist once.
- **Library file and instance**: a file is read once; every use of it is a placement, a colour and a winding.
- **Operation**: a tool, a pure function from an `Input` (Document, library, what is selected and hidden) and typed
  settings to an Edit and a report. Its settings are declared once and give the form, the command line options and the
  checks. What it is called and is for is its row in `TOOLS`.
- **Solid**: a body with a volume, for joining and cutting (`mesh`). The `!LPE CSG_…` lines of a part build them (`ldraw`);
  what a body looks like belongs to the line that puts it somewhere, and is never stored.
- **Command**: everything a user can do, in one list. Buttons, search, keys, command line and agents are made from it.
  A name in the program goes through `command!`, so one that doesn't exist fails to compile.
- **Home**: the layer and the path of a part's file. Layers hide each other in this order: files beside the part, the
  project, the unofficial library, the official one. A part is changed as soon as its Home or its text differs from what
  its file last said; moving to another layer makes a version of its own there and leaves the old file.
- **Preference**: something the user has chosen, declared once. The settings screen, the command line and the reader of
  the original's settings are made from the list.
- **Viewing**: how somebody looks at parts. It says nothing about the parts.

## Crates

Arrows only point down.

| Crate | Owns | Knows nothing of |
|---|---|---|
| `decimal` | exact numbers with the original's rules, formulas | everything else |
| `mesh` | points, planes, placements, `VertexKey`, what is near (`Near` for shapes, `Cells` for points), geometry, how faces fold and bulge beside each other | LDraw |
| `ldraw` | the file language, colours, the library, drawing context, `flatten`, inlining, checks and repairs | screens |
| `tools` | Operations, `Selection`, copying what is selected, moving it and in which steps | screens, who runs them |
| `viewport` | drawing models, finding what is under a point, how views share the screen and are steered | LDraw, this app |
| `painter` | turning the lines of a part into models, piece by piece | who looks at them, history |
| `store` | `Store`, archives, packs | parts that are open, pages |
| `editor` | open parts, history, commands, settings, jobs, `Stage` (what the views show of a part), `Shelves` | pages, files |
| `web` | the page, browser files, workers | |
| `cli` | files on disk, JSON answers, pictures | |

`oracle` compares with the original and is only used by tests.

## Seams

- `Store`: where files are (disk, a folder in the browser, the browser's own storage, a pack, memory). A write replaces
  a file whole or not at all; everything about lost files rests on that one promise. `Shelves` says which Stores have the
  files of which layer, and is the only one that reads, saves and looks for changed files.
- `Job`: work that may happen elsewhere. The page gives it to a worker, others do it at once. A worker is a second copy
  of the program without shared memory, so stable Rust is enough and cancelling always works: the worker ends.
- `SurfaceTarget`: where drawing goes. Pictures and tests draw off-screen with the same code.

## Decisions

- **Vertex identity** is `VertexKey`, which repeats the original's rounding exactly, as files were made with it. A
  comparison becomes a lookup, which is what makes the tools fast.
- **What a saved file means stays; what the original's program does wrong is fixed.** Lines of the LDraw standard follow
  the standard, `!LPE` lines the original. Every difference on purpose is in `oracle/fixes.tsv`.
- **Files are recognised by what they hold**, not by their names: text of any common encoding becomes UTF-8 where it is
  read, and what is no text is refused there, so nothing further in has to ask.
- **What people type and what files say are calculated differently.** `calculate` works as people do, `evaluate` as Java,
  whose whole numbers existing files count on.
- **Numbers end at `REACH`**, beyond which 32-bit drawing has no digits left. A line that goes beyond is an issue.
- **Checks follow the Document.** `Checks` keeps what it learned about each line by its id and looks only at what changed,
  so the text, the header, the command line and typing ask the same thing at no cost. An issue is a kind and a line, never
  a text; `fix` answers with an Edit like any tool, so repairs are undone and previewed like everything else.
- **The text editor owns nothing.** `js/text.js` tells whole changed lines, `editor` turns them into one Edit, and the
  page shows what came of it. So several cursors, tied points and tools that are tried out need no second way to write.
  For each line on the screen it asks how it looks; only `ldraw` knows what the words of a line are.
- **Suggestions come from the list that reads** the words, so what is suggested is always known, and the other way round.
- **One selection.** The lines of the text cursor are the selection of the part. Commands for lines work on the same
  lines whether they were chosen in the text or in the picture. If a change takes the line of the cursor away, the part
  itself moves the cursor to where the text shows it.
- **One row for each kind.** Kinds of issues, statements of the header, commands and tools are rows of a table with
  everything that belongs to them, so a new one is a row and can't be forgotten anywhere. A menu says only which rows it
  has.
- **Files of the official library can only be looked at**, as in the original; they change on `library.ldraw.org`.
- **Drawing caches by chunk**: `Painter` cuts a part where the ids of its lines say so, so that a change draws one chunk
  again, wherever it happens. What only changes its place while it is held (`Carried`) keeps the models it had when it
  was grabbed and is drawn through the placement of their uses, so that a step sends nothing of it to the chip.
- **What is begun by hand ends with what it was begun in.** The `Hand` changes nothing itself but answers with deeds, and
  drops what it does once the views lie differently. A part lets go of what is held before anything else changes it, and
  a shape that is added loses its points in another part. So no half-done gesture can reach the wrong place.
- **Dragging starts over from where it was grabbed** at every step, so long drags gather no rounding. A `Grip` holds
  each different point once. It also keeps the lines it moves and changes them in place once nobody shows the place
  before anymore, as making new ones took a quarter of each step.
- **Tools hold a part in one of two ways.** A `Grip` moves points and whole files and is made to be asked again at every
  step of a drag. A `Draft` changes shapes that share points, adds and removes them, and is used once. Both write a line
  again only where it changes, and `Shape::mended` alone says what is left of a shape that can't be written. New shapes
  go through `tools::sound`, so no tool makes what the checks would report.
- **A `Part` keeps what is known about it**, like what it consists of, and follows its changes line by line. While very
  much is dragged, the text and the checks wait until it is let go, so that the picture keeps up.
- **Pointing reads the same scene that is drawn**: every `Model` makes one tree of its own when it is first asked, which
  all its uses share. So a change costs only the tree of its chunk, and nothing is found that can't be seen.
- **Finer curves only stand for the shapes of a file.** They are drawn in their place, and whatever is taken is still a
  shape of the file.
- **What is drawn by hand lies on what is under the pointer** (`level`), or else as deep as the point before. The place
  that is told is the one that is taken.
- **Views are controlled as in the original, or in the new way** (`Mouse::is_new`), as the user decided. The new way keeps
  a part upright (`SteeringKind::Orbit`), turns around what is seen, zooms to the pointer and keeps the place when the
  side changes. One choice covers all of it, so nobody has to put ways together that don't fit, and every improvement
  goes behind it: the way of the original is checked against the program itself (`crates/editor/tests/steering.rs`).
- **The hand moves a camera at once, a command sends it on a journey** (`Viewing::travel`), with the new controls. A
  picture may show the way there, and what lies over the view goes along; everything else already counts with where it
  ends.
- **What is held keeps its colour**: it is outlined and only lightly tinted.
- **What is hidden belongs to the history, not to the Document**, so undo brings it back and no file ever says it.
- **One scene serves all views.** A model holds what any view may need; the `Look` of a view chooses from it (`Occasion`,
  `Layer`, modes of faces and strokes). So a change is painted once, however many views show it differently. A use of a
  file gets a model of its own only where single shapes of it are held or hidden, or where it bulges differently.
- **Views draw from front to back**, layer by layer, and mix each layer under what is there. That makes transparency right
  whatever the order of lines, without sorting or lists on the chip, which WebGL2 doesn't have.
- **A stroke is hidden by what covers its axis**, not by what covers its pixels. Otherwise a surface cuts the half of
  each line that lies on it, and curved ones look dashed.
- **Points and lines that crowd get thinner**, by how many there are for the space they have, so that a small picture of
  a big part stays readable.
- **Numbers, axes and rulers are `Sketch`es** in the page's own letters, not drawn by the chip.
- **What is written over a view is always readable**: `Theme::told` takes its colours from the background, which also lies
  behind the words where a part is under them, and `fitting` keeps the part clear of what covers the view.
- **Colours are mixed as they are written**, without gamma, like in every other LDraw program.
- **Content reaches the graphics chip through the queue**, as mapping memory fails if the chip went away. The page then
  gets it ready again.
- **The editor never waits.** Whatever takes time is prepared by it, done with a Store, and noted by it again
  (`saving` → `Shelves::save` → `note_written`). What only the program around it can do, a Command asks for with a
  `Request`.
- **Saving looks before it writes**, and compares with what the file said last, so that nobody's work is replaced
  unasked. No clock or date is trusted. Whoever writes a file waits for whoever does already, so the last save counts.
- **What a tool would do is only in the views**, which say so. The text, the checks and the files are the part as it is,
  so nobody takes one for the other. Saving, closing and giving away ask about it (`Part::pending`), saving by itself
  leaves it alone.
- **Every change has a copy at once** (`Safety`): all of a part, then each change as a file of its own. Files are only
  added, and removed in an order in which whatever is left fits together, so an end at any moment loses nothing. A copy
  knows its project, its file and what that said last, so that a part comes back as it was and saving still asks. What is
  held isn't a change yet: it is copied once it is let go, so that moving a large part doesn't write all of it at every
  step.
- **A part follows its file even while that is away**, as many programs replace a file by taking the old one away first.
- **Pictures behind a part are copied into its project**, so that they stay with it.
- **Every setting is stored under its own name**, so a window writes only what it changed and never takes back what
  another one chose. If the browser keeps nothing, people are told once.
- **Every window has its own project**: the Editor holds it, the stored settings only say which one to begin with. So
  windows don't change the project of each other.
- **The library is a pack**: an index with titles and references, and compressed blocks, which never change under their
  name. A part loads the index and the few blocks it needs. The command line makes packs.
- **One window owns the parts**, their past and their files. A second one is a `Mirror`: it gets every change as an Edit,
  sends its own as errands, and closes when the first one ends, which a lock of the browser tells. So two windows never
  write the same file.
- **Keys count by their sign, or else by their place**, so that every keyboard reaches all commands. Browsers keep theirs.
- **A Command that can't do anything says what it lacks** (`Command::check`), wherever it is shown. A refusal names what
  is wrong and what would do.
- **The focus stays where somebody works** (`focus`): one observer gives it back when what had it goes away, so that no
  dialog, menu or tool has to think of it.
- **What is open over the page is a stack** (`Overlays`). Whatever people open takes the place of the last; what the
  program asks comes on top, so that a question never costs anybody what they were doing. The
  clipboard doesn't reach a part that is covered.
- **A message lasts by its own time**, whatever opens over it, and what it offers is gone once the part has changed. Only
  news is told to screen readers; the place, the zoom and lengths are there to be read.
- **Sizes follow the letters** of the browser (`rem`), and small windows have layouts of their own (`small.css`), so large
  letters and small screens are one case.
- **English is the key of every text.** A language is one table (`languages/<code>.json`) laid over the finished page, so
  no code knows about languages. What people wrote themselves carries `translate="no"`.
- **The page works without a net**: `sw.js` keeps whole versions of it and is registered after the start, so that it can't
  stop one. The host says which version opens, so loading the page again always gives the newest; what is kept only
  opens if the host doesn't answer. A page that is open keeps its version, as older ones only go once no page is open.
- **`.github/workflows/page.yml` puts every state of `main` online** at GitHub Pages, with the parts of LDraw.org as they
  are then. There is no relay there, so parts under review come with the page as a library of their own.
- **A version of the page is one folder**, named after its content, and only `index.html` says which. So a browser or host
  that keeps old files can't pair them with new ones. Code asks for its files with `beside`.
- **The page talks to its own address only**, and the browser enforces it. Parts under review come through `relay/`, a
  small program for whoever hosts the page, as LDraw.org doesn't let pages of others read its files.
- **What stops the program until somebody answers** (`print`, new windows) starts in JavaScript, outside of the program's
  own work: Firefox would begin other work of the program in the middle of it, which Rust forbids.
- **The name of the program** is written in `index.html` only.
- **Settings of a tool are text**, which may be a formula, until the tool reads them. The page, the command line and
  stored settings share that form. A setting has a `Kind`, and the page has one control for each kind, so that no tool
  needs a form of its own. What a tool can't know, like where the handles are, is only the `Start` of a setting: the app
  fills it in, and people see and change it.
- **A tool that is tried changes nothing.** Every change of the part, the selection or a setting makes new `Work`; the
  result belongs to that work only, so one that comes late is never shown. While new work is done, the last answer stays.
- **What is written before a line only for it goes with it** (`Document::with_statements`, `whole`), whoever removes, moves,
  copies or replaces it (`Change::Swap`).
- **An inlined file comes back by comparison** (`linked`): what inlining would write now is held against what stands there,
  so only lines that were really changed change the file. A block without an end is reported and takes no line.
- **Solids are cut by planes with 64-bit floats** and written in the original's rounding. Every piece keeps the plane it
  was cut from, so cutting again doesn't let it drift. While something is dragged, curves are coarser (`SolidDetail`).
- **Primitives, rings and texts are calculated, not stored.** `ldraw::primitive` is the one place that knows how a round
  primitive looks and is called; showing finer curves, the generator and the search for rings all use it.
- **Searches end by themselves.** Tools limit their steps and how much they make, never their time, so that the same
  input gives the same result on every machine.

## Dependencies

| Crate | Why |
|---|---|
| `dioxus` | the page in Rust with real elements, so that keyboards and screen readers work |
| CodeMirror 6 (JavaScript) | no Rust text editor is near it for other alphabets, phones and screen readers; it only shows the Document. Modules: state, view, commands, autocomplete |
| `wgpu`, `bytemuck` | one drawing code for WebGPU and WebGL2 |
| `imbl` | persistent lists and tables behind Document, History and the library |
| `ethnum` | 256-bit steps of exact numbers |
| `serde`, `serde_json` | jobs, settings, command line answers |
| `thiserror`, `smart-default` | what an error says, and the usual value of a setting, stand once where it is declared |
| `miniz_oxide` | packs, archives and the original's settings, which are all Deflate |
| `png` | pictures |
| `spade` | dividing flat outlines into triangles |
| `skrifa`, `harfrust`, `unicode-bidi` | outlines of letters, and which stand where in every script |
| `tracing`, `tracing-wasm`, `console_error_panic_hook` | logs, never with contents of files |
| `futures-channel`, `pollster` | waiting for the graphics chip, files and answers of people |
| `wasm-bindgen`, `wasm-bindgen-futures`, `js-sys`, `web-sys` | the browser |
