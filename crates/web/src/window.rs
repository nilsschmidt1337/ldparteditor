//! A second window with the same parts. The first one keeps the files and the past, see [`Mirror`].

use std::cell::RefCell;
use std::rc::Rc;

use dioxus::prelude::*;
use editor::{Command, Errand, Mirror, PartId, Request, Word};
use tools::Setup;
use wasm_bindgen::prelude::*;
use web_sys::{BroadcastChannel, MessageEvent};

use crate::app::{App, soon};
use crate::overlays::Overlay;
use crate::{device, page, safety};

/// What the address of a second window says before the name of the first one.
const WITH: &str = "with";

/// The way to the other window.
pub struct Link {
    channel: BroadcastChannel,
    mirror: Mirror,
    /// Whether the other window waits for an answer to what it asked for.
    is_asked: bool,
}

/// Nothing while there is only one window.
pub type Shared = Rc<RefCell<Option<Link>>>;

/// The name of the first window, if this is a second one.
pub fn first() -> Option<String> {
    page::addressed(WITH)
}

/// Opens the second window, or shows it if it is there.
pub async fn open(app: App) {
    if app.is_second {
        return app.say("This is the second window");
    }
    let session = app.session.peek().clone();
    let link = app.link.peek().clone();
    if link.borrow().is_none() {
        begin(app, Mirror::first());
    }
    let address = format!("?{WITH}={session}");
    if !device::open_window(&address, &session).await {
        app.fail("The browser doesn't allow a second window. Let it open windows for this page");
    }
}

/// Begins to listen to the other window.
fn begin(app: App, mirror: Mirror) {
    let channel = BroadcastChannel::new(&app.session.peek()).map_err(device::Failed::from);
    let Some(channel) = app.report(channel) else { return };
    let heard = Closure::<dyn Fn(MessageEvent)>::new(move |event: MessageEvent| {
        let message = event.data();
        match message.as_string() {
            Some(word) => match serde_json::from_str(&word) {
                Ok(word) => hear(app, word),
                Err(error) => tracing::warn!(%error, "a message of the other window makes no sense"),
            },
            // Files can't be text.
            None => soon(async move { app.open_given(&message).await }),
        }
    });
    channel.set_onmessage(Some(heard.into_js_value().unchecked_ref()));
    *app.link.peek().borrow_mut() = Some(Link { channel, mirror, is_asked: false });
}

impl Link {
    fn say(&self, word: &Word) {
        let sent = serde_json::to_string(word).map(|word| self.channel.post_message(&word.into()));
        if !matches!(sent, Ok(Ok(()))) {
            tracing::warn!("the other window can't be told");
        }
    }
}

/// Keeps both windows the same as long as they are there.
pub fn use_link(app: App) {
    use_hook(|| {
        if app.is_second {
            begin(app, Mirror::second());
            say(app, &Word::Hello);
            soon(leave(app));
        }
    });
    use_effect(move || {
        // Every change is told.
        let _ = app.editor.read();
        tell(app);
    });
    use_effect(move || {
        let message = app.message.read().as_ref().map(|message| message.text.clone());
        let question = match app.overlays.read().top() {
            Some(Overlay::Question(question)) => Some(question.title.clone()),
            Some(Overlay::Form(command, _)) => Some(command.title.to_owned()),
            _ => None,
        };
        let question = question.map(|title| format!("Go on in the first window: {title}"));
        let link = app.link.peek().clone();
        if let (Some(text), Some(link)) = (question.or(message), &mut *link.borrow_mut())
            && std::mem::take(&mut link.is_asked)
        {
            link.say(&Word::Say(text));
        }
    });
}

/// A second window means nothing without the first one.
async fn leave(app: App) {
    let lock = safety::lock(&app.session.peek());
    if device::hold(&lock).await.is_ok()
        && let Some(window) = web_sys::window()
    {
        // The browser closes only windows that a page has opened. Any other one goes on alone.
        let _ = window.close();
        let _ = window.location().replace("./");
    }
}

fn say(app: App, word: &Word) {
    if let Some(link) = &*app.link.peek().borrow() {
        link.say(word);
    }
}

fn tell(app: App) {
    let link = app.link.peek().clone();
    if let Some(link) = &mut *link.borrow_mut() {
        let words = link.mirror.tell(&app.editor.peek());
        words.iter().for_each(|word| link.say(word));
    }
}

fn hear(mut app: App, word: Word) {
    tell(app);
    let is_parts = matches!(word, Word::Parts { .. });
    let before = app.editor.peek().project.clone();
    let link = app.link.peek().clone();
    let left = match &mut *link.borrow_mut() {
        Some(link) => link.mirror.hear(&mut app.editor.write(), word),
        None => None,
    };
    match left {
        Some(Word::Please(errand)) => {
            if let Some(link) = &mut *link.borrow_mut() {
                link.is_asked = true;
            }
            soon(run(app, errand));
        }
        Some(Word::Say(text)) => app.say(text),
        _ if is_parts => soon(async move {
            let project = app.editor.peek().project.clone();
            if project == before {
                // There may be a file that wasn't there before.
                app.synchronise(false).await;
            } else {
                app.use_project(&project).await;
            }
        }),
        _ => {}
    }
}

/// Does what the second window asks for.
async fn run(app: App, errand: Errand) {
    match errand {
        Errand::Command(part, id, setup) => {
            let Some(command) = app.told(Command::named(&id)) else { return };
            let before = app.editor.peek().current();
            show(app, part);
            let Some(done) = app.told(app.run_with(command, &setup)) else { return };
            let is_same = app.editor.peek().current() == part;
            // Here the user still looks at another part, unless there is something to answer.
            if is_same && !matches!(done.request, Some(Request::Ask(_))) {
                show(app, before);
            }
            app.finish(done).await;
        }
        Errand::Open(file) => app.open_file(file).await,
        Errand::OpenAgain(project, home) => app.open_again(project, home).await,
        Errand::Project(name) => app.switch_project(name).await,
        Errand::Close(part) => drop(app.close(part).await),
    }
}

fn show(mut app: App, part: Option<PartId>) {
    if let Some(part) = part.filter(|part| app.editor.peek().current() != Some(*part)) {
        app.editor.write().show(part);
    }
}

/// Lets the first window do something, if this is the second one.
pub fn asks(app: App, errand: impl FnOnce() -> Errand) -> bool {
    if app.is_second {
        tell(app);
        say(app, &Word::Please(errand()));
    }
    app.is_second
}

/// The same for a command that only the first window can do, once everything it has to know is there.
pub fn asks_with(app: App, command: Command, setup: &Setup) -> bool {
    command.needs_first_window()
        && asks(app, || Errand::Command(app.editor.peek().current(), command.id.to_owned(), setup.clone()))
}

/// The same for a command that may have to ask something. The user answers that here.
pub fn asks_for(app: App, command: Command) -> bool {
    command.fields().is_empty() && asks_with(app, command, &Setup::new())
}

/// The same for files that somebody chose.
pub fn gives(app: App, files: &JsValue) -> bool {
    if let Some(link) = app.link.peek().borrow().as_ref().filter(|_| app.is_second) {
        // A list is told apart from words by not being a text.
        return link.channel.post_message(files).is_ok();
    }
    false
}
