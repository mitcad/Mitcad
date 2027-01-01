// SPDX-License-Identifier: MIT
//! Inspection balloons and fiducials laid out, and where an inspection
//! table is filled in by hand (mitcad#6963): an item's number in a hexagon
//! on a short leader from the annotation it numbers, or in a triangle
//! placed freely; and the form fields of a table's blank cells and its
//! final sign-off row. The table itself is laid out as every other
//! ([`super::tables::lay_out_table`]). The definitions are the model's
//! (`mitcad_model::drawing::inspection_def`), as is the zone a fiducial is
//! in (`DrawingSheet::zone_at`).

use std::f64::consts::PI;

use mitcad_vec3::vec2::{add as add2, norm as len2, scale as mul2, sub as sub2};

use super::P2;
use super::annotate::{Laid, group_bounds, unit2};
use super::compose::Bounds;
use super::inspection_def::SIGN_OFF_LABELS;
use super::sheet::{Anchor, FieldKind, FormField, Group, Item, Pen, text_width};
use super::tables::{TableCells, footer_label_room};

/// A new balloon's leader, paper mm: from its annotation's text to the
/// hexagon.
const LEADER: f64 = 4.0;
/// The paper around a number in its hexagon or triangle, mm at letters
/// 3.5 mm high.
const MARGIN: f64 = 0.9;
/// The letters' height the margins are for, mm.
const USUAL: f64 = 3.5;

/// The radius of a hexagon's corners about a number `h` high: its flat
/// sides above and below the number, its corners beside it.
fn hexagon_radius(number: &str, h: f64) -> f64 {
    let margin = MARGIN * h / USUAL;
    let half_width = text_width(number, h) / 2.0 + margin;
    // Its slanted sides pass the number's corners, half its height off the
    // middle; never smaller than a one-figure balloon looks right with.
    (half_width + h / 2.0 / 3f64.sqrt()).max((h / 2.0 + margin) / (PI / 6.0).cos())
}

/// The distance from a hexagon's middle to its side along a direction.
fn hexagon_reach(radius: f64, d: P2) -> f64 {
    let sixth = PI / 3.0;
    let off = d[1].atan2(d[0]).rem_euclid(sixth) - sixth / 2.0;
    radius * (sixth / 2.0).cos() / off.cos()
}

/// What an inspection balloon stands beside: the box of its annotation's
/// texts (of all it draws when it writes none) and the direction square to
/// them, upward as they read. None for a group that draws nothing.
pub fn target(group: &Group) -> Option<(Bounds, P2)> {
    let mut texts = Group::new("text");
    texts.items = group
        .items
        .iter()
        .filter(|i| matches!(i, Item::Text { .. }))
        .cloned()
        .collect();
    let up = texts
        .items
        .first()
        .and_then(|i| match i {
            Item::Text { angle, .. } => Some([-angle.sin(), angle.cos()]),
            _ => None,
        })
        .unwrap_or([0.0, 1.0]);
    let own = group_bounds(&texts);
    let bounds = if own.is_empty() {
        group_bounds(group)
    } else {
        own
    };
    (!bounds.is_empty()).then_some((bounds, up))
}

/// A box's point nearest to `p`.
fn nearest(b: &Bounds, p: P2) -> P2 {
    [
        p[0].clamp(b.min[0], b.max[0]),
        p[1].clamp(b.min[1], b.max[1]),
    ]
}

/// Whether two boxes share an area.
fn overlap(a: &Bounds, b: &Bounds) -> bool {
    (0..2).all(|k| a.min[k] < b.max[k] && b.min[k] < a.max[k])
}

/// Where a new balloon goes: its middle from the middle of its
/// annotation's box, a short leader away square to the annotation's text,
/// or turned from there by eighths of a turn until it is clear of the
/// `taken` boxes (the sheet's other texts and balloons). Over the text when
/// there is no clear side.
pub fn new_offset(target: &Bounds, up: P2, item: u32, h: f64, taken: &[Bounds]) -> P2 {
    let radius = hexagon_radius(&item.to_string(), h);
    let middle = target.center();
    let half = [target.width() / 2.0, target.height() / 2.0];
    let place = |eighths: i32| {
        let turn = f64::from(eighths) * PI / 4.0;
        let (s, c) = turn.sin_cos();
        let d = [up[0] * c - up[1] * s, up[0] * s + up[1] * c];
        // Out of the box that way, then the leader and the hexagon.
        let out = |k: usize| {
            if d[k].abs() < 1e-9 {
                f64::INFINITY
            } else {
                half[k] / d[k].abs()
            }
        };
        mul2(d, out(0).min(out(1)) + LEADER + radius)
    };
    let clear = |offset: P2| {
        let at = add2(middle, offset);
        let own = Bounds {
            min: [at[0] - radius, at[1] - radius],
            max: [at[0] + radius, at[1] + radius],
        };
        !taken.iter().any(|b| overlap(&own, b))
    };
    [0, 1, -1, 2, -2, 3, -3, 4]
        .into_iter()
        .map(place)
        .find(|offset| clear(*offset))
        .unwrap_or_else(|| place(0))
}

/// An inspection balloon: its item's number `h` high in a hexagon at
/// `offset` from the middle of its annotation's box, on a leader from the
/// box's nearest point (none where the hexagon reaches the box).
pub fn balloon(id: u32, item: u32, target: &Bounds, offset: P2, h: f64) -> Laid {
    let mut g = Group::new("inspection-balloon");
    g.id = Some(format!("A{id}"));
    let number = item.to_string();
    let radius = hexagon_radius(&number, h);
    let at = add2(target.center(), offset);
    let corner = |k: usize| {
        let a = k as f64 * PI / 3.0;
        [at[0] + radius * a.cos(), at[1] + radius * a.sin()]
    };
    g.items.push(Item::Polyline {
        pen: Pen::Thin,
        points: (0..6).map(corner).collect(),
        closed: true,
    });
    g.text([at[0], at[1] - h / 2.0], h, 0.0, Anchor::Middle, number);
    let tip = nearest(target, at);
    let towards = sub2(tip, at);
    if len2(towards) > 1e-9 {
        let d = unit2(towards);
        let reach = hexagon_reach(radius, d);
        if len2(towards) > reach + 0.2 {
            g.line(Pen::Thin, tip, add2(at, mul2(d, reach)));
        }
    }
    let bounds = group_bounds(&g);
    Laid {
        group: g,
        bounds,
        ends: None,
        text_box: None,
    }
}

/// A fiducial: its item's number `h` high in a triangle about `at`.
pub fn fiducial(id: u32, item: u32, at: P2, h: f64) -> Laid {
    let mut g = Group::new("fiducial");
    g.id = Some(format!("A{id}"));
    let number = item.to_string();
    let margin = MARGIN * h / USUAL;
    // About its middle its base is half its radius down; the number stands
    // on the base, its upper corners inside the slanted sides.
    let radius =
        (h + 2.0 * margin + 3f64.sqrt() * (text_width(&number, h) / 2.0 + margin / 2.0)) / 1.5;
    let corner = |k: usize| {
        let a = PI / 2.0 + k as f64 * 2.0 * PI / 3.0;
        [at[0] + radius * a.cos(), at[1] + radius * a.sin()]
    };
    g.items.push(Item::Polyline {
        pen: Pen::Thin,
        points: (0..3).map(corner).collect(),
        closed: true,
    });
    g.text(
        [at[0], at[1] - radius / 2.0 + margin],
        h,
        0.0,
        Anchor::Middle,
        number,
    );
    let bounds = group_bounds(&g);
    Laid {
        group: g,
        bounds,
        ends: None,
        text_box: None,
    }
}

/// How far a form field stays inside its cell, mm: the cell's lines show
/// round it.
const FIELD_INSET: f64 = 0.4;

/// The form fields of an inspection table (mitcad#6963): one over each of
/// its `blank` cells (the row, the column and the field's name), and one
/// over the room under each label of its final sign-off row, the last one
/// for a signature. `height`: the letters' height of the table's texts.
pub fn form_fields(
    cells: &TableCells,
    blank: &[(usize, usize, String)],
    height: f64,
    scale: f64,
) -> Vec<FormField> {
    let field = |name: String, kind: FieldKind, [min, max]: [P2; 2]| FormField {
        name,
        kind,
        min: add2(min, [FIELD_INSET; 2]),
        max: sub2(max, [FIELD_INSET; 2]),
        height,
    };
    let rows = blank.iter().filter_map(|(row, column, name)| {
        let cell = cells.rows.get(*row)?.get(*column)?;
        Some(field(name.clone(), FieldKind::Text, *cell))
    });
    let sign_off =
        SIGN_OFF_LABELS
            .iter()
            .zip(&cells.footer)
            .enumerate()
            .map(|(i, (label, [min, max]))| {
                let kind = if i + 1 == SIGN_OFF_LABELS.len() {
                    FieldKind::Signature
                } else {
                    FieldKind::Text
                };
                let under = [*min, [max[0], max[1] - footer_label_room(scale)]];
                field((*label).to_owned(), kind, under)
            });
    rows.chain(sign_off).collect()
}
