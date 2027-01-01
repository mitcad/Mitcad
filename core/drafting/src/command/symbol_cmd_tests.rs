// SPDX-License-Identifier: MIT
//! Tests of Add Symbol on the command line (mitcad#6225).

use std::f64::consts::{FRAC_PI_2, PI};

use super::*;
use crate::command::{CommandLine, Ending, Input, Registry, Response};
use crate::entity::EntityKind;
use crate::symbols::{SymbolPlaces, named, standard};

fn line() -> CommandLine {
    let mut line = CommandLine::new(Registry::standard());
    let libraries = vec![(SymbolLibrary::Mitcad, standard::symbols())];
    line.set_symbols(Some(SymbolSource::new(
        move |text| {
            named(&libraries, text)
                .map(|(l, s)| (l, s.clone()))
                .ok_or_else(|| NO_SYMBOL.to_string())
        },
        SymbolPlaces::default(),
    )));
    line
}

fn give(line: &mut CommandLine, d: &mut Drafting, text: &str) -> Response {
    let input = Input::Text {
        text: text.to_string(),
        cursor: None,
    };
    line.input(d, &SpaceId::Model, input)
}

fn references(d: &Drafting) -> Vec<(P2, f64, Vec<String>)> {
    d.model
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Insert(i) => Some((
                i.at,
                i.rotation,
                i.attributes.iter().map(|a| a.text.clone()).collect(),
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn a_symbol_is_turned_placed_and_ready_again_until_enter() {
    let mut d = Drafting::new();
    let mut cl = line();
    let refused = {
        give(&mut cl, &mut d, "sy");
        give(&mut cl, &mut d, "no such symbol")
    };
    assert_eq!(refused.message.as_deref(), Some(NO_SYMBOL));
    let r = give(&mut cl, &mut d, "mitcad:Fuse");
    assert!(r.message.is_none(), "{:?}", r.message);
    assert_eq!(r.prompt.unwrap().ask, Ask::Point);

    // The pointer shows it before the click, with its tag's default.
    let shown = cl.preview_at(&d, &SpaceId::Model, [5.0, 5.0], None);
    assert_eq!((shown.added.len(), d.model.len()), (1, 0));

    // Turned by the option, placed at typed coordinates, its tag asked.
    cl.input(
        &mut d,
        &SpaceId::Model,
        Input::Option {
            id: "turn".to_string(),
        },
    );
    let r = give(&mut cl, &mut d, "10,20");
    let prompt = r.prompt.unwrap();
    assert_eq!(
        (prompt.prompt.as_str(), prompt.default.as_deref()),
        ("Tag", Some("F1"))
    );
    give(&mut cl, &mut d, "F7");
    // The next is ready, an angle typed turns it; Enter takes the default.
    give(&mut cl, &mut d, "180");
    let r = cl.input(&mut d, &SpaceId::Model, Input::Point { at: [30.0, 0.0] });
    assert_eq!(r.command.as_deref(), Some("symbol"));
    cl.input(&mut d, &SpaceId::Model, Input::Enter);
    let r = cl.input(&mut d, &SpaceId::Model, Input::Enter);
    assert_eq!(r.ended, Some(Ending::Finished));
    // One undo step for the whole command.
    assert!(r.before.is_some_and(|b| b.model.is_empty()));
    let placed = references(&d);
    assert_eq!(placed.len(), 2);
    assert_eq!(placed[0].0, [10.0, 20.0]);
    assert!((placed[0].1 - FRAC_PI_2).abs() < 1e-12);
    assert_eq!(placed[0].2, ["F7"]);
    assert!((placed[1].1 - PI).abs() < 1e-12);
    assert_eq!(placed[1].2, ["F1"]);
    // One block of the drawing for both.
    assert_eq!(
        d.tables.blocks.iter().filter(|b| b.name == "Fuse").count(),
        1
    );
}

#[test]
fn a_symbol_without_a_tag_is_placed_by_each_click_and_back_takes_the_last() {
    let mut d = Drafting::new();
    let mut cl = line();
    give(&mut cl, &mut d, "symbol");
    give(&mut cl, &mut d, "Earth");
    for x in [0.0, 10.0, 20.0] {
        cl.input(&mut d, &SpaceId::Model, Input::Point { at: [x, 0.0] });
    }
    assert_eq!(references(&d).len(), 3);
    cl.input(&mut d, &SpaceId::Model, Input::Back);
    assert_eq!(references(&d).len(), 2);
    cl.input(&mut d, &SpaceId::Model, Input::Cancel);
    assert_eq!(references(&d).len(), 2);
}
