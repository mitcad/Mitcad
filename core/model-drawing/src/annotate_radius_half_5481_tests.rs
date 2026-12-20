// SPDX-License-Identifier: MIT
//! A radius seen from the side on the half of its circle or round face its
//! placing click lies on (mitcad#5481, GitHub #1748): a groove's wall seen
//! edge on in a detail view of a cylinder's top outline, its R40 placed
//! above the axis runs from the axis to the upper rim, placed below to the
//! lower one; a drag of its value across the axis takes it to the other
//! half; the half is kept in the file. An arc seen from the side keeps its
//! radius on a half it reaches. A diameter seen from the side is placed as
//! before.

use super::*;

fn frame(map: &ViewMap, standard: Standard) -> Frame<'_> {
    Frame {
        map,
        view_box: Bounds::empty(),
        text: DIMENSION_TEXT,
        standard,
        separator: crate::DecimalSeparator::Point,
        extension_gap: crate::compose::EXTENSION_GAP,
        marks: &[],
    }
}

fn words(text: &str) -> ValueText {
    ValueText {
        text: text.to_owned(),
        main: text.to_owned(),
        ..ValueText::default()
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn near2(a: P2, b: P2) -> bool {
    near(a[0], b[0]) && near(a[1], b[1])
}

fn laid(d: &ViewAnnotation, seen: &[Seen], f: &Frame<'_>, value: &str) -> Group {
    lay_out(d, seen, f, Some(&words(value)), &[]).unwrap().group
}

/// The arrows' tips.
fn tips(g: &Group) -> Vec<P2> {
    g.items
        .iter()
        .filter_map(|i| match i {
            Item::Fill { points } if points.len() == 3 => Some(points[0]),
            _ => None,
        })
        .collect()
}

/// Every point a group draws: its lines' ends, its arrowheads' corners and
/// its texts' anchors.
fn points(g: &Group) -> Vec<P2> {
    g.items
        .iter()
        .flat_map(|i| match i {
            Item::Line { a, b, .. } => vec![*a, *b],
            Item::Fill { points } => points.clone(),
            Item::Text { at, .. } => vec![*at],
            _ => Vec::new(),
        })
        .collect()
}

/// Whether the group draws the same as `other` (within rounding).
fn same(a: &Group, b: &Group) -> bool {
    let (pa, pb) = (points(a), points(b));
    pa.len() == pb.len() && pa.iter().zip(&pb).all(|(p, q)| near2(*p, *q))
}

/// The reported case at 2:1, the view's origin on the sheet's (100, 100):
/// a cylinder of 100 mm with a groove whose wall is 80 mm across, its axis
/// level on the sheet (view y 0). The groove's wall seen edge on, with
/// `across` either way up, and the groove's floor (a round face of 40 mm
/// radius) seen from the side, its axis either way along: the upper rim on
/// the sheet at y 180, the lower at y 20, the axis at y 100.
fn groove() -> Vec<Seen> {
    let mut seen: Vec<Seen> = [[0.0, 1.0], [0.0, -1.0]]
        .into_iter()
        .map(|across| Seen::Circle {
            center: [0.0, 0.0],
            radius: 40.0,
            end_on: false,
            across,
            arc: None,
        })
        .collect();
    for (a, b) in [([-5.0, 0.0], [5.0, 0.0]), ([5.0, 0.0], [-5.0, 0.0])] {
        seen.push(Seen::Axis { a, b, radius: 40.0 });
    }
    seen
}

fn detail() -> ViewMap {
    ViewMap::new(2.0, [0.0, 0.0], [100.0, 100.0])
}

/// Whether a radius's group runs from the axis (sheet y 100) to the rim at
/// sheet y `rim` and draws nothing on the other half.
fn on_half(g: &Group, rim: f64, case: &str) {
    let ys: Vec<f64> = tips(g).iter().map(|t| t[1]).collect();
    assert_eq!(ys.len(), 2, "{case}: {:?}", g.items);
    assert!(ys.iter().any(|y| near(*y, 100.0)), "{case}: {ys:?}");
    assert!(ys.iter().any(|y| near(*y, rim)), "{case}: {ys:?}");
    let (low, high) = (rim.min(100.0), rim.max(100.0));
    for p in points(g) {
        assert!(
            p[1] >= low - 1e-6 && p[1] <= high + 1e-6,
            "{case}: {p:?} off the half from 100 to {rim}: {:?}",
            g.items
        );
    }
}

#[test]
fn a_radius_seen_from_the_side_lands_on_the_half_its_click_is_on() {
    let map = detail();
    for standard in [Standard::Iso, Standard::Asme] {
        let f = frame(&map, standard);
        for (k, seen) in groove().into_iter().enumerate() {
            for (click, rim) in [(150.0, 180.0), (50.0, 20.0)] {
                let case = format!("{standard:?}, seen {k}, click at y {click}");
                let mut r = ViewAnnotation::new(1, AnnotationType::Radius, Vec::new());
                placed_at(&mut r, &[seen], &f, [130.0, click]);
                on_half(&laid(&r, &[seen], &f, "R40"), rim, &case);
                // Placed again on the other side, it goes there.
                let (again, other) = if rim > 100.0 {
                    (50.0, 20.0)
                } else {
                    (150.0, 180.0)
                };
                placed_at(&mut r, &[seen], &f, [130.0, again]);
                on_half(&laid(&r, &[seen], &f, "R40"), other, &case);
            }
        }
    }
}

#[test]
fn a_drag_across_the_axis_moves_a_radius_to_the_other_half() {
    let map = detail();
    for standard in [Standard::Iso, Standard::Asme] {
        let f = frame(&map, standard);
        for (k, seen) in groove().into_iter().enumerate() {
            let case = format!("{standard:?}, seen {k}");
            let mut r = ViewAnnotation::new(1, AnnotationType::Radius, Vec::new());
            placed_at(&mut r, &[seen], &f, [130.0, 150.0]);
            let above = r.other_half;
            // Along its half: it stays there, its value moved.
            let mut along = r.clone();
            moved(&mut along, &[seen], &f, None, [0.0, -30.0]);
            assert_eq!(along.other_half, above, "{case}");
            on_half(&laid(&along, &[seen], &f, "R40"), 180.0, &case);
            // Across the axis: on the lower half, its value where the drag
            // left it.
            let before = placing_point(&r, &[seen], &f).unwrap();
            let delta = [0.0, -100.0];
            moved(&mut r, &[seen], &f, None, delta);
            assert_ne!(r.other_half, above, "{case}");
            on_half(&laid(&r, &[seen], &f, "R40"), 20.0, &case);
            let after = placing_point(&r, &[seen], &f).unwrap();
            assert!(
                near2(after, add2(before, delta)),
                "{case}: {before:?} -> {after:?}"
            );
            // And back.
            moved(&mut r, &[seen], &f, None, [0.0, 100.0]);
            assert_eq!(r.other_half, above, "{case}");
            on_half(&laid(&r, &[seen], &f, "R40"), 180.0, &case);
        }
    }
}

#[test]
fn a_radius_keeps_its_half_in_the_file() {
    let map = detail();
    let f = frame(&map, Standard::Iso);
    let seen = groove()[1];
    let mut r = ViewAnnotation::new(4, AnnotationType::Radius, Vec::new());
    placed_at(&mut r, &[seen], &f, [130.0, 150.0]);
    // `across` points down here: the upper half is the other one.
    assert!(r.other_half);
    let json = serde_json::to_value(&r).unwrap();
    assert_eq!(json["other_half"], true, "{json}");
    let read: ViewAnnotation = serde_json::from_value(json).unwrap();
    assert_eq!(read, r);
    on_half(&laid(&read, &[seen], &f, "R40"), 180.0, "read again");
    // An older file's radius: on the half it always was, nothing stored.
    let older: ViewAnnotation =
        serde_json::from_value(serde_json::json!({"id": 4, "type": "radius", "picks": []}))
            .unwrap();
    assert!(!older.other_half);
    assert_eq!(older.hide_end, None);
    let json = serde_json::to_value(&older).unwrap();
    assert!(json.get("other_half").is_none(), "{json}");
    assert!(json.get("hide_end").is_none(), "{json}");
    on_half(&laid(&older, &[seen], &f, "R40"), 20.0, "older");
}

#[test]
fn an_arc_seen_from_the_side_keeps_its_radius_on_a_half_it_reaches() {
    let map = ViewMap::new(1.0, [0.0, 0.0], [100.0, 100.0]);
    let f = frame(&map, Standard::Iso);
    let arc = |low: f64, high: f64| Seen::Circle {
        center: [0.0, 0.0],
        radius: 10.0,
        end_on: false,
        across: [0.0, 1.0],
        arc: Some((low, high)),
    };
    let lands = |seen: Seen, click: f64| {
        let mut r = ViewAnnotation::new(1, AnnotationType::Radius, Vec::new());
        placed_at(&mut r, &[seen], &f, [130.0, click]);
        let g = laid(&r, &[seen], &f, "R10");
        let rims: Vec<f64> = tips(&g)
            .iter()
            .map(|t| t[1])
            .filter(|y| !near(*y, 100.0))
            .collect();
        let [rim] = rims[..] else {
            panic!("{seen:?}: {:?}", g.items)
        };
        rim
    };
    // On the upper half only (a quarter turn, its reach along `across`
    // from 0 to the radius): there, whichever side the click.
    for click in [130.0, 70.0] {
        assert!(near(lands(arc(0.0, 10.0), click), 110.0), "{click}");
    }
    // On the lower half only: there, a radius left as it was too (it was
    // drawn to the upper half, which the arc does not reach).
    for click in [130.0, 70.0] {
        assert!(near(lands(arc(-10.0, 0.0), click), 90.0), "{click}");
    }
    let mut older = ViewAnnotation::new(1, AnnotationType::Radius, Vec::new());
    older.line_offset = Some(30.0);
    let g = laid(&older, &[arc(-10.0, 0.0)], &f, "R10");
    assert!(tips(&g).iter().any(|t| near(t[1], 90.0)), "{:?}", g.items);
    // More on the upper half than the lower: the upper.
    assert!(near(lands(arc(-5.0, 10.0), 70.0), 110.0));
    // Across both halves (its farthest reach sampled a little short of the
    // rim): the click's half.
    assert!(near(lands(arc(-9.95, 10.0), 70.0), 90.0));
    assert!(near(lands(arc(-10.0, 9.95), 130.0), 110.0));
    // A drag across the axis of an arc on one half keeps it there.
    let seen = arc(0.0, 10.0);
    let mut r = ViewAnnotation::new(1, AnnotationType::Radius, Vec::new());
    placed_at(&mut r, &[seen], &f, [130.0, 130.0]);
    let kept = r.other_half;
    moved(&mut r, &[seen], &f, None, [0.0, -40.0]);
    assert_eq!(r.other_half, kept);
    let g = laid(&r, &[seen], &f, "R10");
    assert!(tips(&g).iter().any(|t| near(t[1], 110.0)), "{:?}", g.items);
}

#[test]
fn a_diameter_seen_from_the_side_and_an_end_on_radius_are_placed_as_before() {
    let map = detail();
    for standard in [Standard::Iso, Standard::Asme] {
        let f = frame(&map, standard);
        for seen in groove() {
            let mut above = ViewAnnotation::new(1, AnnotationType::Diameter, Vec::new());
            placed_at(&mut above, &[seen], &f, [130.0, 150.0]);
            let mut below = ViewAnnotation::new(1, AnnotationType::Diameter, Vec::new());
            placed_at(&mut below, &[seen], &f, [130.0, 50.0]);
            assert!(!above.other_half && !below.other_half);
            assert_eq!(above, below);
            assert!(same(
                &laid(&above, &[seen], &f, "Ø80"),
                &laid(&below, &[seen], &f, "Ø80")
            ));
        }
        let circle = Seen::Circle {
            center: [0.0, 0.0],
            radius: 40.0,
            end_on: true,
            across: [1.0, 0.0],
            arc: None,
        };
        let mut r = ViewAnnotation::new(1, AnnotationType::Radius, Vec::new());
        placed_at(&mut r, &[circle], &f, [130.0, 50.0]);
        assert!(!r.other_half);
        assert_eq!(r.text_offset, Some([30.0, -50.0]));
    }
}

#[test]
fn only_a_radius_takes_the_other_half() {
    let pick: ViewPick = serde_json::from_value(serde_json::json!({
        "body": "F2.b0", "edge": "E{F2:start|F2:side(c1[c4,c2])}"
    }))
    .unwrap();
    let mut d = ViewAnnotation::new(1, AnnotationType::Diameter, vec![pick]);
    d.other_half = true;
    let why = d.check().expect_err("a diameter has no half");
    assert!(why.contains("either half"), "{why}");
    d.kind = AnnotationType::Radius;
    assert_eq!(d.check(), Ok(()));
}
