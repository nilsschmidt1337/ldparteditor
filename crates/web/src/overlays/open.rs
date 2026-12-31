//! What is open over the page, and how the program asks something.

use std::cell::Cell;
use std::fmt;
use std::rc::Rc;

use editor::{Command, Done, Screen};
use futures_channel::oneshot;

use crate::popover::{Menu, Popover};

/// What lies over the page, each over the one before. Keys and pointer only reach the last.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overlays(Vec<Overlay>);

impl Overlays {
    /// All of them, from the lowest.
    pub fn all(&self) -> &[Overlay] {
        &self.0
    }

    /// What can be used now.
    pub fn top(&self) -> Option<&Overlay> {
        self.0.last()
    }

    /// The menu beside a button that is open.
    pub fn menu(&self) -> Option<Menu> {
        self.top().and_then(Overlay::menu)
    }

    /// Whether the page itself can't be used.
    pub fn is_covering(&self) -> bool {
        self.0.iter().any(|overlay| overlay.menu().is_none())
    }

    /// Puts something in the place of the last, or takes that away.
    pub fn put(&mut self, overlay: Option<Overlay>) {
        self.0.pop();
        self.0.extend(overlay);
    }

    /// Asks for something before anything else goes on. What is open stays as it is below. Whoever asked the same before
    /// gets no answer any more.
    pub fn ask(&mut self, overlay: Overlay) {
        self.0.retain(|other| !other.asks_like(&overlay));
        self.0.push(overlay);
    }
}

/// What can lie over the page.
#[derive(Clone, Debug, PartialEq)]
pub enum Overlay {
    /// The search for commands.
    Search,
    /// A menu beside its button.
    Popover(Popover),
    /// What can be done with files.
    Menu,
    /// One of the screens that commands show.
    Screen(Screen),
    /// One setting, by its name.
    Setting(&'static str),
    /// A text of the library: its heading and its file.
    Text(&'static str, &'static str),
    /// Something that has to be answered first.
    Question(Question),
    /// The settings of a command that has to know something first.
    Form(Command, Reply<Done>),
}

impl Overlay {
    /// Whether both ask the user for the same.
    fn asks_like(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Question(a), Self::Question(b)) => (&a.title, &a.text) == (&b.title, &b.text),
            (Self::Form(a, _), Self::Form(b, _)) => a.id == b.id,
            _ => false,
        }
    }

    /// The menu beside a button that is open, if this is one.
    pub const fn menu(&self) -> Option<Menu> {
        match self {
            Self::Popover(popover) => Some(popover.menu),
            _ => None,
        }
    }
}

/// Something that only the user can decide.
#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    /// What it is about.
    pub title: String,
    /// What happens with each answer.
    pub text: String,
    /// The answers. The first one is what most people want.
    pub answers: Vec<&'static str>,
    /// Which of them it is.
    pub reply: Reply<usize>,
}

/// Where an answer goes. It can be given once; without one, whoever asked knows that nobody wants to answer.
#[derive(Clone)]
pub struct Reply<T>(Rc<Cell<Option<oneshot::Sender<T>>>>);

impl<T> fmt::Debug for Reply<T> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("Reply")
    }
}

impl<T> Reply<T> {
    /// Together with where the answer arrives.
    pub fn new() -> (Self, oneshot::Receiver<T>) {
        let (tell, told) = oneshot::channel();
        (Self(Rc::new(Cell::new(Some(tell)))), told)
    }

    pub fn give(&self, answer: T) {
        if let Some(tell) = self.0.take() {
            drop(tell.send(answer));
        }
    }
}

impl<T> PartialEq for Reply<T> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}
