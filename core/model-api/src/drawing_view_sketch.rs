// SPDX-License-Identifier: MIT
//! Lines, arcs and hatches drawn in a drawing's view that follow the
//! design (mitcad#3323; reference/drawing-annotations.md, "Lines and arcs that follow their
//! snaps, and Hatch"): the geometry of it, without the document.
//!
//! A line's or an arc's points may refer to points of the model the view
//! sees (an edge's end, a straight edge's middle, a circle's centre);
//! [`followed`] puts the item through where the view sees them now. A
//! hatch fills the closed area around its point that the view's visible
//! edges and its own lines and arcs bound: [`hatch_area`] finds it with
//! the sketches' region finder ([`mitcad_model::sketch::regions`]), the
//! area the point lies in with its holes left out.

use std::f64::consts::TAU;

use mitcad_model::drawing::{ViewCurve, ViewEdge};
use mitcad_model::ids::EntityUid;
use mitcad_model::sketch::geometry::{Curve2, Nurbs, polygon_contains};
use mitcad_model::sketch::regions::{RegionCurve, regions};
use mitcad_model_drawing::annotate::SketchItem;

type P2 = [f64; 2];

/// Shorter than this (view mm) a view's line bounds nothing: an edge seen
/// end on.
const SHORT: f64 = 1e-9;

/// The words for a line's or an arc's point `i` (mitcad#3323): what a
/// broken reference's message names.
pub(super) fn point_words(item: &SketchItem, i: usize) -> &'static str {
    match (item, i) {
        (SketchItem::Line { .. }, 0) => "first end",
        (SketchItem::Line { .. }, _) => "second end",
        (SketchItem::Arc { .. }, 0) => "center",
        // A circle's (mitcad#4685): its start and end are one point.
        (SketchItem::Arc { start, end, .. }, _) if end - start >= TAU - 1e-9 => {
            "point on the circle"
        }
        (SketchItem::Arc { .. }, 1) => "start",
        (SketchItem::Arc { .. }, _) => "end",
        _ => "point",
    }
}

/// A line or an arc through the points its references are found at
/// (`found`, one per point, view coordinates; None where a point refers to
/// nothing and keeps its own): Ok with the item drawn there, or why it is
/// drawn where it was placed instead. An item without references is
/// itself.
pub(super) fn followed(item: &SketchItem, found: &[Option<P2>]) -> Result<SketchItem, String> {
    if !item.refers() {
        return Ok(item.clone());
    }
    let own = item.points();
    let points: Vec<P2> = own
        .iter()
        .enumerate()
        .map(|(i, p)| found.get(i).copied().flatten().unwrap_or(*p))
        .collect();
    let moved = item
        .through(&points)
        .ok_or_else(|| "it has no points to follow".to_owned())?;
    let degenerate = match &moved {
        SketchItem::Line { from, to, .. } => (to[0] - from[0]).hypot(to[1] - from[1]) < SHORT,
        SketchItem::Arc { radius, .. } => radius.is_nan() || *radius <= SHORT,
        _ => false,
    };
    if degenerate || moved.check().is_err() {
        return Err(match item {
            SketchItem::Arc { .. } => {
                "the points it refers to now fall together, so it has no size; it is drawn \
                 where it was placed"
                    .to_owned()
            }
            _ => "the points it refers to now fall together; it is drawn where it was placed"
                .to_owned(),
        });
    }
    Ok(moved)
}

/// The message of a line's or an arc's point whose reference is not found
/// (mitcad#3323), in words.
pub(super) fn lost_message(item: &SketchItem, i: usize) -> String {
    format!(
        "the point its {} refers to is no longer in the view; it is drawn where it was placed",
        point_words(item, i)
    )
}

/// The message of a line's point whose reference leads back to the line
/// itself (mitcad#6719), in words: a file's, drawn where it was placed.
pub(super) fn loop_message(item: &SketchItem, i: usize) -> String {
    format!(
        "its {} refers back to itself, directly or through other lines; it is drawn where it was \
         placed",
        point_words(item, i)
    )
}

/// Why a reference that leads back to its own item is not taken
/// (mitcad#6719), in words.
pub(super) fn loop_refused(item: &SketchItem, i: usize) -> String {
    format!(
        "its {} would refer back to itself, directly or through other lines: refer it to a point \
         of the model",
        point_words(item, i)
    )
}

/// The message of a hatch with no closed area around its point.
pub(super) const NO_AREA: &str =
    "no closed area lies around its point: the view's edges and lines do not close one there";

/// The curves that bound a view's hatches (view coordinates): its visible
/// edges (lines, arcs and circles as they are, polylines as lines,
/// B-splines as themselves) and its own lines and arcs as they are drawn
/// (`drawn`; texts and hatches bound nothing).
pub(super) fn bounding_curves(edges: &[ViewEdge], drawn: &[SketchItem]) -> Vec<RegionCurve> {
    let mut curves: Vec<Curve2> = Vec::new();
    let line = |a: P2, b: P2, curves: &mut Vec<Curve2>| {
        if (b[0] - a[0]).hypot(b[1] - a[1]) >= SHORT {
            curves.push(Curve2::Line { a, b });
        }
    };
    let arc = |center: P2, radius: f64, start: f64, end: f64| -> Option<Curve2> {
        if radius.is_nan() || radius <= SHORT || start.is_nan() || end.is_nan() || end <= start {
            return None;
        }
        Some(if end - start >= TAU - 1e-9 {
            Curve2::Circle {
                center,
                radius,
                start,
            }
        } else {
            Curve2::Arc {
                center,
                radius,
                start,
                end,
            }
        })
    };
    for edge in edges.iter().filter(|e| e.visible) {
        match &edge.curve {
            ViewCurve::Line(a, b) => line(*a, *b, &mut curves),
            ViewCurve::Arc {
                center,
                radius,
                start,
                end,
            } => curves.extend(arc(*center, *radius, *start, *end)),
            ViewCurve::Polyline(points) => {
                for pair in points.windows(2) {
                    line(pair[0], pair[1], &mut curves);
                }
            }
            ViewCurve::Spline(spline) => {
                let degree = spline.degree as usize;
                if spline.poles.len() > degree
                    && spline.knots.len() == spline.poles.len() + degree + 1
                {
                    curves.push(Curve2::Nurbs(Nurbs {
                        degree,
                        control: spline.poles.clone(),
                        weights: spline.weights.clone(),
                        knots: spline.knots.clone(),
                    }));
                } else {
                    for pair in spline.points.windows(2) {
                        line(pair[0], pair[1], &mut curves);
                    }
                }
            }
        }
    }
    for item in drawn {
        match item {
            SketchItem::Line { from, to, .. } => line(*from, *to, &mut curves),
            SketchItem::Arc {
                center,
                radius,
                start,
                end,
                ..
            } => curves.extend(arc(*center, *radius, *start, *end)),
            SketchItem::Text { .. } | SketchItem::Hatch { .. } => {}
        }
    }
    curves
        .into_iter()
        .enumerate()
        .map(|(i, curve)| RegionCurve::new(EntityUid(i as u32 + 1), curve))
        .collect()
}

/// The closed area of `curves` that `at` lies in (view coordinates): its
/// outline and its holes, the loops to hatch even-odd; None when no area
/// closes around it. `areas` keeps the curves' regions once for every
/// hatch of a view.
pub(super) fn hatch_area(
    curves: &[RegionCurve],
    areas: &mut Option<Vec<mitcad_model::sketch::regions::Region>>,
    at: P2,
) -> Option<Vec<Vec<P2>>> {
    let found = areas.get_or_insert_with(|| regions(curves));
    found
        .iter()
        .filter(|r| {
            r.outline.len() >= 3
                && polygon_contains(&r.outline, at)
                && !r.holes.iter().any(|h| polygon_contains(h, at))
        })
        .min_by(|a, b| a.area.total_cmp(&b.area))
        .map(|r| {
            let mut loops = vec![r.outline.clone()];
            loops.extend(r.holes.iter().cloned());
            loops
        })
}

/// Whether `p` lies in the area [`hatch_area`] found, not in a hole of it
/// (even-odd, as it is hatched).
pub(super) fn in_area(loops: &[Vec<P2>], p: P2) -> bool {
    loops.iter().filter(|l| polygon_contains(l, p)).count() % 2 == 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitcad_model::drawing::ViewEdgeKind;
    use mitcad_model_drawing::annotate::SketchPen;

    fn edge(a: P2, b: P2) -> ViewEdge {
        ViewEdge {
            visible: true,
            kind: ViewEdgeKind::Sharp,
            curve: ViewCurve::Line(a, b),
            source: Some(0),
        }
    }

    fn square(size: f64) -> Vec<ViewEdge> {
        let c = [[0.0, 0.0], [size, 0.0], [size, size], [0.0, size]];
        (0..4).map(|i| edge(c[i], c[(i + 1) % 4])).collect()
    }

    fn line(id: u32, from: P2, to: P2) -> SketchItem {
        SketchItem::Line {
            id,
            from,
            to,
            pen: SketchPen::default(),
            refs: Vec::new(),
            rectangle: None,
        }
    }

    #[test]
    fn a_hatch_fills_the_area_around_its_point_without_its_hole() {
        let mut edges = square(40.0);
        edges.push(ViewEdge {
            visible: true,
            kind: ViewEdgeKind::Sharp,
            curve: ViewCurve::Arc {
                center: [20.0, 20.0],
                radius: 5.0,
                start: 0.0,
                end: TAU,
            },
            source: Some(0),
        });
        // An edge seen end on bounds nothing; a hidden one neither.
        edges.push(edge([3.0, 3.0], [3.0, 3.0]));
        let mut hidden = edge([0.0, 10.0], [40.0, 10.0]);
        hidden.visible = false;
        edges.push(hidden);
        let curves = bounding_curves(&edges, &[]);
        let mut areas = None;
        let loops = hatch_area(&curves, &mut areas, [5.0, 5.0]).expect("the square");
        assert_eq!(loops.len(), 2, "the square and its hole");
        assert!(in_area(&loops, [35.0, 35.0]));
        assert!(!in_area(&loops, [20.0, 20.0]), "in the hole");
        assert!(!in_area(&loops, [50.0, 5.0]), "outside");
        // Inside the hole: the hole's own area.
        let inner = hatch_area(&curves, &mut areas, [20.0, 20.0]).expect("the hole");
        assert_eq!(inner.len(), 1);
        // Outside: nothing.
        assert!(hatch_area(&curves, &mut areas, [50.0, 5.0]).is_none());
    }

    #[test]
    fn drawn_lines_close_an_area_with_the_views_edges() {
        let edges = square(40.0);
        let drawn = [
            line(1, [10.0, 0.0], [10.0, 10.0]),
            line(2, [10.0, 10.0], [0.0, 10.0]),
        ];
        let curves = bounding_curves(&edges, &drawn);
        let mut areas = None;
        let loops = hatch_area(&curves, &mut areas, [5.0, 5.0]).expect("the corner");
        assert_eq!(loops.len(), 1);
        for p in &loops[0] {
            assert!(p[0] <= 10.0 + 1e-9 && p[1] <= 10.0 + 1e-9, "{p:?}");
        }
    }

    #[test]
    fn a_line_follows_its_references_and_breaks_when_they_meet() {
        let mut item = line(1, [0.0, 0.0], [10.0, 0.0]);
        if let SketchItem::Line { refs, .. } = &mut item {
            *refs = vec![
                None,
                Some(serde_json::from_str(r#"{"body": "F2.b0"}"#).unwrap()),
            ];
        }
        let moved = followed(&item, &[None, Some([20.0, 5.0])]).unwrap();
        assert_eq!(moved.points(), [[0.0, 0.0], [20.0, 5.0]]);
        assert!(followed(&item, &[None, Some([0.0, 0.0])]).is_err());
        // Without references: itself, whatever is found.
        let plain = line(2, [0.0, 0.0], [10.0, 0.0]);
        assert_eq!(followed(&plain, &[Some([5.0, 5.0])]).unwrap(), plain);
    }
}
