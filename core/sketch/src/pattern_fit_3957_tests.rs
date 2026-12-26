// SPDX-License-Identifier: MIT
//! Rectangular Pattern's Distance Type (mitcad#3957, GitHub
//! mitcad/Mitcad#1360): Extent puts the first and last instance positions
//! the extent apart (a symmetric direction's outer ones), Fit to Extent
//! fits as many complete instances of the originals as the extent holds
//! with a Minimum Gap between them; widths of mixed geometry along any
//! direction, a grid at an angle measured in its placement basis, the
//! refusals of a span too short, a set without width, the limit and the
//! options that change the copies' size, and edits that cross a count.

use std::f64::consts::{FRAC_PI_2, PI};

use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::Curve2;
use crate::ids::{EntityUid, FeatureUid};
use crate::parameters::Parameters;
use crate::pattern::{
    PatternChange, PatternDistance, PatternGuide, PatternKind, RectangularOptions, SketchPattern,
};
use crate::pattern_fit::{curve_range, fit_count};
use crate::values::ValueInput;
use crate::{ConstraintUid, EntityKind, Ref};

const SPACING: PatternDistance = PatternDistance::Spacing;
const EXTENT: PatternDistance = PatternDistance::Extent;
const FIT: PatternDistance = PatternDistance::Fit;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn n(v: f64) -> ValueInput {
    ValueInput::Number(v)
}

/// A circle of `radius` about `centre` in the edit: its curve and centre.
fn circle(edit: &mut SketchEdit<'_>, centre: [f64; 2], radius: f64) -> (EntityUid, EntityUid) {
    let c = edit.add_point(centre);
    let curve = edit.add_curve(EntityKind::Circle {
        center: c,
        radius,
        start: 0.0,
    });
    (curve, c)
}

fn new_edit(params: &mut Parameters) -> SketchEdit<'_> {
    SketchEdit::new(SketchDef::default(), params, FeatureUid(1), "Sketch1")
}

/// A rectangular pattern of `entities` along x (and y) with these counts,
/// values, Distance Types and Minimum Gaps.
#[allow(clippy::too_many_arguments)]
fn pattern(
    edit: &mut SketchEdit<'_>,
    entities: &[Ref],
    direction2: Option<[f64; 2]>,
    count: [u32; 2],
    values: [f64; 2],
    symmetric: [bool; 2],
    distance_type: [PatternDistance; 2],
    gap: Option<[f64; 2]>,
) -> Result<ConstraintUid, String> {
    let gaps = gap.map(|[a, b]| [n(a), n(b)]);
    let options = RectangularOptions {
        distance_type,
        gap: gaps.as_ref().map(|[a, b]| [a, b]),
        ..RectangularOptions::default()
    };
    edit.rectangular_pattern_with(
        entities,
        [1.0, 0.0],
        direction2,
        count,
        [&n(values[0]), &n(values[1])],
        symmetric,
        options,
    )
}

fn counts(def: &SketchDef, id: ConstraintUid) -> [u32; 2] {
    match def.patterns.iter().find(|p| p.id == id).map(|p| &p.kind) {
        Some(PatternKind::Rectangular { count, .. }) => *count,
        other => panic!("no rectangular pattern {id}: {other:?}"),
    }
}

/// Where each copy puts `point`, sorted by x then y.
fn copies_of(def: &SketchDef, id: ConstraintUid, point: EntityUid) -> Vec<[f64; 2]> {
    let p = def.patterns.iter().find(|p| p.id == id).unwrap();
    let mut out: Vec<[f64; 2]> = p
        .copies
        .iter()
        .map(|c| {
            let made = c.entities[&Ref::Point(point)].uid();
            match def.entity(made).unwrap().kind {
                EntityKind::Point { at } => at,
                _ => panic!("not a point"),
            }
        })
        .collect();
    out.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    out
}

/// The pattern with its slots for values, as text: written and read like
/// the stored one, without the parameter table.
fn named(p: &SketchPattern<crate::parameters::ParamId>) -> SketchPattern<String> {
    p.map_value(&mut |slot, _| Ok::<_, ()>(slot.to_owned()))
        .unwrap()
}

fn xs(points: &[[f64; 2]]) -> Vec<f64> {
    points.iter().map(|p| p[0]).collect()
}

/// As many places as wanted, each within 1e-6 of its own.
fn assert_near(got: &[f64], want: &[f64]) {
    assert!(
        got.len() == want.len() && got.iter().zip(want).all(|(a, b)| near(*a, *b)),
        "{got:?}, expected {want:?}"
    );
}

#[test]
fn fit_count_takes_the_complete_sets_including_the_originals() {
    // The ticket's case: a 12 mm set, 2 mm gap, a 40 mm span: 3.
    assert_eq!(fit_count(40.0, 12.0, 2.0, false), Ok(3));
    // A hair short of the third set: 2.
    assert_eq!(fit_count(39.9, 12.0, 2.0, false), Ok(2));
    // Only the originals fit: 1 (the direction makes no copy).
    assert_eq!(fit_count(12.0, 12.0, 2.0, false), Ok(1));
    // Symmetric keeps the originals in the middle: an odd count.
    assert_eq!(fit_count(54.0, 12.0, 2.0, false), Ok(4));
    assert_eq!(fit_count(54.0, 12.0, 2.0, true), Ok(3));
    assert_eq!(fit_count(68.0, 12.0, 2.0, true), Ok(5));
    // A set without width needs a gap.
    assert_eq!(fit_count(40.0, 0.0, 5.0, false), Ok(9));
    let none = fit_count(40.0, 0.0, 0.0, false).unwrap_err();
    assert!(none.contains("Minimum Gap greater than zero"), "{none}");
    // Too short for the set itself.
    let short = fit_count(11.0, 12.0, 2.0, false).unwrap_err();
    assert!(short.contains("do not fit in the extent"), "{short}");
    // The limit.
    let many = fit_count(100.0, 0.0, 0.01, false).unwrap_err();
    assert!(many.contains("more than 1000"), "{many}");
}

#[test]
fn curves_measure_their_whole_range_along_a_direction() {
    let circle = Curve2::Circle {
        center: [5.0, 0.0],
        radius: 6.0,
        start: 0.0,
    };
    let (lo, hi) = curve_range(&circle, [1.0, 0.0]);
    assert!(near(lo, -1.0) && near(hi, 11.0), "{lo} {hi}");
    // A quarter arc's extreme lies between its ends.
    let arc = Curve2::Arc {
        center: [0.0, 0.0],
        radius: 10.0,
        start: -FRAC_PI_2 / 2.0,
        end: FRAC_PI_2 / 2.0,
    };
    let (lo, hi) = curve_range(&arc, [1.0, 0.0]);
    assert!(
        near(hi, 10.0) && near(lo, 10.0 * (PI / 4.0).cos()),
        "{lo} {hi}"
    );
    // An ellipse along a diagonal.
    let ellipse = Curve2::Ellipse {
        center: [0.0, 0.0],
        major: 10.0,
        minor: 5.0,
        rotation: 0.0,
    };
    let d = [0.5f64.sqrt(), 0.5f64.sqrt()];
    let (lo, hi) = curve_range(&ellipse, d);
    let half = (100.0f64 * 0.5 + 25.0 * 0.5).sqrt();
    assert!(near(lo, -half) && near(hi, half), "{lo} {hi}");
    // A line: its ends.
    let line = Curve2::Line {
        a: [0.0, 0.0],
        b: [3.0, 4.0],
    };
    let (lo, hi) = curve_range(&line, [0.0, 1.0]);
    assert!(near(lo, 0.0) && near(hi, 4.0));
}

#[test]
fn extent_puts_the_first_and_last_positions_the_extent_apart() {
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (c, centre) = circle(&mut edit, [0.0, 0.0], 2.0);
    let id = pattern(
        &mut edit,
        &[Ref::Curve(c)],
        None,
        [5, 1],
        [100.0, 10.0],
        [false; 2],
        [EXTENT, SPACING],
        None,
    )
    .unwrap();
    let (def, _) = edit.finish().unwrap();
    assert_near(
        &xs(&copies_of(&def, id, centre)),
        &[25.0, 50.0, 75.0, 100.0],
    );

    // Symmetric: the two outer positions 100 mm apart about the
    // originals.
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (c, centre) = circle(&mut edit, [0.0, 0.0], 2.0);
    let id = pattern(
        &mut edit,
        &[Ref::Curve(c)],
        None,
        [5, 1],
        [100.0, 10.0],
        [true, false],
        [EXTENT, SPACING],
        None,
    )
    .unwrap();
    let (def, _) = edit.finish().unwrap();
    assert_near(
        &xs(&copies_of(&def, id, centre)),
        &[-50.0, -25.0, 25.0, 50.0],
    );

    // Flipped (a negative extent): against the direction.
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (c, centre) = circle(&mut edit, [0.0, 0.0], 2.0);
    let id = pattern(
        &mut edit,
        &[Ref::Curve(c)],
        None,
        [3, 1],
        [-40.0, 10.0],
        [false; 2],
        [EXTENT, SPACING],
        None,
    )
    .unwrap();
    let (def, _) = edit.finish().unwrap();
    assert_near(&xs(&copies_of(&def, id, centre)), &[-40.0, -20.0]);
}

#[test]
fn an_extent_direction_of_quantity_one_makes_no_step() {
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (c, centre) = circle(&mut edit, [0.0, 0.0], 2.0);
    let id = pattern(
        &mut edit,
        &[Ref::Curve(c)],
        None,
        [3, 1],
        [20.0, 50.0],
        [false; 2],
        [SPACING, EXTENT],
        None,
    )
    .unwrap();
    let (def, _) = edit.finish().unwrap();
    let copies = copies_of(&def, id, centre);
    assert_near(&xs(&copies), &[20.0, 40.0]);
    assert!(copies.iter().all(|p| near(p[1], 0.0)), "{copies:?}");
}

#[test]
fn fit_to_extent_fits_complete_sets_with_the_minimum_gap() {
    // A 12 mm circle, 2 mm gap, 40 mm span: 3 sets, the originals
    // included, 14 mm apart.
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (c, centre) = circle(&mut edit, [0.0, 0.0], 6.0);
    let id = pattern(
        &mut edit,
        &[Ref::Curve(c)],
        None,
        [1, 1],
        [40.0, 10.0],
        [false; 2],
        [FIT, SPACING],
        Some([2.0, 0.0]),
    )
    .unwrap();
    let (def, _) = edit.finish().unwrap();
    assert_eq!(counts(&def, id), [3, 1]);
    assert_near(&xs(&copies_of(&def, id, centre)), &[14.0, 28.0]);

    // Flipped: the same sets against the direction.
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (c, centre) = circle(&mut edit, [0.0, 0.0], 6.0);
    let id = pattern(
        &mut edit,
        &[Ref::Curve(c)],
        None,
        [1, 1],
        [-40.0, 10.0],
        [false; 2],
        [FIT, SPACING],
        Some([2.0, 0.0]),
    )
    .unwrap();
    let (def, _) = edit.finish().unwrap();
    assert_near(&xs(&copies_of(&def, id, centre)), &[-28.0, -14.0]);

    // Symmetric: an odd count about the originals.
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (c, centre) = circle(&mut edit, [0.0, 0.0], 6.0);
    let id = pattern(
        &mut edit,
        &[Ref::Curve(c)],
        None,
        [1, 1],
        [54.0, 10.0],
        [true, false],
        [FIT, SPACING],
        Some([2.0, 0.0]),
    )
    .unwrap();
    let (def, _) = edit.finish().unwrap();
    assert_eq!(counts(&def, id), [3, 1]);
    assert_near(&xs(&copies_of(&def, id, centre)), &[-14.0, 14.0]);
}

#[test]
fn fit_to_extent_fills_two_directions() {
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (c, centre) = circle(&mut edit, [0.0, 0.0], 6.0);
    // Along x: (40 - 12) / 14 + 1 = 3; along y: (26 - 12) / 14 + 1 = 2.
    let id = pattern(
        &mut edit,
        &[Ref::Curve(c)],
        None,
        [1, 1],
        [40.0, 26.0],
        [false; 2],
        [FIT, FIT],
        Some([2.0, 2.0]),
    )
    .unwrap();
    let (def, _) = edit.finish().unwrap();
    assert_eq!(counts(&def, id), [3, 2]);
    let copies = copies_of(&def, id, centre);
    assert_eq!(copies.len(), 5);
    assert!(
        copies.iter().any(|p| near(p[0], 28.0) && near(p[1], 14.0)),
        "{copies:?}"
    );
}

#[test]
fn a_grid_at_an_angle_measures_in_its_placement_basis() {
    // Direction 2 at 60° to Direction: a 12 mm circle spans 12 / sin 60°
    // of the coordinate along Direction that a move along Direction 2
    // keeps, so a 40 mm span with no gap holds 2 sets, not 3.
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (c, centre) = circle(&mut edit, [0.0, 0.0], 6.0);
    let a = 60f64.to_radians();
    let id = pattern(
        &mut edit,
        &[Ref::Curve(c)],
        Some([a.cos(), a.sin()]),
        [1, 1],
        [40.0, 10.0],
        [false; 2],
        [FIT, SPACING],
        Some([0.0, 0.0]),
    )
    .unwrap();
    let (def, _) = edit.finish().unwrap();
    assert_eq!(counts(&def, id), [2, 1]);
    let pitch = 12.0 / a.sin();
    assert_near(&xs(&copies_of(&def, id, centre)), &[pitch]);
}

#[test]
fn mixed_geometry_measures_from_its_near_edge_to_its_far_edge() {
    // A line from (0, 0) to (10, 0), a circle of radius 2 at its end and a
    // point at (-3, 0): 15 mm wide along x.
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let a = edit.add_point([0.0, 0.0]);
    let b = edit.add_point([10.0, 0.0]);
    let line = edit.add_curve(EntityKind::Line {
        start: a,
        end: b,
        centerline: false,
    });
    let (c, _) = circle(&mut edit, [10.0, 0.0], 2.0);
    let p = edit.add_point([-3.0, 0.0]);
    let entities = [Ref::Curve(line), Ref::Curve(c), Ref::Point(p)];
    // (50 - 15) / 16 + 1 = 3.
    let id = pattern(
        &mut edit,
        &entities,
        None,
        [1, 1],
        [50.0, 10.0],
        [false; 2],
        [FIT, SPACING],
        Some([1.0, 0.0]),
    )
    .unwrap();
    let (def, _) = edit.finish().unwrap();
    assert_eq!(counts(&def, id), [3, 1]);
    assert_near(&xs(&copies_of(&def, id, p)), &[13.0, 29.0]);
}

#[test]
fn a_set_without_width_needs_a_gap_and_a_short_span_is_refused() {
    // A point alone: no width.
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let p = edit.add_point([0.0, 0.0]);
    let none = pattern(
        &mut edit,
        &[Ref::Point(p)],
        None,
        [1, 1],
        [40.0, 10.0],
        [false; 2],
        [FIT, SPACING],
        None,
    )
    .unwrap_err();
    assert!(none.contains("Minimum Gap greater than zero"), "{none}");
    // With a 5 mm gap: 9 points.
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let p = edit.add_point([0.0, 0.0]);
    let id = pattern(
        &mut edit,
        &[Ref::Point(p)],
        None,
        [1, 1],
        [40.0, 10.0],
        [false; 2],
        [FIT, SPACING],
        Some([5.0, 0.0]),
    )
    .unwrap();
    let (def, _) = edit.finish().unwrap();
    assert_eq!(counts(&def, id), [9, 1]);
    // A span shorter than the set.
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (c, _) = circle(&mut edit, [0.0, 0.0], 6.0);
    let short = pattern(
        &mut edit,
        &[Ref::Curve(c)],
        None,
        [1, 1],
        [10.0, 10.0],
        [false; 2],
        [FIT, SPACING],
        Some([2.0, 0.0]),
    )
    .unwrap_err();
    assert!(short.contains("do not fit in the extent"), "{short}");
    // A span that holds the originals only: no copy.
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (c, _) = circle(&mut edit, [0.0, 0.0], 6.0);
    let alone = pattern(
        &mut edit,
        &[Ref::Curve(c)],
        None,
        [1, 1],
        [20.0, 10.0],
        [false; 2],
        [FIT, SPACING],
        Some([2.0, 0.0]),
    )
    .unwrap_err();
    assert!(alone.contains("no room for a copy"), "{alone}");
    // The limit over both directions.
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let p = edit.add_point([0.0, 0.0]);
    let many = pattern(
        &mut edit,
        &[Ref::Point(p)],
        None,
        [1, 1],
        [100.0, 100.0],
        [false; 2],
        [FIT, FIT],
        Some([2.0, 2.0]),
    )
    .unwrap_err();
    assert!(many.contains("more than 1000 instances"), "{many}");
}

#[test]
fn fit_to_extent_refuses_a_guide_curve() {
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (c, centre) = circle(&mut edit, [0.0, 0.0], 2.0);
    let a = edit.add_point([-10.0, -10.0]);
    let b = edit.add_point([50.0, -10.0]);
    let guide = edit.add_curve(EntityKind::Line {
        start: a,
        end: b,
        centerline: false,
    });
    let options = RectangularOptions {
        guide: Some(PatternGuide {
            curve: guide,
            point: centre,
        }),
        distance_type: [FIT, SPACING],
        ..RectangularOptions::default()
    };
    let refused = edit
        .rectangular_pattern_with(
            &[Ref::Curve(c)],
            [1.0, 0.0],
            None,
            [1, 1],
            [&n(40.0), &n(10.0)],
            [false; 2],
            options,
        )
        .unwrap_err();
    assert!(
        refused.contains("Guide Curve or a Size Increment"),
        "{refused}"
    );
}

#[test]
fn edits_that_cross_a_count_threshold_add_and_take_copies() {
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (c, centre) = circle(&mut edit, [0.0, 0.0], 6.0);
    let id = pattern(
        &mut edit,
        &[Ref::Curve(c)],
        None,
        [1, 1],
        [40.0, 10.0],
        [false; 2],
        [FIT, SPACING],
        Some([2.0, 0.0]),
    )
    .unwrap();
    let (def, _) = edit.finish().unwrap();
    assert_eq!(counts(&def, id), [3, 1]);

    // 53.9 mm: still 3; 54 mm: a fourth set.
    for (span, want) in [(53.9, 3), (54.0, 4), (39.0, 2)] {
        let mut edit = SketchEdit::new(def.clone(), &mut params, FeatureUid(1), "Sketch1");
        let change = PatternChange {
            spacing: Some([n(span), n(10.0)]),
            ..PatternChange::default()
        };
        edit.edit_pattern(id, &change).unwrap();
        let (after, _) = edit.finish().unwrap();
        assert_eq!(counts(&after, id), [want, 1], "span {span}");
        assert_eq!(copies_of(&after, id, centre).len(), want as usize - 1);
    }

    // A wider original: fewer sets (16 mm + 2 mm in 40 mm: 2). The stored
    // definition is changed without a sync, the copies resized with the
    // original (their radii are bound to it: with the copies still at
    // 6 mm the solve would settle all of them between).
    let mut wider = def.clone();
    for e in &mut wider.entities {
        if let EntityKind::Circle { radius, .. } = &mut e.kind {
            *radius = 8.0;
        }
    }
    let edit = SketchEdit::new(wider, &mut params, FeatureUid(1), "Sketch1");
    let (after, _) = edit.finish().unwrap();
    match after.entity(c).map(|e| &e.kind) {
        Some(EntityKind::Circle { radius, .. }) => assert!(near(*radius, 8.0), "radius {radius}"),
        other => panic!("no circle: {other:?}"),
    }
    assert_eq!(counts(&after, id), [2, 1]);
    assert_near(&xs(&copies_of(&after, id, centre)), &[18.0]);

    // Back to Spacing: the count stays, the value is the step again.
    let mut edit = SketchEdit::new(def.clone(), &mut params, FeatureUid(1), "Sketch1");
    let change = PatternChange {
        distance_type: Some([SPACING, SPACING]),
        spacing: Some([n(20.0), n(10.0)]),
        ..PatternChange::default()
    };
    edit.edit_pattern(id, &change).unwrap();
    let (after, _) = edit.finish().unwrap();
    assert_eq!(counts(&after, id), [3, 1]);
    assert_near(&xs(&copies_of(&after, id, centre)), &[20.0, 40.0]);
}

#[test]
fn a_pattern_without_distance_types_reads_and_writes_as_before() {
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (c, _) = circle(&mut edit, [0.0, 0.0], 2.0);
    pattern(
        &mut edit,
        &[Ref::Curve(c)],
        None,
        [3, 1],
        [10.0, 10.0],
        [false; 2],
        [SPACING, SPACING],
        None,
    )
    .unwrap();
    let (def, _) = edit.finish().unwrap();
    let written = serde_json::to_value(named(&def.patterns[0])).unwrap();
    assert!(written.get("distance_type").is_none(), "{written}");
    assert!(written.get("gap").is_none(), "{written}");

    // A Fit to Extent one writes both and reads back the same.
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (c, _) = circle(&mut edit, [0.0, 0.0], 6.0);
    pattern(
        &mut edit,
        &[Ref::Curve(c)],
        None,
        [1, 1],
        [40.0, 10.0],
        [false; 2],
        [FIT, SPACING],
        Some([2.0, 0.0]),
    )
    .unwrap();
    let (def, _) = edit.finish().unwrap();
    let written = serde_json::to_value(named(&def.patterns[0])).unwrap();
    assert_eq!(
        written["distance_type"],
        serde_json::json!(["fit", "spacing"])
    );
    assert_eq!(written["gap"].as_array().map(Vec::len), Some(2));
    let read: SketchPattern<String> = serde_json::from_value(written).unwrap();
    assert_eq!(read, named(&def.patterns[0]));
}
