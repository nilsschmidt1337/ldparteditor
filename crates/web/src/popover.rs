//! Menus that open beside a button.

use dioxus::prelude::*;

use crate::app::use_app;
use crate::controls::Icon;
use crate::page;
use crate::panels::{ColourMenu, OffersMenu};
use crate::views::{
    AddMenu, DisplayMenu, HandlesMenu, LayoutMenu, SelectMenu, SnapMenu, TonesMenu, UnitsMenu, ViewMenu,
};

/// A menu beside the button that opened it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Popover {
    /// What is in it.
    pub menu: Menu,
    /// The sides of what it belongs to, in pixels of the page: left, top, right, bottom.
    beside: [f64; 4],
}

/// What a [`Popover`] shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    /// How the views share the page.
    Layout,
    /// What the view that was used last shows.
    Display,
    /// What can be selected and how a selection grows.
    Select,
    /// Where the handles are and which way they point.
    Handles,
    /// What can be added.
    Add,
    /// How far the steps of a movement go.
    Snap,
    /// The colours of the views and the text.
    Tones,
    /// A length in every unit.
    Units,
    /// Everything about one view: where it looks from, and its place.
    View(usize),
    /// What can be put into this field of a tool.
    Offers(&'static str),
    /// The colours that this field of a tool can have.
    Colour(&'static str),
}

/// Below this width of the page a menu takes all of it.
const NARROW: f64 = 400.0;
/// How far a menu stays away from the sides of the page.
const GAP: f64 = 4.0;

impl Menu {
    /// What it is called, and how wide it is, in pixels as long as the letters have their usual size.
    const fn shape(self) -> (&'static str, f64) {
        match self {
            Self::Layout => ("Layout", 284.0),
            Self::Display => ("Display", 388.0),
            Self::Select => ("More ways to select", 284.0),
            Self::Handles => ("Place of the handles", 284.0),
            Self::Add => ("Add", 300.0),
            Self::Snap => ("Snap", 244.0),
            Self::Tones => ("Colours of the views and the text", 330.0),
            Self::Units => ("Unit converter", 200.0),
            Self::View(_) => ("View", 244.0),
            Self::Offers(_) => ("Take from", 244.0),
            Self::Colour(_) => ("Colour", 264.0),
        }
    }
}

impl Popover {
    fn at(menu: Menu, element: &web_sys::Element) -> Self {
        let sides = element.get_bounding_client_rect();
        Self { menu, beside: [sides.left(), sides.top(), sides.right(), sides.bottom()] }
    }

    /// Beside the button that was pressed.
    pub fn beside(menu: Menu, event: &MouseEvent) -> Option<Self> {
        Some(Self::at(menu, &page::around(page::target(event), "button")?))
    }

    /// Another menu in the same place.
    pub const fn then(self, menu: Menu) -> Self {
        Self { menu, ..self }
    }

    /// Beside the element that a selector finds.
    pub fn over(menu: Menu, selector: &str) -> Option<Self> {
        Some(Self::at(menu, &page::find(selector)?))
    }

    /// At a point of the views.
    pub fn over_views(menu: Menu, x: f64, y: f64) -> Option<Self> {
        let [left, top, ..] = Self::over(menu, ".views")?.beside;
        let (x, y) = (left + x, top + y);
        Some(Self { menu, beside: [x, y, x, y] })
    }

    /// On the side where there is more room, and never beyond the page.
    fn style(&self) -> Option<String> {
        let [page, height] = page::size()?;
        let [left, top, right, bottom] = self.beside;
        let room = page - 2.0 * GAP;
        let letters = page::rem() / 16.0;
        let width = if page < NARROW * letters { room } else { (self.menu.shape().1 * letters).min(room) };
        let left = if right > page * 0.6 && left > page * 0.4 { right - width } else { left };
        let left = left.clamp(GAP, page - GAP - width);
        let along = if top > height * 0.6 {
            format!("bottom: {}px; max-height: {}px", height - top + 10.0, top - 20.0)
        } else {
            format!("top: {}px; max-height: {}px", bottom + 6.0, height - bottom - 16.0)
        };
        Some(format!("left: {left}px; width: {width}px; {along}"))
    }
}

/// A button that opens a menu, or closes it again.
#[component]
pub fn MenuButton(
    menu: Menu,
    #[props(default)] icon: String,
    #[props(default)] text: String,
    /// Whether the text goes away when there is little room.
    #[props(default)]
    optional: bool,
    #[props(default)] on: bool,
    /// A picture of what is chosen.
    children: Element,
) -> Element {
    let app = use_app();
    let (name, _) = menu.shape();
    let is_open = app.overlays.read().menu() == Some(menu);
    rsx! {
        button {
            class: if on || is_open { "on" },
            r#type: "button",
            title: name,
            aria_label: name,
            aria_haspopup: "dialog",
            aria_expanded: is_open,
            onclick: move |event| {
                app.show_menu(Popover::beside(menu, &event).filter(|_| !is_open));
            },
            if !icon.is_empty() {
                Icon { name: icon }
            }
            {children}
            if !text.is_empty() {
                span { class: if optional { "optional" }, "{text}" }
            }
        }
    }
}

/// The menu that is open.
#[component]
pub fn OpenPopover(popover: Popover) -> Element {
    rsx! {
        div {
            // A new element, so that it is placed and focused again.
            key: "{popover:?}",
            class: "popover",
            style: popover.style(),
            role: "dialog",
            aria_label: popover.menu.shape().0,
            tabindex: -1,
            onmounted: move |event| async move { drop(event.set_focus(true).await) },
            match popover.menu {
                Menu::Layout => rsx! { LayoutMenu {} },
                Menu::Display => rsx! { DisplayMenu {} },
                Menu::Select => rsx! { SelectMenu {} },
                Menu::Handles => rsx! { HandlesMenu {} },
                Menu::Add => rsx! { AddMenu {} },
                Menu::Snap => rsx! { SnapMenu {} },
                Menu::Tones => rsx! { TonesMenu {} },
                Menu::Units => rsx! { UnitsMenu {} },
                Menu::View(eye) => rsx! { ViewMenu { eye } },
                Menu::Offers(field) => rsx! { OffersMenu { field } },
                Menu::Colour(field) => rsx! { ColourMenu { field } },
            }
        }
    }
}
