use dioxus::html::input_data::MouseButton;
use dioxus::prelude::*;
use editor::{Button, Deed, EditDeed, Hand, Hint, Part, Press, Sight};
use viewport::{Area, Held};

use super::canvas::{Canvas, Doing};
use crate::app::App;
use crate::page;
use crate::popover::{Menu, Popover};

/// The canvas on the page, with everything that a pointer does on it.
#[component]
pub fn Scene() -> Element {
    let canvas = use_context::<Canvas>();
    let Canvas { mut room, mut pointer, mut pointer_id, mut button, app, .. } = canvas;
    // Nothing is under a pointer that has nowhere to be, and nobody could let go of what it holds.
    use_drop(move || {
        pointer.set(None);
        canvas.act(|hand, _| hand.cancel());
        canvas.aim(None);
    });
    rsx! {
        canvas {
            class: "scene",
            aria_label: "The part in 3D",
            tabindex: 0,
            onmounted: move |event| canvas.mount(&event),
            onresize: move |event| {
                if let Ok(size) = event.get_content_box_size() {
                    room.set(Area { width: size.width, height: size.height, ..Area::default() });
                }
            },
            onpointerdown: move |event| {
                page::capture(&event);
                app.dismiss();
                button.set(event.trigger_button().filter(|_| event.pointer_type() == "mouse"));
                canvas.act(|hand, sight| hand.press(sight, press_of(&event)));
            },
            onpointermove: move |event| {
                let at = place(&event);
                pointer.set(Some(at));
                pointer_id.set(event.pointer_id());
                if canvas.carry(at) {
                    return;
                }
                // Browsers only tell when the last of several buttons is let go.
                let pressed = *button.peek();
                if pressed.is_some_and(|pressed| !event.held_buttons().contains(pressed)) {
                    canvas.let_go(&event);
                }
                canvas.act(|hand, sight| hand.moved(sight, event.pointer_id(), at, held(event.modifiers())));
                // A finger hides what it is over, and only moves while it is pressed.
                canvas.aim((event.pointer_type() != "touch").then_some(at));
            },
            onpointerup: move |event| {
                canvas.put_down(true);
                canvas.let_go(&event);
            },
            onpointercancel: move |_| canvas.act(|hand, _| hand.cancel()),
            onpointerleave: move |_| {
                // What is carried comes back with the pointer.
                canvas.put_down(false);
                pointer.set(None);
                canvas.aim(None);
            },
            ondoubleclick: move |event| canvas.press_twice(&event),
            onmousedown: move |event| {
                // Browsers only call it a double click if it was the left button.
                if page::presses(&event) == 2 && event.trigger_button() == Some(MouseButton::Auxiliary) {
                    canvas.press_twice(&event);
                }
            },
            onwheel: move |event| {
                event.prevent_default();
                let (at, notches) = (event.element_coordinates(), page::notches(&event));
                // Two fingers on a touch pad arrive as a wheel with Control, which nobody holds then.
                let is_stretched = event.modifiers().ctrl() && !*canvas.holds_control.peek();
                canvas.act(|hand, sight| match is_stretched {
                    true => hand.stretch(sight, [at.x, at.y], (-notches).exp()),
                    false => hand.roll(sight, [at.x, at.y], notches),
                });
            },
            oncontextmenu: move |event| event.prevent_default(),
            onkeydown: move |event| {
                let is_menu = event.key() == Key::ContextMenu || event.key() == Key::F10 && event.modifiers() == Modifiers::SHIFT;
                if is_menu {
                    event.prevent_default();
                    event.stop_propagation();
                    canvas.open_menu();
                }
            },
        }
    }
}

impl Canvas {
    /// Lets the hand do something, and makes what comes of it happen.
    fn act(self, act: impl FnOnce(&mut Hand, &Sight<'_>) -> Vec<Deed>) {
        let mut hand = self.hand;
        let deeds = self.with_sight(|sight| act(&mut hand.write(), sight));
        let hand = hand.read();
        let now = Doing { is_busy: hand.is_busy(), band: hand.band(), motion: hand.motion() };
        drop(hand);
        let mut deed = self.deed;
        if *deed.peek() != now {
            deed.set(now);
        }
        deeds.into_iter().for_each(|deed| perform(self.app, deed));
    }

    fn press_twice(self, event: &MouseEvent) {
        let point = event.element_coordinates();
        self.act(|hand, sight| hand.press_twice(sight, [point.x, point.y]));
    }

    /// The hand lets go of what it began with this pointer.
    fn let_go(mut self, event: &PointerEvent) {
        self.button.set(None);
        self.act(|hand, sight| hand.release(sight, event.pointer_id(), held(event.modifiers())));
    }

    /// Shows what somebody carries from the left side in the view at a point of the canvas. Answers whether there is
    /// something.
    fn carry(self, at: [f64; 2]) -> bool {
        let mut app = self.app;
        let Some(name) = app.carried.peek().clone() else { return false };
        let under = app.viewing.peek().frame_at(*self.room.peek(), at);
        let Some((eye, frame)) = under else { return true };
        if app.viewing.peek().active != eye {
            // Another view may show another part.
            self.put_down(false);
            app.viewing.write().enter(eye).into_iter().for_each(|part| app.editor.write().show(part));
        }
        let place = frame.unproject(at[0] - frame.area.x, at[1] - frame.area.y);
        let place = app.viewing.peek().snap.place(place);
        if app.change(|editor| editor.carry(&name, place)).is_none() {
            app.carried.set(None);
        }
        true
    }

    /// Ends what [`Self::carry`] began.
    fn put_down(self, stays: bool) {
        let mut app = self.app;
        if app.carried.peek().is_some() {
            app.editor.write().put_down(stays);
        }
    }

    /// Shows what a press would select here.
    fn aim(self, at: Option<[f64; 2]>) {
        let hint = self.with_sight(|sight| {
            let aimed = at.and_then(|at| self.hand.read().aims_at(sight, at));
            let before = self.hint.peek().as_ref().map(|(eye, hint)| (*eye, hint.picked.clone()));
            (aimed != before).then(|| {
                let (eye, picked) = aimed?;
                Some((eye, Hint::new(sight.editor, sight.viewing.eyes.get(eye)?.part?, picked)))
            })
        });
        if let Some(now) = hint {
            let mut hint = self.hint;
            hint.set(now);
        }
    }

    fn with_sight<T>(&self, then: impl FnOnce(&Sight<'_>) -> T) -> T {
        let (editor, viewing) = (self.app.editor.peek(), self.app.viewing.peek());
        self.with_stages(|stages| then(&Sight { editor: &editor, viewing: &viewing, stages, room: *self.room.peek() }))
    }

    /// Opens the menu of the view that was used last, where the pointer is in it or else in its corner.
    fn open_menu(self) {
        let active = self.app.viewing.peek().active;
        let areas = self.app.viewing.peek().layout.areas(*self.room.peek());
        let Some((_, area)) = areas.into_iter().find(|(eye, _)| *eye == active) else { return };
        let [x, y] = self.pointer.peek().filter(|at| area.contains(at[0], at[1])).unwrap_or([area.x, area.y]);
        self.app.show_menu(Popover::over_views(Menu::View(active), x, y));
    }

    /// Lets keys act like the buttons of the mouse, for hands that can't press and move at once, and Escape give up what
    /// was begun with the views.
    pub fn hear_keys(self) {
        for (name, is_held) in [("keydown", true), ("keyup", false)] {
            page::hear(name, move |event: web_sys::KeyboardEvent| {
                if event.key() == "Control" {
                    let mut holds_control = self.holds_control;
                    holds_control.set(is_held);
                }
            });
        }
        page::hear("keydown", move |event: web_sys::KeyboardEvent| {
            let is_given_up = |hand: &mut Hand, _: &Sight<'_>| {
                let deeds = hand.give_up();
                deeds.is_some().then(|| event.prevent_default());
                deeds.unwrap_or_default()
            };
            if event.key() == "Escape" && self.hand.peek().is_pressed() {
                self.act(is_given_up);
            }
        });
        // A page that isn't used doesn't hear what is let go.
        page::hear("blur", move |_: web_sys::Event| {
            let mut holds_control = self.holds_control;
            holds_control.set(false);
            if self.hand.peek().is_pressed() {
                self.act(|hand, _| hand.cancel());
            }
        });
        let hear = move |event: web_sys::KeyboardEvent| {
            let Some((_, button)) = KEYS.into_iter().find(|(code, _)| *code == event.code()) else { return };
            let is_down = event.type_() == "keydown";
            let is_with_others = event.ctrl_key() || event.meta_key() || event.alt_key() || event.shift_key();
            if is_down && (event.repeat() || page::is_typing() || is_with_others) {
                return;
            }
            let (pointer, at) = (*self.pointer_id.read(), *self.pointer.peek());
            self.act(|hand, sight| match at {
                _ if !is_down => hand.release(sight, pointer, Held::default()),
                Some(at) => hand.press(sight, Press { pointer, at, button, held: Held::default() }),
                None => Vec::new(),
            });
        };
        page::hear("keydown", hear);
        page::hear("keyup", hear);
    }
}

/// Lets a deed of the hand happen. Only what it changes is told to have changed.
fn perform(mut app: App, deed: Deed) {
    match deed {
        Deed::View(deed) => deed.apply(&mut app.viewing.write()),
        Deed::Edit(deed) => {
            let selects = matches!(*deed, EditDeed::Select(..));
            app.change(|editor| deed.apply(editor, &app.viewing.peek()));
            let line = app.editor.peek().part().filter(|_| selects).and_then(Part::first_selected);
            if line.is_some() {
                app.viewing.write().writing.reveal = line;
            }
        }
        Deed::Fail(problem) => app.say(problem.to_string()),
        Deed::Menu(eye, [x, y]) => app.show_menu(Popover::over_views(Menu::View(eye), x, y)),
    }
}

/// The keys that act like the left, the middle and the right button at the place where the pointer is.
const KEYS: [(&str, Button); 3] = [("KeyK", Button::Left), ("KeyM", Button::Middle), ("KeyL", Button::Right)];

fn place(event: &PointerEvent) -> [f64; 2] {
    let point = event.element_coordinates();
    [point.x, point.y]
}

fn held(keys: Modifiers) -> Held {
    Held { shift: keys.shift(), control: keys.ctrl() || keys.meta(), alt: keys.alt() }
}

fn press_of(event: &PointerEvent) -> Press {
    let button = match event.trigger_button() {
        _ if event.pointer_type() == "touch" => Button::Finger,
        Some(MouseButton::Auxiliary) => Button::Middle,
        Some(MouseButton::Secondary) => Button::Right,
        _ => Button::Left,
    };
    Press { pointer: event.pointer_id(), at: place(event), button, held: held(event.modifiers()) }
}
