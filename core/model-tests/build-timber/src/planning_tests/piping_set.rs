// SPDX-License-Identifier: MIT
//! The bolts of a flange set (`piping_set.rs`).

use mitcad_model::LibraryPart;
use mitcad_model::fasteners::{Fastener, FastenerKind, FastenerRow};
use mitcad_model::library::InstalledLibrary;
use mitcad_model_build::internal::{screw_for, thread_for};

/// The threads and lengths of a component's rows.
type Rows<'a> = &'a [(&'a str, &'a str)];

/// A library of components, each a kind and its rows.
fn library(components: &[(FastenerKind, Rows)]) -> InstalledLibrary {
    let component = |(at, (kind, rows)): (usize, &(FastenerKind, Rows))| {
        let rows = rows.iter().map(|(thread, length)| FastenerRow {
            row: format!("{thread} {length}").trim().to_owned(),
            thread: (*thread).to_owned(),
            length: (!length.is_empty()).then(|| (*length).to_owned()),
        });
        mitcad_model::library::InstalledComponent {
            id: format!("part-{at}"),
            fastener: Some(Fastener {
                kind: *kind,
                rows: rows.collect(),
            }),
            ..Default::default()
        }
    };
    InstalledLibrary {
        id: "bolts".into(),
        components: components.iter().enumerate().map(component).collect(),
        ..Default::default()
    }
}

#[test]
fn the_shortest_screw_that_is_long_enough_is_taken() {
    let libraries = [library(&[
        (
            FastenerKind::Screw,
            &[
                ("M16", "50"),
                ("M16", "70"),
                ("M16", "60"),
                ("M16x1.5", "55"),
                ("M12", "60"),
                ("1 1/8-7 UNC", "6 in"),
                ("1 1/8-8 UN", "5 in"),
            ],
        ),
        (
            FastenerKind::Nut,
            &[("M12", ""), ("M16", ""), ("1 1/8-8 UN", "")],
        ),
    ])];
    let thread = thread_for(&libraries, "M16").unwrap();
    let config = |found: Result<LibraryPart, bool>| found.map(|p| p.config.unwrap());
    assert_eq!(
        config(screw_for(&libraries, &thread, 54.8)),
        Ok("M16 60".into())
    );
    assert_eq!(config(screw_for(&libraries, &thread, 71.0)), Err(true));
    let large = thread_for(&libraries, "M20").unwrap();
    assert_eq!(config(screw_for(&libraries, &large, 10.0)), Err(false));
    // An inch size without its threads per inch: the thread the
    // libraries have a screw and a nut of.
    let inch = thread_for(&libraries, "1 1/8").unwrap();
    assert_eq!(
        config(screw_for(&libraries, &inch, 100.0)),
        Ok("1 1/8-8 UN 5 in".into())
    );
}
