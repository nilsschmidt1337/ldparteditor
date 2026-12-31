//! The copy of everything that isn't saved, and saving by itself.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use dioxus::prelude::*;
use editor::{Home, Part, PartId, Safety, Unsaved};
use ldraw::{Document, Layer};
use store::StoreError;

use crate::app::{App, soon};
use crate::device;
use crate::folder::Folder;
use crate::page::{self, hear};

/// Where the browser's own storage has the copies, in a folder for each window.
const PLACE: &str = "safety";
const MINUTE: f64 = 60_000.0;

/// Writes copies whenever something has changed. While it writes, further changes gather.
#[derive(Default)]
pub struct Keeper {
    /// Nothing until it is ready, and while it writes.
    safety: Option<(Safety, Folder)>,
    /// Whether something has changed since it wrote.
    is_behind: bool,
    /// Copies of earlier windows whose parts are open again, so they go as soon as there are new ones.
    taken: Vec<String>,
    /// Since when something isn't saved that could be, or since saving by itself was tried the last time.
    since: Option<f64>,
    /// When it is looked again whether something has to be saved.
    alarm: Option<f64>,
}

/// The keeper of this window.
pub type Shared = Rc<RefCell<Keeper>>;

/// The name that a window holds as long as it lives, so that others leave its copies alone.
pub fn lock(session: &str) -> String {
    format!("session {session}")
}

/// A name that no other window has.
pub fn new_session() -> String {
    format!("{:.0}-{:.0}", js_sys::Date::now(), js_sys::Math::random() * 1e9)
}

/// Keeps copies of every change, and saves by itself if the user wants that. When the user turns to something else, it
/// also looks what other programs did.
pub fn use_safety(app: App) {
    let keeper = use_hook(|| {
        let keeper = app.keeper.peek().clone();
        for (event, rereads) in [("focus", false), ("fileschanged", true)] {
            hear(event, move |_: web_sys::Event| soon(app.synchronise(rereads)));
        }
        if !app.is_second {
            soon(begin(app, Rc::clone(&keeper)));
            listen(app, &keeper);
        }
        keeper
    });
    use_effect(move || {
        if app.is_second {
            return;
        }
        // Whatever changes in them may be a reason.
        let _ = (app.editor.read(), app.settings.read());
        keeper.borrow_mut().is_behind = true;
        keep(app, &keeper);
        save_in_time(app, &keeper);
    });
}

/// Saves once something isn't saved for as long as the settings say, and comes back when that may be so.
fn save_in_time(app: App, keeper: &Shared) {
    let (now, minutes) = (js_sys::Date::now(), f64::from(app.settings.peek().autosave));
    let mut kept = keeper.borrow_mut();
    kept.since = alone(app).first().map(|_| kept.since.unwrap_or(now));
    let Some(since) = kept.since.filter(|_| minutes > 0.0) else { return };
    let mut due = since + minutes * MINUTE;
    if due <= now {
        // Whoever doesn't want to answer now is asked again only after the same time.
        (kept.since, due) = (Some(now), now + minutes * MINUTE);
        autosave(app);
    }
    if kept.alarm.is_none_or(|alarm| alarm > due) {
        kept.alarm = Some(due);
        let keeper = Rc::clone(keeper);
        page::later(due - now, move || {
            // Otherwise there is an earlier one.
            if keeper.borrow().alarm == Some(due) {
                keeper.borrow_mut().alarm = None;
                save_in_time(app, &keeper);
            }
        });
    }
}

async fn begin(app: App, keeper: Shared) {
    let session = app.session.peek().clone();
    // Without locks two windows could offer each other's parts, but nothing gets lost.
    let _ = device::hold(&lock(&session)).await;
    match Folder::own(PLACE).await {
        Ok(folder) => keeper.borrow_mut().safety = Some((Safety::new(session), folder)),
        Err(error) => return app.fail(format!("Changes that aren't saved are lost when the page closes: {error}")),
    }
    keep(app, &keeper);
}

fn keep(app: App, keeper: &Shared) {
    if !keeper.borrow().is_behind {
        return;
    }
    let Some((mut safety, folder)) = keeper.borrow_mut().safety.take() else { return };
    let keeper = Rc::clone(keeper);
    soon(async move {
        while std::mem::take(&mut keeper.borrow_mut().is_behind) {
            let unsaved = app.editor.peek().unsaved();
            if let Err(error) = safety.keep(&unsaved, &folder).await {
                app.fail(format!("There is no copy of what isn't saved: {error}"));
                keeper.borrow_mut().is_behind = true;
                break;
            }
            let taken = std::mem::take(&mut keeper.borrow_mut().taken);
            for copy in taken {
                // What stays is offered again.
                let _ = Safety::discard(&folder, &copy).await;
            }
        }
        keeper.borrow_mut().safety = Some((safety, folder));
    });
}

/// Saves every part that needs no answer for that, as "Save everything" does.
fn autosave(app: App) {
    if app.review.peek().is_some() || app.overlays.peek().top().is_some() {
        return;
    }
    let parts = alone(app);
    if !parts.is_empty() {
        soon(app.write_parts(parts));
    }
}

/// The parts that have something to save and need no answer for that.
fn alone(app: App) -> Vec<PartId> {
    app.editor.peek().changed().filter(|part| app.saves_alone(part)).map(Part::id).collect()
}

/// Hears when the user turns to something else or leaves.
fn listen(app: App, keeper: &Shared) {
    hear("blur", move |_: web_sys::Event| {
        if app.settings.peek().autosave > 0 {
            autosave(app);
        }
    });
    let keeper = Rc::clone(keeper);
    // A copy that isn't written yet, or can't be, is the only thing that gets lost.
    hear("beforeunload", move |event: web_sys::Event| {
        let is_safe = keeper.borrow().safety.is_some() && !keeper.borrow().is_behind;
        if !is_safe && !app.editor.peek().unsaved().is_empty() {
            event.prevent_default();
        }
    });
}

/// Offers what earlier windows left behind.
pub async fn offer(app: App) {
    let Ok(folder) = Folder::own(PLACE).await else { return };
    app.report_as("What wasn't saved the last time can't be read", offer_from(app, &folder).await);
}

async fn offer_from(app: App, folder: &Folder) -> Result<(), StoreError> {
    let held = device::held().await.unwrap_or_default();
    let current = app.editor.peek().project.clone();
    // Those of the project that is open come first.
    let mut projects: BTreeMap<(bool, String), Vec<(String, Unsaved)>> = BTreeMap::new();
    for (copy, part) in Safety::rescue(folder, |session| held.contains(&lock(session))).await? {
        let is_elsewhere =
            part.as_ref().is_some_and(|part| part.home().layer == Layer::Project && part.project != current);
        match part {
            // It may have been saved right before the end.
            Some(part) if is_elsewhere || read(app, part.home()).await.as_ref() != Some(&part.document) => {
                let project = if is_elsewhere { part.project.clone() } else { current.clone() };
                projects.entry((is_elsewhere, project)).or_default().push((copy, part));
            }
            _ => Safety::discard(folder, &copy).await?,
        }
    }
    for ((is_elsewhere, project), parts) in projects {
        let mut names: Vec<String> = parts.iter().map(|(_, part)| part.home().label()).collect();
        let count = names.len();
        names.sort_unstable();
        names.dedup();
        let versions =
            if names.len() < count { " Some are different versions of one part; each opens alone." } else { "" };
        let place = if is_elsewhere { format!(" in the project {project}") } else { String::new() };
        let text = format!("Changes to {}{place} are still here.{versions}", names.join(", "));
        match app.ask("Not saved the last time", text, &["Bring them back", "Throw them away"]).await {
            Some(0) => {
                if is_elsewhere {
                    app.switch_project(project.clone()).await;
                }
                for (copy, part) in parts {
                    if app.editor.peek().project == project && bring_back(app, part) {
                        app.keeper.peek().borrow_mut().taken.push(copy);
                    }
                }
            }
            Some(_) => {
                for (copy, _) in parts {
                    Safety::discard(folder, &copy).await?;
                }
            }
            // They are offered again the next time.
            None => {}
        }
    }
    let keeper = app.keeper.peek().clone();
    keeper.borrow_mut().is_behind = true;
    keep(app, &keeper);
    Ok(())
}

/// What the file of a part says now.
async fn read(app: App, home: &Home) -> Option<Document> {
    let shelves = app.shelves.peek().clone();
    Some(Document::read(&shelves.read(&home.key()).await.ok()?))
}

/// Goes on with a part. Says whether that is possible.
fn bring_back(app: App, part: Unsaved) -> bool {
    let name = part.home().label();
    let Some(id) = app.change(|editor| editor.bring_back(part)) else { return false };
    if let Some(now) = app.editor.peek().get(id).map(|part| part.home().label()).filter(|now| *now != name) {
        app.say(format!("The other version of {name} is {now}"));
    }
    true
}
