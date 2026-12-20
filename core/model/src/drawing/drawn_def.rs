// SPDX-License-Identifier: MIT
//! Annotations of the lines, arcs and circles drawn on a sheet
//! (mitcad#5553): a linear, an angle, a radius or a diameter dimension, a
//! center mark or a centerline whose picks are what the sheet's Line,
//! Rectangle, Circle and Arc drew there ([`super::annotate_def::SketchItem`]
//! on the sheet, sheet mm), not the model. Each pick names a drawn item by
//! its id and, for a point, which of its points; it is found again on
//! every draw from the item as it is drawn then, so the annotation follows
//! the item when it is edited or dragged, and is broken (listed with why)
//! when the item is gone. Its settings, layout and edits are a view
//! annotation's ([`ViewAnnotation`], its own picks empty) on the sheet at
//! 1:1.
//!
//! A note's leader and a balloon's arrow go on a drawn line, arc, circle
//! or point as well (mitcad#5682): the note keeps its text, the balloon
//! its number (its `text`, as no component gives it one).

use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};

use super::P2;
use super::annotate_def::{AnnotationType, PickPoint, SketchItem, ViewAnnotation};

/// The kinds an annotation of what is drawn on the sheet takes: the
/// dimensions, center marks and centerlines (mitcad#5553), notes and
/// balloons on a leader (mitcad#5682).
pub const DRAWN_KINDS: [AnnotationType; 8] = [
    AnnotationType::Linear,
    AnnotationType::Angle,
    AnnotationType::Radius,
    AnnotationType::Diameter,
    AnnotationType::CenterMark,
    AnnotationType::Centerline,
    AnnotationType::Note,
    AnnotationType::Balloon,
];

/// Whether an annotation of what is drawn on the sheet is a leader's: a
/// note or a balloon (mitcad#5682), whose text or number is its own.
pub fn drawn_leader(kind: AnnotationType) -> bool {
    matches!(kind, AnnotationType::Note | AnnotationType::Balloon)
}

/// A pick of a line, an arc or a circle drawn on the sheet (mitcad#5553):
/// the item's id and, for a point of it, which: a line's `start`, `end`
/// or `center` (its middle), an arc's `start`, `end` or `center`, a
/// circle's `center`. No point: the item whole, a line (straight, what a
/// linear dimension measures the length of or an angle measures from) or
/// an arc or a circle (what a radius or a diameter measures, a center
/// mark marks).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DrawnPick {
    pub item: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub point: Option<PickPoint>,
}

/// What a drawn pick is on the sheet now, sheet mm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DrawnShape {
    Point(P2),
    Line(P2, P2),
    /// Its centre and radius; an arc's start and end angles (radians,
    /// counter-clockwise), none for a whole circle.
    Circle {
        center: P2,
        radius: f64,
        arc: Option<(f64, f64)>,
    },
}

/// Whether an arc of these angles is a whole circle.
pub fn whole_turn(start: f64, end: f64) -> bool {
    end - start >= TAU - 1e-9
}

/// A drawn item's shape, sheet mm: a line's two ends, an arc's or a
/// circle's centre, radius and angles; None for a text or a hatch.
pub fn drawn_shape(item: &SketchItem) -> Option<DrawnShape> {
    match item {
        SketchItem::Line { from, to, .. } => Some(DrawnShape::Line(*from, *to)),
        SketchItem::Arc {
            center,
            radius,
            start,
            end,
            ..
        } => Some(DrawnShape::Circle {
            center: *center,
            radius: *radius,
            arc: (!whole_turn(*start, *end)).then_some((*start, *end)),
        }),
        SketchItem::Text { .. } | SketchItem::Hatch { .. } => None,
    }
}

impl DrawnPick {
    /// The item whole.
    pub fn whole(item: u32) -> Self {
        Self { item, point: None }
    }

    /// A point of the item.
    pub fn at(item: u32, point: PickPoint) -> Self {
        Self {
            item,
            point: Some(point),
        }
    }

    /// Why it is no pick, if it is not: a point a drawn item has (not
    /// where a detail's circle cuts an edge).
    pub fn check(&self) -> Result<(), String> {
        if self.point.is_some_and(PickPoint::on_detail_circle) {
            return Err(
                "a line or an arc drawn on the sheet is picked whole or by its start, its end \
                 or its center"
                    .to_owned(),
            );
        }
        Ok(())
    }

    /// What it is on the sheet with these drawn items (the sheet's): its
    /// point, or its line, arc or circle. Refused in words when its item
    /// is gone, is a text, or has no such point (a circle's ends).
    pub fn resolve(&self, sketch: &[SketchItem]) -> Result<DrawnShape, String> {
        let item = sketch
            .iter()
            .find(|k| k.id() == self.item)
            .ok_or_else(|| "the line or the circle it was picked on is gone".to_owned())?;
        let shape = drawn_shape(item)
            .ok_or_else(|| "a text drawn on the sheet is no line, arc or circle".to_owned())?;
        let Some(point) = self.point else {
            return Ok(shape);
        };
        let on = |center: P2, radius: f64, angle: f64| {
            [
                center[0] + radius * angle.cos(),
                center[1] + radius * angle.sin(),
            ]
        };
        match (shape, point) {
            (DrawnShape::Line(a, _), PickPoint::Start) => Ok(DrawnShape::Point(a)),
            (DrawnShape::Line(_, b), PickPoint::End) => Ok(DrawnShape::Point(b)),
            (DrawnShape::Line(a, b), PickPoint::Center) => Ok(DrawnShape::Point([
                (a[0] + b[0]) / 2.0,
                (a[1] + b[1]) / 2.0,
            ])),
            (DrawnShape::Circle { center, .. }, PickPoint::Center) => Ok(DrawnShape::Point(center)),
            (
                DrawnShape::Circle {
                    center,
                    radius,
                    arc: Some((start, _)),
                },
                PickPoint::Start,
            ) => Ok(DrawnShape::Point(on(center, radius, start))),
            (
                DrawnShape::Circle {
                    center,
                    radius,
                    arc: Some((_, end)),
                },
                PickPoint::End,
            ) => Ok(DrawnShape::Point(on(center, radius, end))),
            (DrawnShape::Circle { arc: None, .. }, _) => {
                Err("a circle has no ends: it is picked whole or by its center".to_owned())
            }
            _ => Err(
                "a line or an arc drawn on the sheet is picked whole or by its start, its end \
                 or its center"
                    .to_owned(),
            ),
        }
    }
}

/// An annotation of what is drawn on a sheet (mitcad#5553): its picks of
/// the sheet's drawn lines, arcs and circles, and the annotation (its
/// type, place and settings; its own picks of the model empty). Its id is
/// one of the drawing's annotation ids.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DrawnAnnotation {
    pub drawn: Vec<DrawnPick>,
    pub annotation: ViewAnnotation,
}

impl DrawnAnnotation {
    pub fn id(&self) -> u32 {
        self.annotation.id
    }

    /// Why it cannot be kept, if it cannot (not where its picks are: one
    /// whose item is gone is kept, broken, as a view's annotation whose
    /// edge is gone).
    pub fn check(&self) -> Result<(), String> {
        let kind = self.annotation.kind;
        if !DRAWN_KINDS.contains(&kind) {
            return Err(format!(
                "annotation {}: what is drawn on the sheet takes a linear, an angle, a radius or \
                 a diameter dimension, a center mark, a centerline, a note or a balloon",
                self.annotation.id
            ));
        }
        for pick in &self.drawn {
            pick.check()
                .map_err(|e| format!("annotation {}: {e}", self.annotation.id))?;
        }
        if self.annotation.hidden {
            return Err(format!(
                "annotation {}: only an annotation on a view is hidden",
                self.annotation.id
            ));
        }
        self.annotation.check_with_picks(self.drawn.len())
    }

    /// What its picks are on the sheet with these drawn items, in its
    /// picks' order; the first that cannot be found says why.
    pub fn shapes(&self, sketch: &[SketchItem]) -> Result<Vec<DrawnShape>, String> {
        self.drawn.iter().map(|p| p.resolve(sketch)).collect()
    }
}
