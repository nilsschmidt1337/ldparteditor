//! What the mouse does with a view, compared with the original while the new controls are off.
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test may stop")]

mod common;

use common::{Bench, Table};
use editor::{Button, Press};
use ldraw::Point;
use mesh::Vector;
use viewport::{Area, Held, USUAL_SCALE, Viewpoint};

/// Where points of the part are on the screen. That says all about a view.
fn seen(table: &Table) -> Vec<f64> {
    let points = [[0.0; 3], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0], [0.0, 0.0, 10.0]];
    points.into_iter().flat_map(|point| table.frame().place(Vector(point))).collect()
}

/// A corner is `TWO_THIRDS_BACK_TOP_LEFT` in the original, and the first one has no more to its name.
fn side(name: &str) -> Viewpoint {
    let name = if name == "TWO_THIRDS" { "FRONT_TOP_LEFT" } else { name.trim_start_matches("TWO_THIRDS_") };
    let words = name.split('_').map(|word| word[..1].to_owned() + &word[1..].to_lowercase());
    serde_json::from_value(words.collect::<String>().into()).unwrap()
}

/// Does what `Steer.java` lets the original do, and says whether that asked for the menu.
fn does(table: &mut Table, words: &[&str]) -> bool {
    let numbers: Vec<f64> = words.iter().filter_map(|word| word.parse().ok()).collect();
    let has = |key| words.contains(&key);
    table.held = Held { shift: has("shift"), control: has("ctrl"), alt: has("alt") };
    let at = || [numbers[0], numbers[1]];
    let viewing = &mut table.bench.viewing;
    match words[0] {
        "view" => {}
        "side" => viewing.look_from(side(words[1])),
        "press" => {
            let button = if words[1] == "middle" { Button::Middle } else { Button::Right };
            return table.act(|hand, sight, held| hand.press(sight, Press { pointer: 1, at: at(), button, held }));
        }
        "move" => return table.act(|hand, sight, held| hand.moved(sight, 1, at(), held)),
        "release" => return table.act(|hand, sight, held| hand.release(sight, 1, held)),
        "twice" => return table.act(|hand, sight, _| hand.press_twice(sight, at())),
        "wheel" => {
            let middle = table.room.middle();
            table.act(|hand, sight, _| hand.roll(sight, middle, numbers[0]));
        }
        "snap" => viewing.snap.steps.iter_mut().for_each(|steps| steps.turn = words[1].parse().unwrap()),
        "begin" => {
            if viewing.adding.is_none() {
                table.bench.run("add-line");
            }
            table.bench.viewing.adding.as_mut().unwrap().points.push(Point::ZERO);
        }
        "swap" => viewing.mouse.swaps_buttons = true,
        "drop" => viewing.mouse.cancels_adding = true,
        "invert" => viewing.mouse.inverts_wheel = true,
        "lock" => viewing.eyes[0].is_locked = true,
        _ => panic!("nothing does {words:?}"),
    }
    false
}

/// proves: RND-044 RND-045 RND-046 RND-047 RND-048 RND-049 RND-051 GEA-190 RND-087
#[test]
#[ignore = "needs oracle/setup"]
fn the_mouse_does_with_a_view_what_it_does_in_the_original() {
    let job = oracle::jobs("steer").remove(0);
    let part = job.part();
    let mut table = Table::new(Bench::new(""));
    let mut different = Vec::new();
    let result = job.result();
    let mut results = result.lines();
    let steps = part.lines().filter_map(|line| line.text().strip_prefix("0 // "));
    for (at, step) in steps.enumerate() {
        let words: Vec<_> = step.split(' ').collect();
        if words[0] == "view" {
            table = Table::new(Bench::new(&part.text()));
            table.room = Area { width: words[1].parse().unwrap(), height: words[2].parse().unwrap(), ..table.room };
            table.bench.viewing.eyes[0].camera = Viewpoint::Front.camera(USUAL_SCALE);
        }
        let asks = does(&mut table, &words);
        let mut theirs = results.next().unwrap().split(' ');
        let there: Vec<f64> = theirs.by_ref().take(8).map(|word| word.parse().unwrap()).collect();
        let has_begun = table.bench.viewing.adding.as_ref().is_some_and(|adding| !adding.points.is_empty());
        let says = [(asks, "menu"), (has_begun, "begun")].into_iter().filter_map(|(is, word)| is.then_some(word));
        let (says, theirs): (Vec<_>, Vec<_>) = (says.collect(), theirs.collect());
        let here = seen(&table);
        // The original calculates with seven digits, and its errors add up.
        let most = there.iter().fold(0.0, |most: f64, place| most.max(place.abs()));
        let is_near = here.iter().zip(&there).all(|(here, there)| (here - there).abs() < 0.25 + most * 1e-5);
        if !is_near || says != theirs {
            different.push(format!("{at}: {step}: {here:.1?} {says:?} instead of {there:.1?} {theirs:?}"));
        }
    }
    assert!(results.next().is_none());
    assert_eq!(job.unexpected(different), [""; 0]);
}
