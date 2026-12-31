//! Adding edges, against the original program.
#![allow(clippy::unwrap_used, reason = "a test may stop")]

mod common;

use common::compare;

/// proves: GEA-100 GEA-101 GEA-102 GEA-103 GEA-104 GEA-105 GEA-106 GEA-107 GEA-108 DLG-033
#[test]
#[ignore = "needs oracle/setup"]
fn add_edges() {
    let choice = |of: &[&str], value: &str| of[value.parse::<usize>().unwrap()].to_owned();
    compare("add-edges", "edger2", 1e-9, |given| {
        let translate = |(name, value): (&String, &String)| match name.as_str() {
            "equalDistance" => ("precision", value.clone()),
            "af" => ("flat", value.clone()),
            "ac" => ("round", value.clone()),
            "ae" => ("sharp", value.clone()),
            "condlineOnQuads" => ("bent", value.clone()),
            "scope" => ("scope", choice(&["everything", "own", "selection"], value)),
            "extendedRange" => ("range", "180".into()),
            "unmatchedMode" => ("open", choice(&["include", "exclude", "only"], value)),
            _ => unreachable!("{name}"),
        };
        given.iter().map(translate).collect()
    });
}
