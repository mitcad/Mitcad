// SPDX-License-Identifier: MIT
//! Where the ribs are (`docs/wings.md`, "Ribs").

use mitcad_sketch::airfoil::TrailingEdge;
use mitcad_wing::layout::{Half, Layout, layout, seat};
use mitcad_wing::{
    Along, Boundary, Distribution, ExtraRib, Given, Orientation, RibGroup, RibKey, RibRef,
    RibShape, Wing,
};

use crate::support::{group, near, prism, shape, two_panels, wing, wing_spec};

/// 0012 on a chord of 300 mm all along.
fn prism_of(span: f64) -> Wing {
    wing(
        "0012",
        TrailingEdge::Standard,
        300.0,
        &[[span, 0.0, 0.0, 300.0]],
    )
}

const PAIR: Half = Half {
    mirrored: false,
    paired: true,
};

fn places(wing: &Wing, group: RibGroup) -> Layout {
    layout(wing, &[], Half::default(), &[group]).unwrap()
}

fn stations(layout: &Layout) -> Vec<f64> {
    layout.ribs.iter().map(|r| r.station).collect()
}

fn keys(layout: &Layout) -> Vec<String> {
    layout.ribs.iter().map(|r| r.key.to_string()).collect()
}

fn key(text: &str) -> RibKey {
    text.parse().unwrap()
}

/// A rib named without its place.
fn as_it_reads(text: &str) -> RibRef {
    RibRef {
        key: key(text),
        given: Given::Key,
    }
}

/// The rib named in `then`, with its place there.
fn named(then: &Layout, text: &str) -> RibRef {
    let place = then.numbered(&as_it_reads(text)).unwrap();
    RibRef {
        key: key(text),
        given: Given::Within(place),
    }
}

/// The key of the rib it is now.
fn found(now: &Layout, rib: &RibRef) -> Option<String> {
    now.resolve(rib).map(|k: RibKey| k.to_string())
}

fn at(layout: &Layout, expected: &[f64]) {
    let found = stations(layout);
    assert_eq!(found.len(), expected.len(), "{found:?}");
    for (a, b) in found.iter().zip(expected) {
        near(*a, *b, 1e-9);
    }
}

/// The ticket's case: 600 and 400 mm.
#[test]
fn the_greatest_distance_divides_every_panel() {
    let wing = two_panels();
    let hundred = places(&wing, group(Distribution::MaxSpacing(100.0)));
    at(
        &hundred,
        &[
            0.0, 100.0, 200.0, 300.0, 400.0, 500.0, 600.0, 700.0, 800.0, 900.0, 1000.0,
        ],
    );
    assert_eq!(
        keys(&hundred),
        [
            "r1:root", "r1:p1.1", "r1:p1.2", "r1:p1.3", "r1:p1.4", "r1:p1.5", "r1:p1", "r1:p2.1",
            "r1:p2.2", "r1:p2.3", "r1:tip",
        ]
    );
    assert_eq!(hundred.ribs[7].panel, 1);
    assert_eq!(hundred.ribs[7].number, 8);
    assert_eq!(hundred.ribs[7].body, 1_002_001);
    let place = hundred.ribs[7].within.unwrap();
    assert_eq!(place.of, 4);
    assert_eq!(place.between, [Boundary::Panel(1), Boundary::Panel(2)]);
    near(place.share, 0.25, 1e-12);
    assert_eq!(hundred.ribs[6].panel, 0);
    // 600 / 75 = 8 intervals, 400 / 75 = 5.3, so 6 of 66.7 mm.
    let closer = places(&wing, group(Distribution::MaxSpacing(75.0)));
    assert_eq!(closer.ribs.len(), 15);
    near(closer.ribs[9].station, 600.0 + 400.0 / 6.0, 1e-9);
}

#[test]
fn one_stretch_goes_over_the_boundaries() {
    let wing = two_panels();
    let whole = |distribution| {
        let group = RibGroup {
            boundary_ribs: false,
            ..group(distribution)
        };
        places(&wing, group)
    };
    at(
        &whole(Distribution::Count(5)),
        &[0.0, 250.0, 500.0, 750.0, 1000.0],
    );
    at(
        &whole(Distribution::Spacing(300.0)),
        &[0.0, 300.0, 600.0, 900.0, 1000.0],
    );
    let even = whole(Distribution::Spacing(250.0));
    at(&even, &[0.0, 250.0, 500.0, 750.0, 1000.0]);
    assert_eq!(keys(&even)[3], "r1:p1.3");
    assert_eq!(even.ribs[3].panel, 1);
    let own = whole(Distribution::Positions(vec![
        (4, Along::Ratio(0.7)),
        (2, Along::Distance(50.0)),
    ]));
    at(&own, &[50.0, 700.0]);
    assert_eq!(keys(&own), ["r1:x2", "r1:x4"]);
}

#[test]
fn offsets_exclusions_and_extra_ribs() {
    let wing = two_panels();
    let mut group = RibGroup {
        start_offset: 20.0,
        end_offset: 10.0,
        tip_rib: false,
        exclude: vec![as_it_reads("r1:p1.1")],
        extra: vec![
            ExtraRib {
                number: 3,
                panel: 2,
                at: Along::Distance(30.0),
            },
            // Where one is already.
            ExtraRib {
                number: 4,
                panel: 1,
                at: Along::Ratio(1.0),
            },
        ],
        ..group(Distribution::Count(3))
    };
    let made = places(&wing, group.clone());
    // 20 to 600 and 600 to 990, each in two.
    at(&made, &[20.0, 600.0, 630.0, 795.0]);
    assert_eq!(keys(&made), ["r1:root", "r1:p1", "r1:x3", "r1:p2.1"]);
    assert_eq!(made.left_out, [key("r1:p1.1"), key("r1:x4")]);
    group.end_offset = 400.0;
    let refused = layout(&wing, &[], Half::default(), &[group.clone()]).unwrap_err();
    assert_eq!((refused.spars, refused.groups), (vec![], vec![1]));
    group.end_offset = -1.0;
    assert!(layout(&wing, &[], Half::default(), &[group]).is_err());
}

#[test]
fn both_halves_share_the_root_rib() {
    let wing = two_panels();
    let groups = [group(Distribution::Count(2))];
    let one = layout(&wing, &[], PAIR, &groups).unwrap();
    let other = Half {
        mirrored: true,
        ..PAIR
    };
    let other = layout(&wing, &[], other, &groups).unwrap();
    assert_eq!(keys(&one), ["r1:root", "r1:p1", "r1:tip"]);
    assert_eq!(keys(&other), ["r1:p1:m", "r1:tip:m"]);
    assert!(one.ribs[0].shared);
    // A rib has the same number in its name on both halves.
    let numbers =
        |layout: &Layout| -> Vec<usize> { layout.ribs.iter().map(|r| r.number).collect() };
    assert_eq!(numbers(&one), [1, 2, 3]);
    assert_eq!(numbers(&other), [2, 3]);
    let place = |i: usize| seat(&wing, &[], &one.ribs[i], &shape(), 0.0, &[]).unwrap();
    near(place(0).at[2], 0.0, 1e-12);
    near(place(1).at[2], 600.0, 1e-9);
    near(place(2).at[2], 998.5, 1e-9);
}

#[test]
fn a_pair_has_its_gap_between() {
    let wing = two_panels();
    let group = RibGroup {
        doubled: vec![Boundary::Root, Boundary::Panel(1), Boundary::Tip],
        double_gap: 4.0,
        ..group(Distribution::Count(2))
    };
    let middles = |half: Half| -> Vec<f64> {
        let made = layout(&wing, &[], half, std::slice::from_ref(&group)).unwrap();
        made.ribs
            .iter()
            .map(|rib| {
                let behind = if rib.behind.is_some() { 3.0 } else { 0.0 };
                seat(&wing, &[], rib, &shape(), behind, &[]).unwrap().at[2]
            })
            .collect()
    };
    // Ribs of 3 mm: at the ends both lie inside the wing.
    let alone = middles(Half::default());
    for (a, b) in alone.iter().zip([1.5, 8.5, 596.5, 603.5, 991.5, 998.5]) {
        near(*a, b, 1e-9);
    }
    assert_eq!(alone.len(), 6);
    // With both halves the root's pair is one on each side of its plane.
    let paired = middles(PAIR);
    assert_eq!(paired.len(), 5);
    near(paired[0], 3.5, 1e-9);
}

#[test]
fn an_override_finds_its_rib_or_none() {
    let wing = two_panels();
    // As many intervals in each panel.
    let of = |intervals: u32| places(&wing, group(Distribution::Count(intervals + 1)));
    let now = of(8);
    let from = |intervals: u32, text: &str| found(&now, &named(&of(intervals), text));
    assert_eq!(from(6, "r1:p1.3").as_deref(), Some("r1:p1.4"));
    assert_eq!(from(8, "r1:p1.3").as_deref(), Some("r1:p1.3"));
    assert_eq!(from(4, "r1:p1.3:m").as_deref(), Some("r1:p1.6:m"));
    // 1/6 is none of the eighths.
    assert_eq!(from(6, "r1:p1.1"), None);
    // Without a place the key is what it is now, and with the number of
    // intervals alone only while that is the number.
    let bare = |text: &str| found(&now, &as_it_reads(text));
    let counted = |of: u32| {
        let given = Given::Of(of);
        let key = key("r1:p1.3");
        found(&now, &RibRef { key, given })
    };
    assert_eq!(bare("r1:p1.3").as_deref(), Some("r1:p1.3"));
    assert_eq!(counted(8).as_deref(), Some("r1:p1.3"));
    assert_eq!(counted(6), None);
    assert_eq!(bare("r1:p1.8"), None);
    assert_eq!(bare("r1:p2"), None);
    assert_eq!(bare("r1:p3.1"), None);
    assert_eq!(bare("r2:root"), None);
    assert_eq!(bare("r1:x1"), None);
    assert_eq!(bare("r1:tip").as_deref(), Some("r1:tip"));
}

/// The distance between ribs with a rest at the end: 250 and 500 of 600 mm
/// are the second and the fifth at every 100.
#[test]
fn an_override_stays_at_its_place_when_the_spacing_changes() {
    let wing = prism_of(600.0);
    let every = |spacing: f64| places(&wing, group(Distribution::Spacing(spacing)));
    let then = every(250.0);
    let second = named(&then, "r1:p1.2");
    assert_eq!(found(&every(100.0), &second).as_deref(), Some("r1:p1.5"));
    assert_eq!(found(&every(100.0), &named(&then, "r1:p1.1")), None);
    // A longer panel with as many ribs: the number.
    let longer = places(&prism_of(700.0), group(Distribution::Spacing(250.0)));
    assert_eq!(found(&longer, &second).as_deref(), Some("r1:p1.2"));
}

/// The outer half of a panel that is split keeps its id: `p1.2` of 6 there
/// is another rib than the one it was.
#[test]
fn an_override_does_not_go_over_to_another_stretch() {
    let mut spec = wing_spec(
        "2412",
        TrailingEdge::Standard,
        300.0,
        &[[600.0, 0.0, 0.0, 240.0], [400.0, 0.0, 0.0, 150.0]],
    );
    let whole = Wing::new(&spec).unwrap();
    let six = || group(Distribution::Count(7));
    let then = places(&whole, six());
    let second = named(&then, "r1:p1.2");
    let mut inner = spec.panels[0].clone();
    inner.number = 3;
    inner.span = 300.0;
    inner.outer.chord = 270.0;
    spec.panels[0].span = 300.0;
    spec.panels.insert(0, inner);
    let split = places(&Wing::new(&spec).unwrap(), six());
    assert_eq!(found(&split, &second), None);
    assert_eq!(
        found(&split, &as_it_reads("r1:p1.2")).as_deref(),
        Some("r1:p1.2")
    );
    // The two panels as one stretch.
    let mut one = six();
    one.boundary_ribs = false;
    let one = places(&whole, one);
    assert_eq!(found(&one, &second), None);
    assert_eq!(found(&then, &named(&one, "r1:p1.2")), None);
    // Those of the second panel do not ask what the first one does.
    let mut only = six();
    only.panels = vec![2];
    let outer = named(&then, "r1:p2.3");
    assert_eq!(
        found(&places(&whole, only), &outer).as_deref(),
        Some("r1:p2.3")
    );
}

/// A rib that was left out in the middle stays the middle one.
#[test]
fn an_exclusion_stays_at_its_rib() {
    let wing = prism_of(600.0);
    let middle = named(&places(&wing, group(Distribution::Count(7))), "r1:p1.3");
    let without = |count: u32| {
        let mut group = group(Distribution::Count(count));
        group.exclude = vec![middle];
        places(&wing, group)
    };
    assert_eq!(without(7).left_out, [key("r1:p1.3")]);
    let twelve = without(13);
    assert_eq!(twelve.left_out, [key("r1:p1.6")]);
    assert_eq!(found(&twelve, &middle).as_deref(), Some("r1:p1.6"));
    let three = without(4);
    assert!(three.left_out.is_empty());
    assert_eq!((three.ribs.len(), found(&three, &middle)), (4, None));
}

#[test]
fn a_turned_rib_has_its_trailing_edge_outwards() {
    let wing = prism();
    let made = places(&wing, group(Distribution::Count(3)));
    let turned = |degrees: f64| {
        let shape = RibShape {
            orientation: Orientation::Angle(degrees.to_radians()),
            ..shape()
        };
        seat(&wing, &[], &made.ribs[1], &shape, 0.0, &[])
    };
    let rib = turned(30.0).unwrap();
    // A step aft in its plane goes outwards.
    near(rib.plane.x_axis[0], 0.75f64.sqrt(), 1e-12);
    near(rib.plane.x_axis[2], 0.5, 1e-12);
    near(rib.at[2], 250.0, 1e-9);
    assert!(turned(90.0).is_err());
}
