// SPDX-License-Identifier: MIT
//! A drawing sketch in a view with breaks (mitcad#6318;
//! reference/drawing-annotations.md, "Drawing sketches").
//!
//! A break takes a band out of its view and moves the rest together
//! (`mitcad_model_drawing::clip`). The view's sketches follow it as the
//! view's own lines do: a sketch keeps its true-size coordinates, its
//! curves are cut at the bands ([`pieces`]) and their pieces drawn where
//! the view's map closes the breaks, and what lies inside a band is
//! neither drawn nor hit by a click ([`piece_distance`], [`removed`]).

use std::f64::consts::TAU;

use serde_json::{Value, json};

use mitcad_model::drawing::{ViewCurve, ViewSpline};
use mitcad_model_drawing::P2;
use mitcad_model_drawing::annotate::{SketchItem, SketchPen, lay_out_sketch, sketch_pen};
use mitcad_model_drawing::clip::{ViewMap, beside_bands, polygons_without_bands};
use mitcad_model_drawing::sheet::{Group, Item};

/// A view's map onto its sheet with its sketch's turn, as the
/// `drawing_sketch` query answers it: sheet = place + scale *
/// (closed(turned(p, turn)) - closed(anchor)), `closed` closing the breaks
/// (`breaks`, bands of the view's coordinates along axis 0: x or 1: y,
/// `gap` paper millimetres left of each; empty without breaks).
pub(super) fn map_json(map: &ViewMap, turn: f64) -> Value {
    let breaks: Vec<Value> = map
        .breaks
        .iter()
        .map(|b| json!({"axis": b.axis, "from": b.from, "to": b.to, "gap": b.gap}))
        .collect();
    json!({"scale": map.scale, "anchor": map.anchor, "place": map.place, "turn": turn,
           "breaks": breaks})
}

/// A place on a band's side is beside it, whatever turning a sketch point
/// into its view's coordinates rounds, view millimetres.
const ON_SIDE: f64 = 1e-6;

/// Whether a view point lies inside a part the view's breaks leave out.
pub(super) fn removed(map: &ViewMap, p: P2) -> bool {
    map.breaks
        .iter()
        .any(|b| p[b.axis] > b.from + ON_SIDE && p[b.axis] < b.to - ON_SIDE)
}

/// A sketch's line or arc (view coordinates) as a curve of its view.
fn view_curve(item: &SketchItem) -> Option<ViewCurve> {
    match item {
        SketchItem::Line { from, to, .. } => Some(ViewCurve::Line(*from, *to)),
        SketchItem::Arc {
            center,
            radius,
            start,
            end,
            ..
        } => Some(ViewCurve::Arc {
            center: *center,
            radius: *radius,
            start: *start,
            end: *end,
        }),
        SketchItem::Text { .. } | SketchItem::Hatch { .. } => None,
    }
}

/// What the view's breaks leave of a sketch's line or arc, in view
/// coordinates.
pub(super) fn pieces(item: &SketchItem, map: &ViewMap) -> Vec<ViewCurve> {
    view_curve(item)
        .map(|c| beside_bands(&c, &map.breaks))
        .unwrap_or_default()
}

/// A piece of a curve on the sheet, in the form of the `drawing_sketch`
/// query's curves: a `line`, an `arc` or a `polyline`.
pub(super) fn piece_json(piece: &ViewCurve, map: &ViewMap) -> Value {
    match piece {
        ViewCurve::Line(a, b) => json!({"line": [map.at(*a), map.at(*b)]}),
        ViewCurve::Arc {
            center,
            radius,
            start,
            end,
        } => json!({"arc": {"center": map.at(*center), "radius": radius * map.scale,
                            "start": start, "end": end}}),
        ViewCurve::Polyline(points) | ViewCurve::Spline(ViewSpline { points, .. }) => {
            json!({"polyline": points.iter().map(|p| map.at(*p)).collect::<Vec<P2>>()})
        }
    }
}

/// A sketch's line or arc laid out on the sheet: cut at the view's breaks,
/// as the view's own edges are.
pub(super) fn lay_out_curve(item: &SketchItem, map: &ViewMap, pen: SketchPen) -> Vec<Item> {
    if map.breaks.is_empty() {
        return lay_out_sketch(item, map, 0.0).group.items;
    }
    let pen = sketch_pen(pen);
    let mut group = Group::new("view-sketch");
    for piece in pieces(item, map) {
        match piece {
            ViewCurve::Line(a, b) => group.line(pen, map.at(a), map.at(b)),
            ViewCurve::Arc {
                center,
                radius,
                start,
                end,
            } => group.items.push(Item::Arc {
                pen,
                center: map.at(center),
                radius: radius * map.scale,
                start,
                end,
            }),
            ViewCurve::Polyline(points) | ViewCurve::Spline(ViewSpline { points, .. }) => {
                group.items.push(Item::Polyline {
                    pen,
                    points: points.into_iter().map(|p| map.at(p)).collect(),
                    closed: false,
                });
            }
        }
    }
    group.items
}

/// A hatch's loops with the parts inside the view's breaks taken out.
pub(super) fn loops_beside(loops: Vec<Vec<P2>>, map: &ViewMap) -> Vec<Vec<P2>> {
    if map.breaks.is_empty() {
        return loops;
    }
    let polygons: Vec<(Vec<P2>, ())> = loops.into_iter().map(|l| (l, ())).collect();
    polygons_without_bands(&polygons, &map.breaks)
        .into_iter()
        .map(|(l, ())| l)
        .collect()
}

/// The distance of `s` from the segment from `a` to `b`.
fn segment_distance(s: P2, a: P2, b: P2) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let length = d[0] * d[0] + d[1] * d[1];
    let t = if length > 0.0 {
        (((s[0] - a[0]) * d[0] + (s[1] - a[1]) * d[1]) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (a[0] + t * d[0] - s[0]).hypot(a[1] + t * d[1] - s[1])
}

/// How far the sheet point `s` is from a piece of a curve as the sheet
/// draws it, sheet millimetres.
pub(super) fn piece_distance(piece: &ViewCurve, map: &ViewMap, s: P2) -> f64 {
    match piece {
        ViewCurve::Line(a, b) => segment_distance(s, map.at(*a), map.at(*b)),
        ViewCurve::Arc {
            center,
            radius,
            start,
            end,
        } => {
            let c = map.at(*center);
            let radius = radius * map.scale;
            let toward = (s[1] - c[1]).atan2(s[0] - c[0]);
            if (toward - start).rem_euclid(TAU) <= end - start {
                return ((s[0] - c[0]).hypot(s[1] - c[1]) - radius).abs();
            }
            let from =
                |t: f64| (c[0] + radius * t.cos() - s[0]).hypot(c[1] + radius * t.sin() - s[1]);
            from(*start).min(from(*end))
        }
        ViewCurve::Polyline(points) | ViewCurve::Spline(ViewSpline { points, .. }) => points
            .windows(2)
            .map(|p| segment_distance(s, map.at(p[0]), map.at(p[1])))
            .fold(f64::INFINITY, f64::min),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitcad_model_drawing::clip::Band;

    /// 2:1, 20..50 of x taken out to 6 mm of paper.
    fn broken() -> ViewMap {
        let mut map = ViewMap::new(2.0, [0.0, 0.0], [100.0, 100.0]);
        map.breaks.push(Band {
            axis: 0,
            from: 20.0,
            to: 50.0,
            gap: 6.0,
        });
        map
    }

    #[test]
    fn a_curve_is_measured_where_its_pieces_are_drawn() {
        let map = broken();
        let line = ViewCurve::Line([10.0, 0.0], [60.0, 0.0]);
        let kept = beside_bands(&line, &map.breaks);
        assert_eq!(kept.len(), 2, "{kept:?}");
        let near = |s: P2| {
            kept.iter()
                .map(|p| piece_distance(p, &map, s))
                .fold(f64::INFINITY, f64::min)
        };
        // Before the band 20..40 of the sheet from the anchor, beyond it
        // 46..66; the gap's middle is 3 mm from either.
        assert!((near([130.0, 101.0]) - 1.0).abs() < 1e-9);
        assert!((near([160.0, 102.0]) - 2.0).abs() < 1e-9);
        assert!((near([143.0, 100.0]) - 3.0).abs() < 1e-9);
        // Inside the band nothing is left to hit.
        let inside = ViewCurve::Line([30.0, 0.0], [40.0, 0.0]);
        assert!(beside_bands(&inside, &map.breaks).is_empty());
    }

    #[test]
    fn a_circle_beyond_a_break_stays_an_arc_and_one_across_it_is_cut() {
        let map = broken();
        let circle = |x: f64| ViewCurve::Arc {
            center: [x, 0.0],
            radius: 5.0,
            start: 0.0,
            end: TAU,
        };
        let beyond = beside_bands(&circle(60.0), &map.breaks);
        assert_eq!(beyond, vec![circle(60.0)]);
        // Its centre 60 mm along is 33 mm along with the break closed.
        assert!(piece_distance(&beyond[0], &map, [176.0, 100.0]) < 1e-9);
        // Its half beyond the band, in two runs about where it starts.
        let across = beside_bands(&circle(50.0), &map.breaks);
        assert_eq!(across.len(), 2, "{across:?}");
        for piece in &across {
            assert!(matches!(piece, ViewCurve::Polyline(_)), "{across:?}");
            assert!(piece_distance(piece, &map, [156.0, 100.0]) < 1e-9);
        }
    }
}
