use std::collections::{BTreeSet, HashMap};
use std::ops::Range;
use std::sync::Arc;

use dioxus::html::geometry::ClientPoint;
use dioxus::prelude::*;
use editor::{Editor, Keys, Mark, PartId, Show, Span, Step};
use js_sys::Array;
use ldraw::{Colour, Document, Issue, IssueKind, Line, LineId, Meaning, Reference};
use mesh::Placement;
use wasm_bindgen::prelude::*;
use web_sys::KeyboardEvent;

use super::{looks, show};
use crate::app::{App, soon};
use crate::keyboard;
use crate::panels::chip;

#[wasm_bindgen(module = "/js/text.js")]
extern "C" {
    /// The text editor, see `js/text.js`.
    #[derive(Clone)]
    type Text;

    #[wasm_bindgen(constructor)]
    fn new(parent: &web_sys::Element, label: &str, listener: Listener) -> Text;
    #[wasm_bindgen(method)]
    fn keep(this: &Text) -> JsValue;
    #[wasm_bindgen(method)]
    fn restore(this: &Text, kept: &JsValue);
    #[wasm_bindgen(method)]
    fn update(this: &Text, changes: Array, is_locked: bool);
    #[wasm_bindgen(method)]
    fn selection(this: &Text) -> Vec<u32>;
    #[wasm_bindgen(method)]
    fn select(this: &Text, ends: Vec<u32>);
    #[wasm_bindgen(method)]
    fn reveal(this: &Text, line: usize);
    #[wasm_bindgen(method)]
    fn focus(this: &Text, suggests: bool);
    #[wasm_bindgen(method, js_name = lineAt)]
    fn line_at(this: &Text, x: f64, y: f64) -> usize;
}

/// The text editor of the page, which shows the part that is worked on as it is, also while the views show what a tool
/// would do. Places it takes and gives are those in the part.
#[derive(Clone, Copy)]
pub struct Writer {
    app: App,
    text: CopyValue<Option<Text>>,
    shown: CopyValue<Shown>,
    /// Where the cursor is: the line and how many letters are before it.
    pub cursor: Signal<(usize, usize)>,
}

/// What the text editor shows. It asks for this while it changes, so nobody may hold it then.
#[derive(Default)]
struct Shown {
    part: Option<PartId>,
    document: Document,
    /// The worst that is wrong with each line.
    worst: HashMap<LineId, IssueKind>,
    /// What it showed of the other open parts.
    kept: HashMap<PartId, (JsValue, Document)>,
}

impl Writer {
    pub fn new(app: App) -> Self {
        Self { app, text: CopyValue::new(None), shown: CopyValue::default(), cursor: Signal::new((0, 0)) }
    }

    /// Puts the text editor into an element.
    pub fn mount(mut self, parent: &web_sys::Element) {
        let text = Text::new(parent, "The text of the part", Listener(self));
        self.text.set(Some(text));
    }

    /// Brings the text up to date with the part.
    pub fn follow(mut self, editor: &Editor, issues: &[Issue]) {
        let Some(text) = self.text.cloned() else { return };
        let part = editor.part();
        let next = editor.current();
        if next != self.shown.read().part {
            let state = text.keep();
            let state = self.shown.with_mut(|shown| {
                let document = std::mem::take(&mut shown.document);
                shown.kept.extend(shown.part.map(|part| (part, (state, document))));
                shown.kept.retain(|id, _| editor.parts().iter().any(|part| part.id() == *id));
                shown.part = next;
                let (state, document) = next.and_then(|part| shown.kept.remove(&part)).unwrap_or_default();
                shown.document = document;
                state
            });
            // With its cursor where it was the last time.
            text.restore(&state);
        }
        let document = part.map(|part| part.document());
        let waits = part.is_some_and(|part| part.moves_many());
        let changes = Array::new();
        self.shown.with_mut(|shown| {
            if let Some(document) = document.filter(|document| !waits && !document.is_same(&shown.document)) {
                for (old, new) in document.changed_ranges(&shown.document) {
                    let texts: Vec<&str> =
                        document.lines().skip(new.start).take(new.len()).map(|line| line.text()).collect();
                    let text = if texts.is_empty() { JsValue::NULL } else { texts.join("\n").into() };
                    changes.push(&Array::of3(&(old.start as u32).into(), &(old.end as u32).into(), &text));
                }
                shown.document = document.clone();
            }
            shown.worst.clear();
            let found = issues.iter().filter_map(|issue| Some((issue.line?, issue.kind)));
            for (line, kind) in found {
                let worst = shown.worst.entry(line).or_insert(kind);
                if kind.severity() < worst.severity() {
                    *worst = kind;
                }
            }
        });
        text.update(changes, part.is_none_or(|part| part.is_read_only()));
    }

    /// Selects some text where it can be seen.
    pub fn show(self, show: Show) {
        let Some(text) = self.text.cloned() else { return };
        let ends = show.spans.iter().flat_map(|span| [span.start, span.end]).flat_map(|mark| {
            let position = self.shown_at(mark.line);
            let column = self.line(position as u32).map_or(0, |line| units(line.text(), mark.column));
            [position as u32, column as u32]
        });
        text.select(ends.collect());
        if show.keys != Keys::Stay {
            text.focus(show.keys == Keys::Suggestions);
        }
    }

    /// Scrolls to a line if it isn't seen. The cursor stays where it is.
    pub fn reveal(self, line: usize) {
        if let Some(text) = self.text.cloned() {
            text.reveal(self.shown_at(line));
        }
    }

    /// Where a line of the part is shown.
    fn shown_at(self, position: usize) -> usize {
        let line = self.app.editor.peek().part().and_then(|part| part.document().line_at(position)?.id().into());
        line.and_then(|line| self.shown.read().document.position(line)).unwrap_or(position)
    }

    /// Lets the keys go to the text.
    pub fn focus(self) {
        if let Some(text) = self.text.cloned() {
            text.focus(false);
        }
    }

    /// Puts a reference to a file above the line at a place of the page.
    pub fn put_file(self, name: &str, at: ClientPoint) {
        let Some(line) = self.text.cloned().map(|text| text.line_at(at.x, at.y)) else { return };
        let reference = Reference { colour: Colour::MAIN, placement: Placement::IDENTITY, name: name.to_owned() };
        let text = reference.to_string();
        if self.app.change(|editor| editor.write(&[(line..line, vec![&text])], Step::New)).is_some() {
            show(self.app, Span::at(line, text.len()), Keys::Text);
        }
    }

    /// The text that is selected, by the last cursor if there are several.
    pub fn selection(self) -> Span {
        let ends = self.text.cloned().map(|text| text.selection());
        ends.and_then(|ends| Some(self.span(*ends.last_chunk()?))).unwrap_or_default()
    }

    /// Some text by its first line and column and its last ones, as JavaScript counts them.
    fn span(self, [line, column, last, end]: [u32; 4]) -> Span {
        let mark = |line: u32, column: u32| {
            let column = self.line(line).map_or(0, |line| byte(line.text(), column));
            Mark { line: self.in_part(line).unwrap_or(line as usize), column }
        };
        Span { start: mark(line, column), end: mark(last, end) }
    }

    /// The line at a position, as it is shown.
    fn line(self, position: u32) -> Option<Arc<Line>> {
        self.shown.read().document.line_at(position as usize).cloned()
    }

    /// The position in the part of a shown line. It may be gone by now.
    fn in_part(self, position: u32) -> Option<usize> {
        self.app.editor.peek().part()?.document().position(self.line(position)?.id())
    }
}

/// What the text editor tells and asks. Columns count as in JavaScript.
#[wasm_bindgen]
pub struct Listener(Writer);

#[wasm_bindgen]
impl Listener {
    /// Somebody changed lines. Each change is `[from, to, text]`: the lines `from` to `to` (without `to`) of before now
    /// read `text`. `joins` says whether it goes on with the typing before.
    pub fn typed(&mut self, changes: Array, joins: bool) {
        let number = |value: JsValue| value.as_f64().unwrap_or_default() as usize;
        let changes: Vec<(Range<usize>, String)> = changes
            .iter()
            .map(|change| Array::from(&change))
            .map(|change| (number(change.get(0))..number(change.get(1)), change.get(2).as_string().unwrap_or_default()))
            .collect();
        let changes: Vec<(Range<usize>, Vec<&str>)> =
            changes.iter().map(|(lines, text)| (lines.clone(), text.split('\n').collect())).collect();
        self.0.shown.with_mut(|shown| {
            // The text editor shows this already. What else comes of it, or that it can't be, follows.
            let splices = changes.iter().flat_map(|(at, texts)| shown.document.splice(at.clone(), texts).changes);
            if let Ok(applied) = shown.document.apply(&splices.collect()) {
                shown.document = applied.document;
            }
        });
        self.0.app.change(|editor| editor.write(&changes, if joins { Step::Same } else { Step::New }));
    }

    /// The cursors are somewhere else. `ends` is what is selected, four numbers for each cursor and the main one last,
    /// and `last` whether that is at the end of its text. `own` says whether a person put it there.
    pub fn placed(&mut self, ends: &[u32], last: bool, own: bool) {
        let Some(([from, start, to, end], others)) = ends.as_chunks::<4>().0.split_last() else { return };
        let (from, start, to, end) = (*from, *start, *to, *end);
        let (line, column) = if last { (to, end) } else { (from, start) };
        let text = self.0.line(line);
        let text = text.as_ref().map_or("", |line| line.text());
        self.0.cursor.set((line as usize, text[..byte(text, column)].chars().count()));
        if !own {
            return;
        }
        // A line that the selection only touches doesn't count.
        let lines = |[from, _, to, end]: [u32; 4]| {
            let to = to + u32::from(end > 0 || from == to);
            let mut lines = (from..to).filter_map(|line| self.0.in_part(line));
            let first = lines.next();
            first.map_or(0..0, |first| first..lines.next_back().unwrap_or(first) + 1)
        };
        let main = lines([from, start, to, end]);
        if !main.is_empty() {
            let others: BTreeSet<usize> = others.iter().flat_map(|ends| lines(*ends)).collect();
            let others = others.into_iter().filter(|line| !main.contains(line));
            let column = if last { byte(text, column) } else { 0 };
            self.0.app.change(|editor| editor.put_cursor(others.chain(main.clone()), column));
        }
    }

    /// Runs the command for the text that belongs to the pressed keys. Says whether there was one.
    pub fn press(&self, event: &KeyboardEvent) -> bool {
        let app = self.0.app;
        let settings = app.settings.peek();
        let keys = keyboard::keys_of(event, |keys| settings.text_command(keys).is_some());
        let command = settings.text_command(&keys);
        // One that can't be done says why. Single keys may mean something else.
        let command = command.filter(|command| keys.contains('+') || command.is_ready(&app.editor.peek()));
        drop(settings);
        if let Some(command) = &command {
            app.run(*command);
        }
        command.is_some()
    }

    /// Works out the formulas in the line of the cursor. Says whether there were any.
    pub fn enter(&mut self) -> bool {
        self.0.app.editor.write().calculate().unwrap_or(false)
    }

    /// Somebody tried to change what nobody can.
    pub fn refused(&self) {
        self.0.app.change(|editor| editor.write(&[], Step::New));
    }

    /// How a line looks: the classes of the line and of its number, then `[from, to, class, colour]` for some of its
    /// text. `text` is what it says by now.
    pub fn look(&self, line: u32, text: &str) -> Array {
        let shown = self.0.shown.read();
        let editor = self.0.app.editor.peek();
        let (Some(line), Some(part)) = (shown.document.line_at(line as usize), editor.part()) else {
            return Array::of2(&"".into(), &"".into());
        };
        let id = line.id();
        let worst = shown.worst.get(&id).copied();
        let is_tried = part.answer().is_some_and(|answer| answer.changed.contains(&id));
        let classes =
            [(part.selection().lines.contains(&id), "line-held "), (part.hidden().lines.contains(&id), "line-hidden ")];
        let classes: String = classes.into_iter().filter(|(has_it, _)| *has_it).map(|(_, class)| class).collect();
        let token = worst.map(|kind| format!("token-{}", looks::level(kind.severity())));
        let number = format!("{} {}", if is_tried { "number-tried" } else { "" }, token.as_deref().unwrap_or_default());
        let words = looks::words(text);
        let look = |at: Range<usize>, class: &str, colour: Option<String>| {
            let [from, to] = [at.start, at.end].map(|at| JsValue::from(units(text, at) as u32));
            Array::of4(&from, &to, &class.into(), &colour.into()).into()
        };
        let tied = part.tied_points().iter().filter(|(line, _)| *line == id);
        let tied = tied.filter_map(|(_, point)| looks::point(line, *point, &words));
        let about = worst.and_then(|kind| looks::about(kind, line, &words));
        let colour = words.get(1).filter(|_| matches!(text.as_bytes()[words[0].clone()], [b'1'..=b'5']));
        let colour = colour.and_then(|at| Some((at.clone(), self.colour(&editor, &text[at.clone()])?)));
        [JsValue::from(classes), number.into()]
            .into_iter()
            .chain(looks::by_meaning(text, &words).into_iter().map(|(at, class)| look(at, class, None)))
            .chain(colour.map(|(at, colour)| look(at, "chip", Some(colour))))
            .chain(about.map(|at| look(at, &token.unwrap_or_default(), None)))
            .chain(tied.map(|at| look(at, "token-tied", None)))
            .collect()
    }

    /// The CSS for a colour that the palette knows.
    fn colour(&self, editor: &Editor, word: &str) -> Option<String> {
        let (colour, main) = (Colour::parse(word)?, self.0.app.viewing.peek().main);
        editor.palette().seen(colour, main).map(|_| chip(editor.palette(), colour, main))
    }

    /// What can be written at a place in a line: the columns between which the text gives way, then `[text, about]`.
    pub fn complete(&self, line: u32, text: &str, column: u32) -> Array {
        let completion = self.0.app.editor.peek().complete(line as usize, text, byte(text, column));
        let suggestions = completion.suggestions.iter();
        let suggestions =
            suggestions.map(|suggestion| Array::of2(&(&*suggestion.text).into(), &(&*suggestion.about).into()).into());
        let Range { start, end } = completion.place;
        [start, end].map(|at| JsValue::from(units(text, at) as u32)).into_iter().chain(suggestions).collect()
    }

    /// What is wrong with a line, or an empty text.
    pub fn about(&self, line: u32) -> String {
        let (Some(line), editor) = (self.0.line(line), self.0.app.editor.peek()) else { return String::new() };
        let Some(part) = editor.part() else { return String::new() };
        let issues = editor.issues();
        let marked = Some(line.id()).filter(|line| self.0.shown.read().worst.contains_key(line));
        let own = issues.iter().filter(|issue| marked.is_some() && issue.line == marked);
        own.map(|issue| issue.words(part.document())).collect::<Vec<_>>().join("\n")
    }

    /// Opens the file that a line refers to.
    pub fn follow(&self, line: u32) {
        if let Some(Meaning::Reference(reference)) = self.0.line(line).as_deref().map(Line::meaning) {
            soon(self.0.app.open_reference(reference.name.to_string()));
        }
    }
}

/// The column of JavaScript at a byte.
fn units(text: &str, byte: usize) -> usize {
    text.get(..byte).unwrap_or(text).encode_utf16().count()
}

/// The byte at a column of JavaScript.
fn byte(text: &str, column: u32) -> usize {
    let mut units = 0;
    let before = text.chars().take_while(|letter| {
        units += letter.len_utf16();
        units <= column as usize
    });
    before.map(char::len_utf8).sum()
}
