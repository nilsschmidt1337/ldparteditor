//! Keeps the focus where somebody works. When what had it goes away, the browser leaves it nowhere, and the next Tab
//! begins at the top of the page. So whatever had it before gets it back, or else the place that it was in.

use std::cell::RefCell;
use std::rc::Rc;

use js_sys::{Array, Object, Reflect};
use wasm_bindgen::prelude::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Element as Node, FocusEvent, HtmlElement, MutationObserver, MutationObserverInit};

use crate::app::soon;
use crate::page::{self, focused, hear};

/// What lies over the page for a while, with a focus of its own.
const LAYERS: &str = "dialog, .popover";
/// Places that can stand for something that was in them.
const PLACES: &str = "[role=tablist], [role=toolbar], [role=group], .popover, dialog";

/// What had the focus last in the page itself, or in something that lies over it.
struct Used {
    layer: Option<Node>,
    element: HtmlElement,
    /// The places around it, the nearest first.
    places: Vec<HtmlElement>,
}

/// The page itself first, then what lies over it.
type Trail = Rc<RefCell<Vec<Used>>>;

/// Keeps the focus as long as the page is there.
pub fn keep() {
    let trail = Trail::default();
    let note = Rc::clone(&trail);
    hear("focusin", move |event: FocusEvent| {
        if let Some(element) = event.target().and_then(|target| target.dyn_into().ok()) {
            remember(&mut note.borrow_mut(), element);
        }
    });
    let left = Rc::clone(&trail);
    hear("focusout", move |event: FocusEvent| {
        if event.related_target().is_none() {
            let trail = Rc::clone(&left);
            // Only then it is known whether it went away or somebody pressed beside it.
            soon(async move { mend(&trail) });
        }
    });
    let changed = Closure::<dyn Fn()>::new(move || {
        let trail = Rc::clone(&trail);
        page::next_frame(move |_| mend(&trail));
    });
    let observer = MutationObserver::new(changed.into_js_value().unchecked_ref());
    let (Ok(observer), Some(page)) = (observer, page::find::<Node>("body")) else { return };
    let wanted = MutationObserverInit::new();
    wanted.set_child_list(true);
    wanted.set_subtree(true);
    wanted.set_attribute_filter(&Array::of1(&"disabled".into()));
    // It only fails for wishes that contradict each other.
    let _ = observer.observe_with_options(&page, &wanted);
}

fn remember(trail: &mut Vec<Used>, element: HtmlElement) {
    let layer = element.closest(LAYERS).ok().flatten();
    // What lay over the page before is gone, or lies below this no longer.
    let end = trail.iter().position(|used| used.layer == layer).unwrap_or(trail.len());
    trail.truncate(end);
    trail.retain(|used| used.layer.as_ref().is_none_or(|layer| layer.is_connected()));
    let around = |from: &Node| from.parent_element()?.closest(PLACES).ok()?;
    let places = std::iter::successors(around(&element), around).filter_map(|place| place.dyn_into().ok()).collect();
    trail.push(Used { layer, element, places });
}

/// Whether something can have the focus.
fn is_there(element: &HtmlElement) -> bool {
    let is_disabled = element.matches(":disabled").unwrap_or(false);
    element.is_connected() && !is_disabled && element.get_client_rects().length() > 0
}

/// Gives the focus back if what had it is gone.
fn mend(trail: &Trail) {
    let is_kept = focused().is_some_and(|now| now.tag_name() != "BODY" && !now.matches(":disabled").unwrap_or(false));
    if is_kept {
        return;
    }
    let mut used = trail.borrow_mut();
    let Some(last) = used.last_mut() else { return };
    if is_there(&last.element) {
        // Somebody wants the focus nowhere. In something that lies over the page, that is there.
        match last.layer.clone().and_then(|layer| layer.dyn_into().ok()) {
            Some(layer) => (last.element, last.places) = (layer, Vec::new()),
            None => used.clear(),
        }
        return;
    }
    let goal = std::iter::from_fn(|| used.pop()).find_map(|Used { element, places, .. }| {
        Some(element).filter(is_there).or_else(|| places.iter().find(|place| is_there(place)).map(heart))
    });
    // To focus something is heard at once.
    drop(used);
    if let Some(goal) = goal {
        let quietly = Object::new();
        // It only fails for things that are no objects.
        let _ = Reflect::set(&quietly, &"preventScroll".into(), &JsValue::TRUE);
        let _ = goal.focus_with_options(quietly.unchecked_ref());
    }
}

/// What stands for a place: the chosen one of several, or the place itself, which reads out its name.
fn heart(place: &HtmlElement) -> HtmlElement {
    if place.matches("[role=tablist]").unwrap_or(false)
        && let Some(chosen) = page::all(place, "[role=tab][aria-selected=true]").pop()
    {
        return chosen;
    }
    if !place.has_attribute("tabindex") {
        // Only so that it can have the focus. Tab doesn't stop there.
        place.set_tab_index(-1);
    }
    place.clone()
}
