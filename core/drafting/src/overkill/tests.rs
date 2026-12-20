// SPDX-License-Identifier: MIT
//! Tests of Overkill (mitcad#4757): duplicates erased within the
//! tolerance and the properties heeded, collinear lines and arcs of one
//! circle combined as the options say, bound entities kept.

use std::f64::consts::PI;
use std::sync::Arc;

use super::*;

fn add(d: &mut Drafting, layer: Handle, kind: EntityKind) -> Handle {
    d.add(&SpaceId::Model, Common::on(layer), kind).unwrap()
}

fn line(start: P2, end: P2) -> EntityKind {
    EntityKind::Line(Line { start, end })
}

fn arc(start: f64, end: f64) -> EntityKind {
    EntityKind::Arc(ArcKind {
        center: [0.0, 0.0],
        radius: 10.0,
        start_angle: start,
        end_angle: end,
    })
}

fn all(d: &Drafting) -> Vec<Handle> {
    d.model.handles()
}

fn run(d: &mut Drafting, options: &OverkillOptions) -> Overkilled {
    let handles = all(d);
    overkill(d, &SpaceId::Model, &handles, options).unwrap()
}

fn line_of(d: &Drafting, h: Handle) -> Line {
    match &d.model.get(h).unwrap().kind {
        EntityKind::Line(l) => l.clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn duplicates_go_and_the_first_stays() {
    let mut d = Drafting::new();
    let zero = d.tables.current_layer;
    let other = Arc::make_mut(&mut d.tables)
        .add_layer(&mut d.seed, "Other")
        .unwrap();
    let first = add(&mut d, zero, line([0.0, 0.0], [10.0, 0.0]));
    let same = add(&mut d, zero, line([0.0, 0.0], [10.0, 0.0000001]));
    let reversed = add(&mut d, zero, line([10.0, 0.0], [0.0, 0.0]));
    let elsewhere = add(&mut d, other, line([0.0, 0.0], [10.0, 0.0]));
    let circle = add(
        &mut d,
        zero,
        EntityKind::Circle(Circle {
            center: [5.0, 5.0],
            radius: 2.0,
        }),
    );
    let circle_again = add(
        &mut d,
        zero,
        EntityKind::Circle(Circle {
            center: [5.0, 5.0],
            radius: 2.0,
        }),
    );
    let bigger = add(
        &mut d,
        zero,
        EntityKind::Circle(Circle {
            center: [5.0, 5.0],
            radius: 2.5,
        }),
    );
    let done = run(&mut d, &OverkillOptions::default());
    let mut duplicates = done.duplicates.clone();
    duplicates.sort();
    assert_eq!(duplicates, vec![same, reversed, circle_again]);
    assert!(d.model.contains(first) && d.model.contains(circle) && d.model.contains(bigger));
    assert!(
        d.model.contains(elsewhere),
        "another layer: not a duplicate"
    );
    assert_eq!(done.report().number("erased"), Some(3.0));
    assert_eq!(done.note(), "Erased 3 duplicates.");

    // Ignoring the layer, the line on the other layer is one too.
    let ignore = OverkillOptions {
        ignore: BTreeSet::from([Ignore::Layer]),
        ..OverkillOptions::default()
    };
    let done = run(&mut d, &ignore);
    assert_eq!(done.duplicates, vec![elsewhere]);
}

#[test]
fn a_bound_entity_stays_of_two_duplicates() {
    let mut d = Drafting::new();
    let zero = d.tables.current_layer;
    let first = add(&mut d, zero, line([0.0, 0.0], [10.0, 0.0]));
    let bound_one = add(&mut d, zero, line([0.0, 0.0], [10.0, 0.0]));
    d.model
        .modify(bound_one, |e| e.common.attached.reactors.push(Handle(0x99)));
    let done = run(&mut d, &OverkillOptions::default());
    assert_eq!(done.duplicates, vec![first]);
    assert!(d.model.contains(bound_one));
}

#[test]
fn collinear_lines_are_combined_as_the_options_say() {
    let mut d = Drafting::new();
    let zero = d.tables.current_layer;
    let long = add(&mut d, zero, line([0.0, 0.0], [10.0, 0.0]));
    let inside = add(&mut d, zero, line([2.0, 0.0], [5.0, 0.0]));
    let overlapping = add(&mut d, zero, line([8.0, 0.0], [14.0, 0.0]));
    let meeting = add(&mut d, zero, line([14.0, 0.0], [20.0, 0.0]));
    let parallel = add(&mut d, zero, line([0.0, 1.0], [10.0, 1.0]));

    // Neither overlaps nor meeting ends: only the line within goes.
    let mut d1 = d.clone();
    let strict = OverkillOptions {
        overlaps: false,
        ..OverkillOptions::default()
    };
    let done = run(&mut d1, &strict);
    assert_eq!(done.combined, vec![inside]);
    assert!(done.changed.is_empty());
    assert_eq!(
        line_of(&d1, long),
        Line {
            start: [0.0, 0.0],
            end: [10.0, 0.0]
        }
    );

    // Overlaps: the overlapping one too, the longest grown over it.
    let mut d2 = d.clone();
    let done = run(&mut d2, &OverkillOptions::default());
    let mut combined = done.combined.clone();
    combined.sort();
    assert_eq!(combined, vec![inside, overlapping]);
    assert_eq!(done.changed, vec![long]);
    assert_eq!(
        line_of(&d2, long),
        Line {
            start: [0.0, 0.0],
            end: [14.0, 0.0]
        }
    );
    assert!(d2.model.contains(meeting) && d2.model.contains(parallel));
    assert_eq!(done.note(), "Combined 2 overlapping entities.");

    // End to end as well: one line from 0 to 20.
    let mut d3 = d.clone();
    let joined = OverkillOptions {
        end_to_end: true,
        ..OverkillOptions::default()
    };
    let done = run(&mut d3, &joined);
    assert_eq!(done.combined.len(), 3);
    assert_eq!(
        line_of(&d3, long),
        Line {
            start: [0.0, 0.0],
            end: [20.0, 0.0]
        }
    );
    assert!(d3.model.contains(parallel));
}

#[test]
fn arcs_of_one_circle_are_combined_and_close_into_a_circle() {
    let mut d = Drafting::new();
    let zero = d.tables.current_layer;
    let quarter = add(&mut d, zero, arc(0.0, PI / 2.0));
    let half = add(&mut d, zero, arc(0.25, PI));
    let mut d1 = d.clone();
    let done = run(&mut d1, &OverkillOptions::default());
    assert_eq!(done.combined, vec![quarter]);
    assert_eq!(done.changed, vec![half]);
    match &d1.model.get(half).unwrap().kind {
        EntityKind::Arc(a) => {
            assert!(a.start_angle.abs() < 1e-12);
            assert!((a.end_angle - PI).abs() < 1e-12);
        }
        other => panic!("{other:?}"),
    }

    // The other half closes the circle.
    let rest = add(&mut d, zero, arc(PI - 0.1, 0.1));
    let done = run(&mut d, &OverkillOptions::default());
    assert_eq!(done.combined.len(), 2);
    let kept = done.changed[0];
    assert!(matches!(
        d.model.get(kept).unwrap().kind,
        EntityKind::Circle(_)
    ));
    assert_eq!(d.model.len(), 1);
    assert!(d.model.contains(rest) || d.model.contains(half) || d.model.contains(quarter));

    // An arc under a circle goes.
    let mut d = Drafting::new();
    let zero = d.tables.current_layer;
    add(
        &mut d,
        zero,
        EntityKind::Circle(Circle {
            center: [0.0, 0.0],
            radius: 10.0,
        }),
    );
    let under = add(&mut d, zero, arc(1.0, 2.0));
    let done = run(&mut d, &OverkillOptions::default());
    assert_eq!(done.combined, vec![under]);
    assert!(done.changed.is_empty());
}

#[test]
fn a_negative_tolerance_is_refused() {
    let mut d = Drafting::new();
    let options = OverkillOptions {
        tolerance: -1.0,
        ..OverkillOptions::default()
    };
    assert!(overkill(&mut d, &SpaceId::Model, &[], &options).is_err());
}
