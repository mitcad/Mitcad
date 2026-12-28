// SPDX-License-Identifier: MIT
//! Snap to Grid (mitcad#4137): while a drawing's Snap to Grid is on
//! (`DrawingDefaults::snap_grid`, its step `grid`), the place of what is
//! placed or dragged on its sheets snaps to the nearest point of a grid:
//! - a view's place (its anchor: the component's origin as the view sees
//!   it, a detail's centre), a text and a table on the sheet: the sheet's
//!   grid, through the sheet's origin; an aligned view only along its
//!   parent;
//! - an annotation on a view: its view's grid, of the same step through
//!   the view's place, so that it keeps the grid when the view moves; a
//!   view whose place is on the sheet's grid has its grid on it too. What
//!   snaps is the annotation's placing point
//!   ([`annotate::placing_point`]): a dimension's line under its text, a
//!   leader's text, an angle's arc (its radius in whole steps).
//!
//! With Center Dimension Text on too (mitcad#7441) a linear dimension keeps
//! its text in the middle between its extension lines, and the middle of
//! its line goes to the grid instead ([`center_text`], [`place_centered`],
//! [`move_centered`]).
//!
//! The grid takes the place of dimension spacing (mitcad#1173) while it is
//! on; a leader's drag keeps its 45 degree snap (mitcad#1294), its text
//! moved along the leader to the grid's line across it. The caller (the
//! `drawing_snap` query, `model-api/src/drawing_spacing.rs`) leaves
//! everything as given when placed freely.

use mitcad_vec3::vec2::{add as add2, dot as dot2, norm as len2, perp, scale as mul2, sub as sub2};

use super::P2;
use super::annotate::{
    self, AnnotationType, Frame, LeaderSnap, Seen, ValueText, ViewAnnotation, angle_rays, corner,
    moved, placing_point, unit2, upright_along,
};

/// The value nearest `v` of a grid of `step` through `origin`.
pub fn nearest(v: f64, origin: f64, step: f64) -> f64 {
    origin + ((v - origin) / step).round() * step
}

/// The point of a grid of `step` through `origin` nearest `p`.
pub fn on_grid(p: P2, origin: P2, step: f64) -> P2 {
    [
        nearest(p[0], origin[0], step),
        nearest(p[1], origin[1], step),
    ]
}

/// The place nearest `p` on the line through it along `d` where the line
/// crosses a line of a grid of `step` through `origin` (mitcad#6124): the
/// coordinate that changes most along `d` (x where both change alike) lies
/// on the grid, the other follows the line. `p` itself where `d` has no
/// length.
pub fn slide(p: P2, d: P2, origin: P2, step: f64) -> P2 {
    let k = usize::from(d[1].abs() > d[0].abs() * (1.0 + 1e-9));
    if d[k].abs() < 1e-12 {
        return p;
    }
    let mut to = p;
    to[k] = nearest(p[k], origin[k], step);
    to[1 - k] += (to[k] - p[k]) * d[1 - k] / d[k];
    to
}

/// The drag that takes `place` by about `delta` to the grid point nearest
/// where `delta` takes it, along the `free` axes only (as dragged along
/// the others).
pub fn snap_drag(place: P2, delta: P2, origin: P2, step: f64, free: [bool; 2]) -> P2 {
    let to = add2(place, delta);
    let mut snapped = delta;
    for k in 0..2 {
        if free[k] {
            snapped[k] = nearest(to[k], origin[k], step) - place[k];
        }
    }
    snapped
}

/// An angle's arc radius in whole steps: the nearest multiple of `step`,
/// no less than the 2 mm an arc takes at the least.
pub fn grid_radius(radius: f64, step: f64) -> f64 {
    let least = (2.0 / step).ceil().max(1.0);
    (radius / step).round().max(least) * step
}

/// Whether an annotation has a place of its own that snaps: not a center
/// mark, a centerline, a center pattern or an edge extension, which are
/// drawn where their picks are.
pub fn has_place(kind: AnnotationType) -> bool {
    !matches!(
        kind,
        AnnotationType::CenterMark
            | AnnotationType::Centerline
            | AnnotationType::CenterPattern
            | AnnotationType::EdgeExtension
    )
}

/// A new annotation's placing click `at` (sheet) on the grid of `step`
/// through `origin`: the grid point nearest it; an angle's on the line
/// from its corner through it, at a radius of whole steps.
pub fn snap_place(
    annotation: &ViewAnnotation,
    seen: &[Seen],
    frame: &Frame<'_>,
    at: P2,
    origin: P2,
    step: f64,
) -> P2 {
    if annotation.kind == AnnotationType::Angle {
        if let Ok((c, _, _)) = corner(seen) {
            let c = frame.map.at(c);
            let out = sub2(at, c);
            let r = len2(out);
            if r > 1e-9 {
                return add2(c, mul2(out, grid_radius(r, step) / r));
            }
        }
        return at;
    }
    on_grid(at, origin, step)
}

/// A new linear dimension's text on the grid of `step` through `origin`
/// (mitcad#4276), its line placed ([`annotate::placed_at`]): left in the
/// middle between its extension lines, its text goes along its line to the
/// grid's line across it nearest that middle (a horizontal or a slanted
/// line's to a grid x, an upright one's to a grid y), so that on a line
/// placed on the grid it stands on a grid point. Its text stays where it
/// is when it is already off the middle (placed beyond an extension line),
/// when it is drawn past the line's end for want of room (`value`: its
/// words, as [`moved`] takes them; `frame` lettered with its height), when
/// it is on the grid in the middle already, and when the grid's line
/// nearest the middle lies past an extension line.
pub fn linear_text(
    annotation: &mut ViewAnnotation,
    seen: &[Seen],
    frame: &Frame<'_>,
    value: Option<&ValueText>,
    origin: P2,
    step: f64,
) {
    if annotation.kind != AnnotationType::Linear
        || annotation.text_offset.is_some()
        || seen.len() < 2
        || step <= 0.0
    {
        return;
    }
    let Ok((_, d)) = annotate::linear_axes(annotation.along, annotation.turn, seen) else {
        return;
    };
    // Where its text is drawn now: the middle, or past the line's end.
    let mut drawn = annotation.clone();
    moved(&mut drawn, seen, frame, value, [0.0, 0.0]);
    let [u, v] = drawn.text_offset.unwrap_or([0.0, 0.0]);
    // Half the way between its extension lines, along its line.
    let (pa, pb) = (frame.map.at(seen[0].point()), frame.map.at(seen[1].point()));
    let half = dot2(sub2(pb, pa), d).abs() / 2.0;
    if u.abs() > 1e-9 || half < 1e-9 {
        return;
    }
    let Some(place) = placing_point(&drawn, seen, frame) else {
        return;
    };
    let along = upright_along(d);
    let k = if along[0].abs() >= along[1].abs() {
        0
    } else {
        1
    };
    let t = (nearest(place[k], origin[k], step) - place[k]) / along[k];
    if t.abs() < 1e-9 || t.abs() > half {
        return;
    }
    annotation.text_offset = Some([t, v]);
}

/// A placed annotation's drag `delta` (sheet) snapped to the grid of
/// `step` through `origin`: its placing point to the grid point nearest
/// where the drag takes it; an angle's arc to a radius of whole steps.
/// `value`: a dimension's words, as [`moved`] takes them. None for what
/// has no place of its own.
pub fn snap_move(
    annotation: &ViewAnnotation,
    seen: &[Seen],
    frame: &Frame<'_>,
    value: Option<&ValueText>,
    delta: P2,
    origin: P2,
    step: f64,
) -> Option<P2> {
    if !has_place(annotation.kind) {
        return None;
    }
    // Its offsets as drawn: a drag moves from there.
    let mut start = annotation.clone();
    moved(&mut start, seen, frame, value, [0.0, 0.0]);
    if annotation.kind == AnnotationType::Angle {
        let (_, r1, r2) = angle_rays(annotation, seen).ok()?;
        let middle = unit2(add2(r1, r2));
        let mut dragged = start;
        moved(&mut dragged, seen, frame, value, delta);
        let r = dragged.line_offset?;
        return Some(add2(delta, mul2(middle, grid_radius(r, step) - r)));
    }
    let place = placing_point(&start, seen, frame)?;
    Some(snap_drag(place, delta, origin, step, [true, true]))
}

/// Center Dimension Text (mitcad#7441): a linear dimension's text in the
/// middle between its extension lines, and its line's middle where the way
/// it moves out along, square to the dimension through its picks' middle,
/// crosses the grid's line nearest where it is now ([`slide`]): a
/// horizontal dimension's line on a grid row, an upright one's on a grid
/// column. Along its line the middle is the picks' own, so that it stands
/// on a grid point only where that way passes through one. What is not a
/// linear dimension, or has no direction, stays as it is.
pub fn center_text(
    annotation: &mut ViewAnnotation,
    seen: &[Seen],
    frame: &Frame<'_>,
    origin: P2,
    step: f64,
) {
    if annotation.kind != AnnotationType::Linear || seen.len() < 2 || step <= 0.0 {
        return;
    }
    let Ok((_, d)) = annotate::linear_axes(annotation.along, annotation.turn, seen) else {
        return;
    };
    annotation.text_offset = None;
    let (Some(middle), Some((_, offset))) = (
        placing_point(annotation, seen, frame),
        annotate::line_position(annotation, seen, frame),
    ) else {
        return;
    };
    let n = perp(d);
    let to = slide(middle, n, origin, step);
    annotation.line_offset = Some(offset + dot2(sub2(to, middle), n));
}

/// A linear dimension's placing click `at` (sheet) while Center Dimension
/// Text is on (mitcad#7441), as [`annotate::placed_at`] takes it: its
/// line's middle as [`center_text`] puts it, nearest the click; a click
/// clearly beyond an extension line places the text there, on the nearest
/// grid point, as without it.
pub fn place_centered(
    annotation: &ViewAnnotation,
    seen: &[Seen],
    frame: &Frame<'_>,
    at: P2,
    origin: P2,
    step: f64,
) -> P2 {
    let mut placed = annotation.clone();
    annotate::placed_at(&mut placed, seen, frame, at);
    if placed.text_offset.is_some() {
        let at = on_grid(at, origin, step);
        annotate::placed_at(&mut placed, seen, frame, at);
        if placed.text_offset.is_some() {
            return at;
        }
    }
    center_text(&mut placed, seen, frame, origin, step);
    placing_point(&placed, seen, frame).unwrap_or(at)
}

/// A placed linear dimension's drag `delta` (sheet) while Center Dimension
/// Text is on (mitcad#7441): `annotation` where it goes, its line's middle
/// as [`center_text`] puts it, its text in the middle; a drag that takes
/// the text clearly beyond an extension line keeps it where it is dropped,
/// on the nearest grid point ([`snap_move`]). A text without an offset
/// counts from the middle, also one drawn past the line's end for want of
/// room (`value`, as [`moved`] takes it), which stays drawn there. Returns
/// the drag that puts it there; None, nothing changed, for what is not a
/// linear dimension or has no direction.
pub fn move_centered(
    annotation: &mut ViewAnnotation,
    seen: &[Seen],
    frame: &Frame<'_>,
    value: Option<&ValueText>,
    delta: P2,
    origin: P2,
    step: f64,
) -> Option<P2> {
    if annotation.kind != AnnotationType::Linear || seen.len() < 2 || step <= 0.0 {
        return None;
    }
    let (_, d) = annotate::linear_axes(annotation.along, annotation.turn, seen).ok()?;
    let (_, before) = annotate::line_position(annotation, seen, frame)?;
    // Where a drag takes it, its text from the middle unless it has a place
    // of its own; and whether that is clearly beyond an extension line.
    let dragged = |by: P2| {
        let mut to = annotation.clone();
        moved(&mut to, seen, frame, None, by);
        let u = to.text_offset.map_or(0.0, |t| t[0]);
        (to, annotate::clearly_off(seen, frame, u))
    };
    let (mut to, off) = dragged(delta);
    if off {
        let snapped = snap_move(annotation, seen, frame, value, delta, origin, step)?;
        let (inside, still_off) = dragged(snapped);
        if still_off {
            moved(annotation, seen, frame, value, snapped);
            return Some(snapped);
        }
        to = inside;
    }
    center_text(&mut to, seen, frame, origin, step);
    let across = to.line_offset? - before;
    let along = annotation.text_offset.map_or(0.0, |t| -t[0]);
    *annotation = to;
    Some(add2(mul2(perp(d), across), mul2(upright_along(d), along)))
}

/// A leader's drag snapped to a multiple of 45 degrees
/// ([`annotate::snap_leader`]) with its text moved along the leader to
/// the grid's line across it: a horizontal or a slanted leader's text to
/// a grid x, an upright one's to a grid y. None when the leader does not
/// snap to an angle, or would not keep its angle so (then the angle's
/// snap alone).
pub fn snap_leader(
    annotation: &ViewAnnotation,
    seen: &[Seen],
    frame: &Frame<'_>,
    cells: &[String],
    delta: P2,
    origin: P2,
    step: f64,
) -> Option<LeaderSnap> {
    let angled = annotate::snap_leader(annotation, seen, frame, cells, delta)?;
    let mut start = annotation.clone();
    moved(&mut start, seen, frame, None, [0.0, 0.0]);
    let place = add2(placing_point(&start, seen, frame)?, angled.to);
    let a = angled.angle.to_radians();
    let ray = [a.cos(), a.sin()];
    let k = if ray[0].abs() > 1e-6 { 0 } else { 1 };
    let t = (nearest(place[k], origin[k], step) - place[k]) / ray[k];
    let to = add2(angled.to, mul2(ray, t));
    let check = annotate::snap_leader(annotation, seen, frame, cells, to)?;
    (len2(sub2(check.to, to)) < 1e-6 && (check.angle - angled.angle).abs() < 1e-6).then_some(
        LeaderSnap {
            to,
            angle: angled.angle,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn a_point_goes_to_the_nearest_grid_point_through_its_origin() {
        assert_eq!(on_grid([12.4, -7.6], [0.0, 0.0], 5.0), [10.0, -10.0]);
        // A view's grid through its place.
        let p = on_grid([12.4, 13.0], [101.0, 98.5], 5.0);
        assert!(near(p[0], 11.0) && near(p[1], 13.5), "{p:?}");
        assert!(near(nearest(2.6, 0.0, 1.0), 3.0));
        assert!(near(nearest(0.24, 0.0, 0.5), 0.0));
    }

    #[test]
    fn a_drag_lands_its_place_on_the_grid_along_the_free_axes() {
        // A view at (101, 52) dragged by (13, 7): its place to (115, 60).
        let d = snap_drag([101.0, 52.0], [13.0, 7.0], [0.0, 0.0], 5.0, [true, true]);
        assert!(near(d[0], 14.0) && near(d[1], 8.0), "{d:?}");
        // An aligned view moves along its parent only: its y as dragged.
        let d = snap_drag([101.0, 52.0], [13.0, 7.0], [0.0, 0.0], 5.0, [true, false]);
        assert!(near(d[0], 14.0) && near(d[1], 7.0), "{d:?}");
    }

    #[test]
    fn an_arc_radius_takes_whole_steps() {
        assert!(near(grid_radius(12.4, 5.0), 10.0));
        assert!(near(grid_radius(13.0, 5.0), 15.0));
        // Never less than one step, nor than an arc's 2 mm.
        assert!(near(grid_radius(0.3, 5.0), 5.0));
        assert!(near(grid_radius(0.3, 1.0), 2.0));
    }

    /// A horizontal dimension of a view at (100, 100), 1:1, between
    /// upright edges at `xa` and `xb` (view), placed through `at`.
    fn linear(xa: f64, xb: f64, at: P2) -> Option<P2> {
        use crate::clip::ViewMap;
        use crate::compose::Bounds;
        let map = ViewMap::new(1.0, [0.0, 0.0], [100.0, 100.0]);
        let mut view_box = Bounds::empty();
        view_box.add([100.0, 100.0]);
        view_box.add([140.0, 120.0]);
        let frame = Frame {
            map: &map,
            view_box,
            text: mitcad_model::internal::drawing::DIMENSION_TEXT,
            standard: crate::Standard::Iso,
            separator: crate::DecimalSeparator::Point,
            extension_gap: crate::compose::EXTENSION_GAP,
            marks: &[],
        };
        let seen = [
            Seen::Line([xa, 0.0], [xa, 20.0]),
            Seen::Line([xb, 0.0], [xb, 20.0]),
        ];
        let mut d = ViewAnnotation::new(1, AnnotationType::Linear, Vec::new());
        d.along = Some(annotate::Along::Horizontal);
        annotate::placed_at(&mut d, &seen, &frame, at);
        linear_text(&mut d, &seen, &frame, None, [100.0, 100.0], 5.0);
        placing_point(&d, &seen, &frame)
    }

    #[test]
    fn a_new_linear_dimensions_text_goes_to_the_grid_nearest_its_middle() {
        // Extension lines at 100 and 127: the middle 113.5, the text to 115
        // on the line through the click (140, on the grid).
        let text = linear(0.0, 27.0, [113.5, 140.0]).unwrap();
        assert!(near(text[0], 115.0) && near(text[1], 140.0), "{text:?}");
        // In the middle on the grid already: left in the middle.
        let text = linear(0.0, 30.0, [110.0, 140.0]).unwrap();
        assert!(near(text[0], 115.0), "{text:?}");
        // The grid's line nearest the middle (102.5 to 105) past an
        // extension line (101 to 104): left in the middle.
        let text = linear(1.0, 4.0, [102.5, 140.0]).unwrap();
        assert!(near(text[0], 102.5), "{text:?}");
        // Placed beyond an extension line: where it was placed.
        let text = linear(0.0, 27.0, [160.0, 140.0]).unwrap();
        assert!(near(text[0], 160.0), "{text:?}");
    }

    #[test]
    fn center_dimension_text_puts_a_lines_middle_on_the_grid_at_any_angle() {
        use crate::clip::ViewMap;
        use crate::compose::Bounds;
        let map = ViewMap::new(1.0, [0.0, 0.0], [100.0, 100.0]);
        let mut view_box = Bounds::empty();
        view_box.add([100.0, 100.0]);
        view_box.add([140.0, 120.0]);
        let frame = Frame {
            map: &map,
            view_box,
            text: mitcad_model::internal::drawing::DIMENSION_TEXT,
            standard: crate::Standard::Iso,
            separator: crate::DecimalSeparator::Point,
            extension_gap: crate::compose::EXTENSION_GAP,
            marks: &[],
        };
        let origin = [100.0, 100.0];
        // Across, up, and slanted: their picks' middle off the grid.
        for (a, b, along) in [
            ([0.0, 3.0], [27.0, 3.0], annotate::Along::Horizontal),
            ([3.0, 0.0], [3.0, 17.0], annotate::Along::Vertical),
            ([0.0, 0.0], [31.0, 12.0], annotate::Along::Aligned),
        ] {
            let seen = [Seen::Point(a), Seen::Point(b)];
            let mut annotation = ViewAnnotation::new(1, AnnotationType::Linear, Vec::new());
            annotation.along = Some(along);
            let (_, d) = annotate::linear_axes(annotation.along, None, &seen).unwrap();
            let n = perp(d);
            let k = usize::from(n[1].abs() > n[0].abs());
            let middle = map.at(mul2(add2(a, b), 0.5));
            // Clicked `out` from the picks and 3 mm off the middle.
            let placed = |out: f64| {
                let at = add2(middle, add2(mul2(n, out), mul2(d, 3.0)));
                let to = place_centered(&annotation, &seen, &frame, at, origin, 5.0);
                let mut placed = annotation.clone();
                annotate::placed_at(&mut placed, &seen, &frame, to);
                assert_eq!(placed.text_offset, None, "{along:?}");
                let place = placing_point(&placed, &seen, &frame).unwrap();
                let row = (place[k] - origin[k]) / 5.0;
                assert!((row - row.round()).abs() < 1e-9, "{along:?} {place:?}");
                assert!(near(dot2(sub2(place, middle), d), 0.0), "{along:?}");
                let offset = placed.line_offset.unwrap();
                assert!((offset - out).abs() <= 2.5 / n[k].abs() + 1e-9, "{offset}");
                (placed, offset)
            };
            // One after another a grid step apart: evenly spaced.
            let row = 5.0 / n[k].abs();
            let (first, near_one) = placed(12.3);
            let (_, next) = placed(12.3 + row);
            let (_, far) = placed(12.3 + 2.0 * row);
            assert!(near(next - near_one, row) && near(far - next, row));

            // Dragged from a text moved off the middle: back in it, on the
            // grid's line nearest; the drag answered takes it there.
            let mut dragged = first.clone();
            dragged.text_offset = Some([4.0, 0.0]);
            let mut moved_by = dragged.clone();
            let delta = add2(mul2(n, 6.4), mul2(d, 2.0));
            let to = move_centered(&mut dragged, &seen, &frame, None, delta, origin, 5.0).unwrap();
            assert_eq!(dragged.text_offset, None, "{along:?}");
            let place = placing_point(&dragged, &seen, &frame).unwrap();
            assert!(near(nearest(place[k], origin[k], 5.0), place[k]));
            moved(&mut moved_by, &seen, &frame, None, to);
            assert!(near(
                moved_by.line_offset.unwrap(),
                dragged.line_offset.unwrap()
            ));
            assert!(near(moved_by.text_offset.unwrap()[0], 0.0));

            // Dragged clearly beyond an extension line: kept there, on the
            // grid point its drop snaps to.
            let mut beyond = first.clone();
            let delta = mul2(d, 40.0);
            let dropped = snap_move(&first, &seen, &frame, None, delta, origin, 5.0);
            let to = move_centered(&mut beyond, &seen, &frame, None, delta, origin, 5.0);
            assert_eq!(to, dropped, "{along:?}");
            assert!(beyond.text_offset.unwrap()[0].abs() > 30.0, "{beyond:?}");
        }
    }

    #[test]
    fn center_lines_have_no_place_of_their_own() {
        assert!(!has_place(AnnotationType::CenterMark));
        assert!(!has_place(AnnotationType::EdgeExtension));
        assert!(has_place(AnnotationType::Balloon));
        assert!(has_place(AnnotationType::PartsList));
    }
}
