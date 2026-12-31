// The text editor: shows the lines of a part and tells what somebody does there. The part itself lives in the editor;
// this never changes anything by itself, and its own undo is off.
import { Annotation, Compartment, EditorSelection, EditorState, Prec } from "@codemirror/state";
import { Decoration, EditorView, GutterMarker, ViewPlugin, drawSelection } from "@codemirror/view";
import { gutter, hoverTooltip, keymap } from "@codemirror/view";
import { acceptCompletion, autocompletion, completionStatus } from "@codemirror/autocomplete";
import { moveCompletionSelection, selectedCompletion, startCompletion } from "@codemirror/autocomplete";
import { defaultKeymap } from "@codemirror/commands";

/** Marks changes that come from the editor and not from the person who types. */
const outside = Annotation.define();

const isControl = (event) => event.ctrlKey || event.metaKey;

/** The number of a line. */
class LineNumber extends GutterMarker {
  constructor(number, elementClass = "") {
    super();
    Object.assign(this, { number, elementClass });
  }
  eq(other) {
    return other.number === this.number && other.elementClass === this.elementClass;
  }
  toDOM() {
    return document.createTextNode(this.number);
  }
}

/** The looks of the lines on the screen and of their numbers, as the listener tells them. */
function looks(listener) {
  const lines = ViewPlugin.define(
    (view) => {
      const plugin = {
        update() {
          const { doc, selection } = view.state;
          const current = selection.main.empty && doc.lineAt(selection.main.head).number;
          const found = [];
          this.numbers = new Map();
          for (const { from } of view.viewportLineBlocks) {
            const { number, text } = doc.lineAt(from);
            const [line, ofNumber, ...tokens] = listener.look(number - 1, text);
            this.numbers.set(from, new LineNumber(number, ofNumber));
            found.push(Decoration.line({ class: line + (number === current ? "line-current" : "") }).range(from));
            for (const [start, end, name, style] of tokens) {
              const look = Decoration.mark({ class: name, attributes: style && { style } });
              found.push(look.range(from + start, from + end));
            }
          }
          this.decorations = Decoration.set(found, true);
        },
      };
      plugin.update();
      return plugin;
    },
    { decorations: (plugin) => plugin.decorations },
  );
  const spacer = (view) => new LineNumber(view.state.doc.lines);
  const numbers = gutter({
    class: "cm-lineNumbers",
    lineMarker: (view, { from }) => view.plugin(lines).numbers.get(from) ?? null,
    lineMarkerChange: () => true,
    initialSpacer: spacer,
    updateSpacer: (_, { view }) => spacer(view),
    domEventHandlers: {
      // A line with its break, the second time without; with Ctrl everything up to that line.
      mousedown(view, { from }, event) {
        const { doc, selection } = view.state;
        const line = doc.lineAt(from);
        const { anchor, from: start, to } = selection.main;
        const end = Math.min(line.to + 1, doc.length);
        const isTaken = start === line.from && to === end;
        const next = isControl(event)
          ? { anchor, head: line.from < anchor ? line.from : end }
          : { anchor: line.from, head: isTaken ? line.to : end };
        view.dispatch({ selection: next, userEvent: "select.pointer" });
        view.focus();
        return true;
      },
    },
  });
  return [lines, numbers];
}

/** What is selected: the first line and column, then the last ones, for every cursor with the main one last. */
const selected = ({ doc, selection: { main, ranges } }) =>
  [...ranges.filter((range) => range !== main), main].flatMap(({ from, to }) => [from, to]).flatMap((at) => {
    const line = doc.lineAt(at);
    return [line.number - 1, at - line.from];
  });

/** The line at a place of the page. */
const lineUnder = (place, view) => view.state.doc.lineAt(view.posAtCoords(place, false)).number - 1;

/** Whole lines that changed: `[from, to, text]`, the lines `from` to `to` (without `to`) of before now read `text`. */
function changedLines({ changes, startState: { doc: before }, state: { doc: after } }) {
  const found = [];
  changes.iterChangedRanges((fromA, toA, fromB, toB) => {
    const from = [before.lineAt(fromA).number - 1, after.lineAt(fromB).number - 1];
    const to = [before.lineAt(toA).number, after.lineAt(toB).number];
    const last = found.at(-1);
    // Several cursors may be in one line.
    if (last && (from[0] < last.to[0] || from[1] < last.to[1])) last.to = to;
    else found.push({ from, to });
  });
  return found.map(({ from, to }) => [
    from[0],
    to[0],
    after.sliceString(after.line(from[1] + 1).from, after.line(to[1]).to, "\n"),
  ]);
}

/** The change that turns one text into another, without what both begin and end with, so that a cursor there stays. */
function trimmed(from, old, now) {
  const most = Math.min(old.length, now.length);
  let start = 0;
  while (start < most && old[start] === now[start]) start++;
  let end = 0;
  while (end < most - start && old.at(-1 - end) === now.at(-1 - end)) end++;
  return { from: from + start, to: from + old.length - end, insert: now.slice(start, now.length - end) };
}

/** The changes that turn a line into another one, word by word if it has as many. */
function rewrite({ from, text }, now) {
  const [old, next] = [text, now].map((text) => text.split(/(\s+)/));
  if (old.length !== next.length) return [trimmed(from, text, now)];
  return old.flatMap((piece, index) => {
    const start = from;
    from += piece.length;
    return piece === next[index] ? [] : [{ from: start, to: from, insert: next[index] }];
  });
}

/** Up to this many lines are rewritten word by word. */
const MOST_REWRITTEN = 500;

/** The changes for one of `Text.update`. */
function changesFor(doc, [from, to, text]) {
  const lines = text?.split("\n") ?? [];
  if (lines.length === to - from && lines.length <= MOST_REWRITTEN) {
    return lines.flatMap((line, at) => rewrite(doc.line(from + at + 1), line));
  }
  if (lines.length && to > from) {
    const start = doc.line(from + 1).from;
    return [trimmed(start, doc.sliceString(start, doc.line(to).to), text)];
  }
  // Whole lines come and go with the break before them, and at the top with the one behind.
  if (from > 0) return [{ from: doc.line(from).to, to: doc.line(to).to, insert: ["", ...lines].join("\n") }];
  return [{ from: 0, to: doc.line(to + 1).from, insert: [...lines, ""].join("\n") }];
}

/** Typing of one kind at the same place goes on with the step before. */
const GOES_ON = ["input.type", "delete.backward", "delete.forward"];

/** Takes the suggestion that is chosen, or else the first one. */
const take = (view) =>
  completionStatus(view.state) === "pending" ||
  ((selectedCompletion(view.state) || moveCompletionSelection(true)(view)) && acceptCompletion(view));

function extensions(label, listener, locked) {
  let last = null;
  const told = EditorView.updateListener.of((update) => {
    const { docChanged, selectionSet, state, transactions } = update;
    if (!docChanged && !selectionSet) return;
    const own = transactions.filter((transaction) => !transaction.annotation(outside));
    const isKind = (kind) => own.length && own.every((transaction) => transaction.isUserEvent(kind));
    let now = null;
    if (docChanged && own.length) {
      const changed = changedLines(update);
      const kind = GOES_ON.find(isKind);
      now = kind && [kind, ...changed.map(([from]) => from)].join();
      listener.typed(changed, Boolean(now) && now === last);
    }
    last = now;
    const { head, to } = state.selection.main;
    listener.placed(selected(state), head === to, own.length > 0);
  });

  const complete = ({ state, pos, explicit }) => {
    const line = state.doc.lineAt(pos);
    const column = pos - line.from;
    const [start, end, ...found] = listener.complete(line.number - 1, line.text, column);
    if (!found.length || (!explicit && start === column)) return null;
    const options = found.map(([label, detail]) => ({ label, detail }));
    return { from: line.from + start, to: line.from + end, options, filter: false };
  };

  const showLinks = (event, view) => {
    view.dom.parentElement.classList.toggle("follows", isControl(event) && event.shiftKey);
  };
  /** Says why nothing can be changed, if nothing can. */
  const isRefused = ({ state }) => {
    if (state.readOnly) listener.refused();
    return state.readOnly;
  };
  const handlers = Prec.high(
    EditorView.domEventHandlers({
      keydown(event, view) {
        showLinks(event, view);
        const closesList = event.key === "Escape" && completionStatus(view.state) === "active";
        return !event.isComposing && !closesList && listener.press(event);
      },
      keyup: showLinks,
      mousemove: showLinks,
      mousedown(event, view) {
        if (!isControl(event) || !event.shiftKey) return false;
        listener.follow(lineUnder(event, view));
        return true;
      },
      beforeinput: (_, view) => isRefused(view),
      // Files are for the page.
      drop: (event) => event.dataTransfer.files.length > 0,
    }),
  );

  const tip = hoverTooltip((view, pos) => {
    const textContent = listener.about(view.state.doc.lineAt(pos).number - 1);
    const dom = Object.assign(document.createElement("div"), { className: "tip", textContent });
    return textContent ? { pos, create: () => ({ dom }) } : null;
  });

  return [
    looks(listener),
    drawSelection(),
    told,
    handlers,
    tip,
    locked.of(EditorState.readOnly.of(false)),
    autocompletion({ override: [complete], selectOnOpen: false, interactionDelay: 0, icons: false }),
    keymap.of([
      { key: "Tab", run: take },
      { key: "Enter", run: ({ state }) => !state.readOnly && listener.enter() },
      ...defaultKeymap,
    ]),
    EditorState.allowMultipleSelections.of(true),
    // Only spaces are between words, so that `-1.5` is one.
    EditorState.languageData.of(() => [{ wordChars: "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~" }]),
    EditorView.contentAttributes.of({ "aria-label": label, spellcheck: "false" }),
  ];
}

/** A text editor in an element. It tells a `Listener` (see `src/text/lines.rs`) everything that somebody does. */
export class Text {
  constructor(parent, label, listener) {
    this.locked = new Compartment();
    this.empty = EditorState.create({ extensions: extensions(label, listener, this.locked) });
    this.view = new EditorView({ parent, state: this.empty });
  }

  #dispatch(change) {
    this.view.dispatch({ ...change, annotations: outside.of(true) });
  }

  /** What is shown now, with the cursor and the place, for `restore`. */
  keep() {
    return { state: this.view.state, scroll: this.view.scrollSnapshot() };
  }

  /** Shows again what was kept, or an empty text. */
  restore(kept) {
    this.view.setState(kept?.state ?? this.empty);
    // What wasn't shown before begins at its top.
    this.view.scrollDOM.scrollTo(0, 0);
    this.#dispatch({ selection: this.view.state.selection, effects: kept?.scroll ?? [] });
  }

  /**
   * Makes changes `[from, to, text]`, where the lines `from` to `to` (without `to`) give way to the lines in `text`, or
   * to nothing if it is null. Then it asks again how everything looks.
   */
  update(changes, isLocked) {
    const { doc, readOnly } = this.view.state;
    const lock = isLocked === readOnly ? [] : this.locked.reconfigure(EditorState.readOnly.of(isLocked));
    this.#dispatch({ changes: changes.flatMap((change) => changesFor(doc, change)), effects: lock });
    this.view.requestMeasure();
  }

  /** What is selected, see `selected`. */
  selection() {
    return selected(this.view.state);
  }

  /** Selects some text, given as `selected` tells it, and shows the last piece in the middle. */
  select(ends) {
    const { doc } = this.view.state;
    const at = (index) => {
      const line = doc.line(Math.min(ends[index] + 1, doc.lines));
      return Math.min(line.from + ends[index + 1], line.to);
    };
    const ranges = [];
    for (let index = 0; index < ends.length; index += 4) {
      ranges.push(EditorSelection.range(at(index), at(index + 2)));
    }
    const effects = EditorView.scrollIntoView(ranges.at(-1).head, { y: "center" });
    this.#dispatch({ selection: EditorSelection.create(ranges, ranges.length - 1), effects });
  }

  /** Scrolls to a line if it isn't seen, with some lines around it. The cursor stays where it is. */
  reveal(number) {
    const { doc } = this.view.state;
    const line = doc.line(Math.min(number + 1, doc.lines));
    this.#dispatch({ effects: EditorView.scrollIntoView(line.from, { y: "nearest", yMargin: 60 }) });
  }

  /** The line at a place of the page. */
  lineAt(x, y) {
    return lineUnder({ x, y }, this.view);
  }

  /** Lets the keys go here, and offers what can be written at the cursor if wanted. */
  focus(suggests) {
    this.view.focus();
    if (suggests) startCompletion(this.view);
  }
}
