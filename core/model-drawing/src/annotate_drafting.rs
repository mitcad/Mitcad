// SPDX-License-Identifier: MIT
//! The sheets' dimension drawing for the 2D drafting (mitcad#4745): a
//! drafting dimension ([`DimInput`]) laid out by [`lay_out`] as a sheet's
//! dimension of a view at `paper_per_unit` paper millimetres per drawing
//! unit, and given back in the drawing's coordinates ([`Drawn`]). So a
//! dimension of the drafting and one of a sheet look the same (one source
//! of the dimensioning standards: ISO's texts along their lines, ASME's
//! horizontal). An arc length dimension, which the sheets do not have, is
//! drawn here in the same manner: its arc concentric with the arc
//! measured, extension lines along its ends' radii, an arrow at each end,
//! the value over the arc's middle.
//!
//! The dimension's own sizes (DIMASZ, DIMGAP, DIMEXE in paper
//! millimetres) are in force while it is laid out
//! ([`with_dimension_sizes`]), in place of the sheets' standard sizes. A
//! text moved from its place (an angle's, an ordinate's) is drawn with its
//! middle where it was moved to; an oblique linear dimension (DXF 52) has
//! its extension lines at its angle through the points measured, its
//! dimension line where they cross it.
//!
//! [`install`] gives it to the drafting ([`layout::install`]); the model's
//! API installs it before its first command or query.

use std::f64::consts::TAU;

use mitcad_model::drafting::dimension::layout;
use mitcad_model::drafting::{
    DimInput, DimShape, DimValue, Drawn, DrawnArc, DrawnText, TextAnchor,
};

use super::{
    Along, Anchor, AnnotationType, Bounds, Frame, Group, Item, Seen, ValueText, ViewAnnotation,
    add2, arrow, arrow_length, dot2, extension_beyond, lay_out, len2, mid, mul2, perp,
    place_sector, reach_along, sub2, text_gap, unit2, upright, upright_along,
};
use crate::clip::ViewMap;
use crate::compose::{DimensionSizes, with_dimension_sizes};
use crate::sheet::{TextFace, text_width_in};
// The sheets' own sizes, for the tests.
#[cfg(test)]
use super::{ARROW_LENGTH, EXTENSION_BEYOND, TEXT_GAP};
use crate::{DecimalSeparator, P2, Standard};

/// Gives the drafting this layout (once; later calls change nothing).
pub fn install() {
    layout::install(lay_out_drafting);
}

/// A drafting dimension's value as the sheets' layout writes it.
fn words(value: &DimValue) -> ValueText {
    ValueText {
        text: value.text(),
        main: value.main.clone(),
        upper: value.upper.clone(),
        lower: value.lower.clone(),
        brackets: false,
        after: value.after.clone(),
        outline: false,
    }
}

/// A drafting dimension laid out as a sheet's dimension: None where its
/// points make none (an angle of parallel lines) or its scale is none.
pub fn lay_out_drafting(input: &DimInput) -> Option<Drawn> {
    let sizes = DimensionSizes {
        arrow: input.arrow_size,
        text_gap: input.text_gap,
        extension_beyond: input.extension_beyond,
    };
    with_dimension_sizes(sizes, || lay_out_sized(input))
}

/// [`lay_out_drafting`] with the dimension's sizes in force.
fn lay_out_sized(input: &DimInput) -> Option<Drawn> {
    let scale = input.paper_per_unit;
    if !(scale.is_finite() && scale > 0.0) {
        return None;
    }
    let map = ViewMap::new(scale, [0.0, 0.0], [0.0, 0.0]);
    let frame = Frame {
        map: &map,
        view_box: Bounds::empty(),
        text: input.text_height.max(1e-6),
        standard: if input.horizontal_text {
            Standard::Asme
        } else {
            Standard::Iso
        },
        separator: if input.comma {
            DecimalSeparator::Comma
        } else {
            DecimalSeparator::Point
        },
        extension_gap: input.extension_gap.max(0.0),
        marks: &[],
    };
    let words = words(&input.value);
    let sheet = |p: P2| map.at(p);
    let group = match &input.shape {
        DimShape::Linear {
            a,
            b,
            line_at,
            angle,
        } => {
            let seen = [Seen::Point(*a), Seen::Point(*b)];
            let mut annotation = ViewAnnotation::new(0, AnnotationType::Linear, Vec::new());
            annotation.along = Some(Along::Horizontal);
            annotation.turn = Some(angle.to_degrees());
            let d = [angle.cos(), angle.sin()];
            let n = perp(d);
            let middle = mid(sheet(*a), sheet(*b));
            let c = dot2(sub2(sheet(*line_at), middle), n);
            annotation.line_offset = Some(c);
            if let Some(at) = input.text_at {
                // Its text's middle where it was moved to: along the line,
                // and across it off the line.
                let at = sheet(at);
                let on_line = add2(middle, mul2(n, c));
                let along = upright_along(d);
                let u = dot2(sub2(at, on_line), along);
                let v = if frame.standard.unidirectional() {
                    dot2(sub2(at, on_line), perp(along))
                } else {
                    dot2(sub2(at, on_line), perp(along)) - frame.text / 2.0 - text_gap()
                };
                annotation.text_offset = Some([u, v]);
            }
            lay_out(&annotation, &seen, &frame, Some(&words), &[])
                .ok()?
                .group
        }
        DimShape::Angular {
            first,
            second,
            arc_at,
        } => {
            let seen = [
                Seen::Line(first[0], first[1]),
                Seen::Line(second[0], second[1]),
            ];
            let mut annotation = ViewAnnotation::new(0, AnnotationType::Angle, Vec::new());
            let (corner, _, _) = super::corner(&seen).ok()?;
            let at = sheet(*arc_at);
            annotation.line_offset = Some(len2(sub2(at, sheet(corner))).max(1e-6));
            place_sector(&mut annotation, &seen, &frame, at);
            let mut group = lay_out(&annotation, &seen, &frame, Some(&words), &[])
                .ok()?
                .group;
            if let Some(to) = input.text_at {
                move_text(&mut group, sheet(to));
            }
            group
        }
        DimShape::Round {
            center,
            radius,
            diameter,
        } => {
            let seen = [Seen::Circle {
                center: *center,
                radius: *radius,
                end_on: true,
                across: [1.0, 0.0],
                arc: None,
            }];
            let kind = if *diameter {
                AnnotationType::Diameter
            } else {
                AnnotationType::Radius
            };
            let mut annotation = ViewAnnotation::new(0, kind, Vec::new());
            if let Some(at) = input.text_at {
                annotation.text_offset = Some(sub2(sheet(at), sheet(*center)));
            }
            lay_out(&annotation, &seen, &frame, Some(&words), &[])
                .ok()?
                .group
        }
        DimShape::Ordinate {
            origin,
            feature,
            leader_end,
            x,
        } => {
            let seen = [Seen::Point(*origin), Seen::Point(*feature)];
            let mut annotation = ViewAnnotation::new(0, AnnotationType::Ordinate, Vec::new());
            // Along x the leader runs along y, and the other way.
            annotation.along = Some(if *x {
                Along::Horizontal
            } else {
                Along::Vertical
            });
            let n = if *x { [0.0, 1.0] } else { [1.0, 0.0] };
            annotation.line_offset = Some(dot2(sub2(sheet(*leader_end), sheet(*origin)), n));
            let mut group = lay_out(&annotation, &seen, &frame, Some(&words), &[])
                .ok()?
                .group;
            if let Some(to) = input.text_at {
                move_text(&mut group, sheet(to));
            }
            group
        }
        DimShape::ArcLength {
            center,
            from,
            to,
            arc_at,
        } => arc_length(
            sheet(*center),
            sheet(*from),
            sheet(*to),
            sheet(*arc_at),
            input.text_at.map(sheet),
            &frame,
            &words,
        )?,
    };
    let mut drawn = drawn_of(&group, scale);
    if let DimShape::Linear { a, b, angle, .. } = &input.shape
        && input.oblique.abs() > 1e-12
    {
        oblique(&mut drawn, *a, *b, *angle, input.oblique);
    }
    Some(drawn)
}

/// A text item's middle: its box's middle by its anchor, width and height.
fn text_middle(at: P2, height: f64, angle: f64, anchor: Anchor, text: &str, face: TextFace) -> P2 {
    let along = [angle.cos(), angle.sin()];
    let up = [-angle.sin(), angle.cos()];
    let width = text
        .split('\n')
        .map(|line| text_width_in(line, height, face))
        .fold(0.0, f64::max);
    let shift = match anchor {
        Anchor::Start => width / 2.0,
        Anchor::Middle => 0.0,
        Anchor::End => -width / 2.0,
    };
    add2(add2(at, mul2(along, shift)), mul2(up, height / 2.0))
}

/// Moves a group's texts (its value, with a stacked tolerance) so that
/// the first one's middle is at `to` (sheet mm): a text moved from its
/// place.
fn move_text(group: &mut Group, to: P2) {
    let Some(middle) = group.items.iter().find_map(|item| match item {
        Item::Text {
            at,
            height,
            angle,
            anchor,
            text,
            face,
        } => Some(text_middle(*at, *height, *angle, *anchor, text, *face)),
        _ => None,
    }) else {
        return;
    };
    let by = sub2(to, middle);
    for item in &mut group.items {
        if let Item::Text { at, .. } = item {
            *at = add2(*at, by);
        }
    }
}

/// A linear dimension made oblique (DXF 52, `oblique` radians from its
/// line, which runs at `angle`): its extension lines (the lines square to
/// its line) turned about the points measured `a` and `b` to the oblique
/// direction, and the rest (its line, arrows and text) moved along its
/// line with their feet, where the turned extension lines cross it.
fn oblique(drawn: &mut Drawn, a: P2, b: P2, angle: f64, oblique: f64) {
    let d = [angle.cos(), angle.sin()];
    let n = perp(d);
    let e = [(angle + oblique).cos(), (angle + oblique).sin()];
    let en = dot2(e, n);
    if en.abs() < 1e-6 {
        return;
    }
    // Along the line per unit across it.
    let k = dot2(e, d) / en;
    let ua = dot2(a, d);
    let ub = dot2(b, d);
    // The line's level across, from the lines along it.
    let Some(level) = drawn
        .lines
        .iter()
        .find(|[p, q]| {
            let v = sub2(*q, *p);
            len2(v) > 1e-12 && dot2(unit2(v), n).abs() < 1e-9
        })
        .map(|[p, _]| dot2(*p, n))
    else {
        return;
    };
    let shift_a = (level - dot2(a, n)) * k;
    let shift_b = (level - dot2(b, n)) * k;
    // The shift along the line at a point: from its foot at a's to b's.
    let shift = |p: P2| -> P2 {
        let u = dot2(p, d);
        let t = if (ub - ua).abs() > 1e-12 {
            (u - ua) / (ub - ua)
        } else {
            0.0
        };
        add2(p, mul2(d, shift_a + (shift_b - shift_a) * t))
    };
    for line in &mut drawn.lines {
        let v = sub2(line[1], line[0]);
        let square = len2(v) > 1e-12 && dot2(unit2(v), d).abs() < 1e-9;
        if square {
            // An extension line: turned about its point measured.
            let at = dot2(line[0], d);
            let from = if (at - ua).abs() <= (at - ub).abs() {
                a
            } else {
                b
            };
            for p in line.iter_mut() {
                let across = dot2(sub2(*p, from), n);
                *p = add2(*p, mul2(d, across * k));
            }
        } else {
            for p in line.iter_mut() {
                *p = shift(*p);
            }
        }
    }
    for fill in &mut drawn.fills {
        for p in fill.iter_mut() {
            *p = shift(*p);
        }
    }
    for t in &mut drawn.texts {
        t.at = shift(t.at);
    }
}

/// An arc length dimension on the sheet: its arc about `c` through
/// `arc_at`, counter-clockwise from the radius through `from` to the one
/// through `to`.
fn arc_length(
    c: P2,
    from: P2,
    to: P2,
    arc_at: P2,
    text_at: Option<P2>,
    frame: &Frame<'_>,
    words: &ValueText,
) -> Option<Group> {
    let radius = len2(sub2(arc_at, c));
    if radius <= 1e-9 || len2(sub2(from, c)) <= 1e-9 || len2(sub2(to, c)) <= 1e-9 {
        return None;
    }
    let a1 = (from[1] - c[1]).atan2(from[0] - c[0]);
    let a2 = (to[1] - c[1]).atan2(to[0] - c[0]);
    let mut sweep = (a2 - a1).rem_euclid(TAU);
    if sweep <= 1e-12 {
        sweep = TAU;
    }
    let mut g = Group::new("dimension");
    g.items.push(Item::Arc {
        pen: super::Pen::Thin,
        center: c,
        radius,
        start: a1,
        end: a1 + sweep,
    });
    let dir = |t: f64| [t.cos(), t.sin()];
    // Extension lines along the ends' radii, from the drawing's gap off
    // the arc measured to past the dimension arc.
    let gap = frame.extension_gap;
    for end in [from, to] {
        let reach = len2(sub2(end, c));
        let out = unit2(sub2(end, c));
        if radius > reach + gap {
            g.line(
                super::Pen::Thin,
                add2(c, mul2(out, reach + gap)),
                add2(c, mul2(out, radius + extension_beyond())),
            );
        } else if radius < reach - gap {
            g.line(
                super::Pen::Thin,
                add2(c, mul2(out, reach - gap)),
                add2(c, mul2(out, (radius - extension_beyond()).max(0.0))),
            );
        }
    }
    // An arrow at each end of the arc, pointing out along it; outside,
    // pointing in, where the arc is too short for both.
    let (s1, s2) = (dir(a1), dir(a1 + sweep));
    let tip1 = add2(c, mul2(s1, radius));
    let tip2 = add2(c, mul2(s2, radius));
    let back1 = [s1[1], -s1[0]];
    let back2 = [-s2[1], s2[0]];
    if radius * sweep < 2.0 * arrow_length() + 1.0 {
        arrow(&mut g, tip1, mul2(back1, -1.0));
        arrow(&mut g, tip2, mul2(back2, -1.0));
    } else {
        arrow(&mut g, tip1, back1);
        arrow(&mut g, tip2, back2);
    }
    // The value over the arc's middle, or where it was moved to.
    let middle = a1 + sweep / 2.0;
    let out = dir(middle);
    let h = frame.text;
    if frame.standard.unidirectional() {
        let (half, _) = words.half_box(h);
        let at = text_at.unwrap_or_else(|| {
            add2(
                add2(c, mul2(out, radius)),
                mul2(out, reach_along(out, half) + text_gap()),
            )
        });
        words.write_level(&mut g, at, h);
    } else {
        let angle = upright(perp(out));
        let up = [-angle.sin(), angle.cos()];
        let on_arc = add2(c, mul2(out, radius));
        let at = match text_at {
            Some(t) => sub2(t, mul2(up, h / 2.0)),
            None if dot2(up, out) >= 0.0 => add2(on_arc, mul2(up, text_gap())),
            None => add2(on_arc, mul2(up, -(text_gap() + h))),
        };
        words.write(&mut g, at, angle, Anchor::Middle, h);
    }
    Some(g)
}

/// What a sheet's group draws, in the drawing's coordinates (`scale`
/// paper mm to a drawing unit).
fn drawn_of(group: &Group, scale: f64) -> Drawn {
    let back = |p: P2| [p[0] / scale, p[1] / scale];
    let mut out = Drawn::default();
    for item in &group.items {
        match item {
            Item::Line { a, b, .. } => out.lines.push([back(*a), back(*b)]),
            Item::Arc {
                center,
                radius,
                start,
                end,
                ..
            } => out.arcs.push(DrawnArc {
                center: back(*center),
                radius: radius / scale,
                start: *start,
                end: *end,
            }),
            Item::Polyline { points, closed, .. } => {
                for pair in points.windows(2) {
                    out.lines.push([back(pair[0]), back(pair[1])]);
                }
                if *closed && points.len() > 2 {
                    out.lines
                        .push([back(points[points.len() - 1]), back(points[0])]);
                }
            }
            Item::Fill { points } => out.fills.push(points.iter().map(|p| back(*p)).collect()),
            Item::Text {
                at,
                height,
                angle,
                anchor,
                text,
                ..
            } => out.texts.push(DrawnText {
                at: back(*at),
                height: height / scale,
                angle: *angle,
                anchor: match anchor {
                    Anchor::Start => TextAnchor::Start,
                    Anchor::Middle => TextAnchor::Middle,
                    Anchor::End => TextAnchor::End,
                },
                text: text.clone(),
            }),
            Item::Shade { .. } | Item::Image { .. } => {}
        }
    }
    out
}

#[cfg(test)]
#[path = "annotate_drafting_tests.rs"]
mod tests;
