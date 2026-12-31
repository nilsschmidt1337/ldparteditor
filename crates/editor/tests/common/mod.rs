//! An editor with a part, driven like a page does it.
#![allow(clippy::unwrap_used, dead_code, reason = "a test may stop, and not every test needs everything")]

use decimal::Decimal;
use editor::{Button, Deed, Done, Editor, Hand, Press, Settings, Sight, Stages, Viewing};
use ldraw::{Document, FileKey, Layer, LineId, Point};
use mesh::Vector;
use tools::{Selection, keyed};
use viewport::{Area, Frame, Held};

pub struct Bench {
    pub editor: Editor,
    pub viewing: Viewing,
}

impl Bench {
    /// A part with this text, which is the only one that is open.
    pub fn new(text: &str) -> Self {
        let mut editor = Editor::new();
        editor.open("a.dat", None, Document::parse(text));
        let mut viewing = Viewing::default();
        viewing.follow(&editor);
        Self { editor, viewing }
    }

    /// Adds a file that the part can use.
    pub fn with_file(mut self, name: &str, text: &str) -> Self {
        self.editor.update_library(|library| library.insert(FileKey::new(Layer::Beside, name), Document::parse(text)));
        self
    }

    pub fn run(&mut self, id: &str) -> Done {
        self.editor.run(&mut self.viewing, id).unwrap()
    }

    /// Presses keys as they are in the settings, and says which command that was.
    pub fn press(&mut self, keys: &str) -> String {
        let command = Settings::default().command(keys, &self.editor).unwrap();
        self.run(command.id);
        command.id.to_owned()
    }

    pub fn is_on(&self, id: &str) -> Option<bool> {
        let command = editor::commands().find(|command| command.id == id).unwrap();
        command.is_on(&self.viewing)
    }

    pub fn line(&self, at: usize) -> LineId {
        self.editor.part().unwrap().document().line_at(at).unwrap().id()
    }

    /// Selects lines by their positions.
    pub fn select(&mut self, lines: &[usize]) {
        let selection = Selection::of_lines(lines.iter().map(|at| self.line(*at)));
        self.editor.select(selection).unwrap();
    }

    pub fn select_points(&mut self, points: &[Point]) {
        let points = keyed(points.iter().copied());
        self.editor.select(Selection { points, ..Selection::default() }).unwrap();
    }

    /// The part without the empty lines at its end.
    pub fn text(&self) -> String {
        self.editor.part().unwrap().document().text().replace("\r\n", "\n").trim_end().to_owned()
    }

    /// The positions of the selected lines.
    pub fn selected(&self) -> Vec<usize> {
        let part = self.editor.part().unwrap();
        let mut lines: Vec<_> = part.selection().lines.iter().filter_map(|id| part.document().position(*id)).collect();
        lines.sort_unstable();
        lines
    }
}

/// A point with whole numbers.
pub fn at(x: i32, y: i32, z: i32) -> Point {
    Vector([x, y, z].map(Decimal::from))
}

pub fn number(text: &str) -> Decimal {
    text.parse().unwrap()
}

/// A page with one large view of a [`Bench`], and a pointer in it.
pub struct Table {
    pub bench: Bench,
    pub stages: Stages,
    pub held: Held,
    pub room: Area,
    hand: Hand,
}

impl Table {
    pub fn new(bench: Bench) -> Self {
        let room = Area { width: 16_000.0, height: 16_000.0, ..Area::default() };
        Self { bench, stages: Stages::default(), held: Held::default(), room, hand: Hand::default() }
    }

    /// Lets the hand do something, and says whether that asked for the menu.
    pub fn act(&mut self, act: impl FnOnce(&mut Hand, &Sight<'_>, Held) -> Vec<Deed>) -> bool {
        let Self { bench: Bench { editor, viewing }, stages, hand, held, room } = self;
        stages.refresh(editor, viewing);
        let deeds = act(hand, &Sight { editor, viewing, stages, room: *room }, *held);
        let asks = deeds.iter().any(|deed| matches!(deed, Deed::Menu(..)));
        for deed in deeds {
            match deed {
                Deed::View(deed) => deed.apply(viewing),
                Deed::Edit(deed) => deed.apply(editor, viewing).unwrap(),
                _ => {}
            }
        }
        asks
    }

    /// The view.
    pub fn frame(&self) -> Frame {
        self.bench.viewing.frames(self.room)[0].1
    }

    /// Presses the usual button in one place and lets go in another, in units to the right and down from the origin
    /// of the part.
    pub fn drag(&mut self, from: [f64; 2], to: [f64; 2]) {
        let frame = self.frame();
        let Vector([x, y, _]) = frame.project(Vector::ZERO);
        let scale = frame.camera.scale;
        let [from, to] = [from, to].map(|[right, down]| [x + right * scale, y + down * scale]);
        self.act(|hand, sight, held| hand.press(sight, Press { pointer: 1, at: from, button: Button::Left, held }));
        self.act(|hand, sight, held| hand.moved(sight, 1, to, held));
        self.act(|hand, sight, held| hand.release(sight, 1, held));
    }

    pub fn click(&mut self, at: [f64; 2]) {
        self.drag(at, at);
    }
}
