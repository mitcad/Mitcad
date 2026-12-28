// SPDX-License-Identifier: MIT
//! Texts moved and copied with Move/Copy (`sketch.move`'s `texts`,
//! mitcad#1911, GitHub mitcad/Mitcad#369): a text without a frame or a path
//! moves its anchor (`at`) and turns its `angle` with a rotation; a text in
//! a frame follows its frame's rectangle, which moves with the entities; a
//! text on a path follows its curve and is refused. A copy copies the text
//! (with its frame's rectangle) and the text parameter it follows.
//!
//! The angle of a text in a frame (`sketch.edit_text`'s `angle`,
//! mitcad#6990) turns its frame's rectangle about the frame's corner.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{PI, TAU};

use super::edit::SketchEdit;
use super::geometry::{P2, sub};
use super::modify::Map2;
use super::{ConstraintUid, DimensionKind, Entity, EntityKind, Ref, SketchText};
use crate::expr::with_decimal_points;
use crate::ids::EntityUid;
use crate::text_numbers::TextNumberKind;
use crate::values::{ValueInput, split_named};

/// An angle in (-π, π].
fn wrapped(angle: f64) -> f64 {
    let mut a = angle;
    while a > PI {
        a -= TAU;
    }
    while a <= -PI {
        a += TAU;
    }
    a
}

/// A line's ends.
fn line_ends(e: &Entity) -> Option<(EntityUid, EntityUid)> {
    match e.kind {
        EntityKind::Line { start, end, .. } => Some((start, end)),
        _ => None,
    }
}

/// A driving angle dimension between a side of a text's frame and a line
/// that is no side of it (mitcad#6990).
struct FrameAngle {
    dimension: ConstraintUid,
    /// From the ray it measures along the other line to the one along the
    /// frame's side, counter-clockwise, in (-π, π]; its value is the size.
    ray: f64,
}

/// `sign` times the angle `value` (`angle` radians now) plus `offset`
/// radians as a dimension's value: a number for a number (`follows` false),
/// else the expression, itself where nothing is added.
fn angle_from(value: &ValueInput, follows: bool, angle: f64, sign: f64, offset: f64) -> ValueInput {
    // The other line is mostly an axis or a side square to it: a whole
    // number of degrees but for the solve's rounding.
    let mut degrees = offset.to_degrees();
    if (degrees - degrees.round()).abs() <= 1e-6 {
        // Never "-0".
        degrees = degrees.round() + 0.0;
    }
    match value {
        ValueInput::Name(_) if follows && sign > 0.0 && degrees == 0.0 => value.clone(),
        ValueInput::Name(text) if follows => {
            let (name, rest) = match split_named(text) {
                Some((name, rest)) => (format!("{name} = "), rest),
                None => (String::new(), text.as_str()),
            };
            let operator = if sign > 0.0 { '+' } else { '-' };
            ValueInput::Name(format!(
                "{name}{degrees} deg {operator} ({})",
                with_decimal_points(rest)
            ))
        }
        // Within what an angle dimension takes, whatever the rounding.
        _ => ValueInput::Number((sign * angle + degrees.to_radians()).clamp(0.0, PI)),
    }
}

impl SketchEdit<'_> {
    fn text_of(&self, id: EntityUid) -> Result<&SketchText, String> {
        self.def
            .texts
            .iter()
            .find(|t| t.id == id)
            .ok_or_else(|| format!("text t{} does not exist", id.0))
    }

    /// The entities that carry texts in a Move/Copy (mitcad#1911): the
    /// rectangle of each text in a frame (its corner points and the lines
    /// between them), which the text follows; nothing for a text without a
    /// frame. A text on a path is refused: it follows its curve.
    pub fn text_carriers(&self, texts: &[EntityUid]) -> Result<Vec<Ref>, String> {
        let mut carriers = Vec::new();
        for &id in texts {
            let text = self.text_of(id)?;
            if let Some(path) = &text.path {
                return Err(crate::said(
                    "a text on a path follows its curve: move the curve instead",
                    format!(
                        "t{} runs along {}: move the curve instead",
                        id.0,
                        Ref::Curve(path.curve)
                    ),
                ));
            }
            for r in self.frame_rectangle(&text.frame) {
                if !carriers.contains(&r) {
                    carriers.push(r);
                }
            }
        }
        Ok(carriers)
    }

    /// A text frame's rectangle: its three corner points, the fourth corner
    /// where a line from the x corner and one from the y corner meet, and
    /// the lines between those corners. A frame of three points without
    /// lines is those points alone.
    pub(crate) fn frame_rectangle(&self, frame: &[EntityUid]) -> Vec<Ref> {
        let mut corners: BTreeSet<EntityUid> = frame.iter().copied().collect();
        let neighbours = |p: EntityUid| -> BTreeSet<EntityUid> {
            self.def
                .entities
                .iter()
                .filter_map(line_ends)
                .filter_map(|(a, b)| {
                    if a == p {
                        Some(b)
                    } else if b == p {
                        Some(a)
                    } else {
                        None
                    }
                })
                .collect()
        };
        if let [_, x, y] = frame {
            let fourth: Vec<EntityUid> = neighbours(*x)
                .intersection(&neighbours(*y))
                .copied()
                .filter(|q| !corners.contains(q))
                .collect();
            if let [q] = fourth[..] {
                corners.insert(q);
            }
        }
        let mut refs: Vec<Ref> = frame.iter().map(|p| Ref::Point(*p)).collect();
        refs.extend(
            corners
                .iter()
                .filter(|p| !frame.contains(p))
                .map(|p| Ref::Point(*p)),
        );
        refs.extend(
            self.def
                .entities
                .iter()
                .filter(|e| {
                    line_ends(e).is_some_and(|(a, b)| corners.contains(&a) && corners.contains(&b))
                })
                .map(|e| Ref::Curve(e.id)),
        );
        refs
    }

    /// The anchors of the texts without a frame (mitcad#1911): where
    /// Move/Copy's middle counts them, with the entities' points and the
    /// frames' corners.
    pub fn free_text_anchors(&self, texts: &[EntityUid]) -> Result<Vec<P2>, String> {
        let mut anchors = Vec::new();
        for &id in texts {
            let text = self.text_of(id)?;
            if text.frame.is_empty() && text.path.is_none() {
                anchors.push(text.at);
            }
        }
        Ok(anchors)
    }

    /// The middle of the objects of a Move/Copy (mitcad#1911): the
    /// entities, the rectangles of the texts in frames (`carriers`) and the
    /// anchors of the other texts. Rotate turns about it without a pivot.
    pub fn middle_of_objects(&self, entities: &[Ref], texts: &[EntityUid]) -> Result<P2, String> {
        if entities.is_empty() && texts.is_empty() {
            return Err("give \"entities\" or \"texts\"".to_owned());
        }
        let anchors = self.free_text_anchors(texts)?;
        self.middle_with(entities, &anchors)
    }

    /// Moves texts by a map (mitcad#1911), after their frames' rectangles
    /// moved with the entities: a text without a frame moves its anchor
    /// where the map takes it and turns with a rotation; a text in a frame
    /// takes its frame's corner and direction as its anchor and angle.
    pub fn move_texts(&mut self, texts: &[EntityUid], map: &Map2) -> Result<(), String> {
        let turn = map.turn().unwrap_or(0.0);
        for &id in texts {
            let frame = self.text_of(id)?.frame.clone();
            let corner = if frame.is_empty() {
                None
            } else {
                self.frame_corner(&frame)
            };
            // Its x, y and angle that follow parameters stay where the
            // parameters put them (mitcad#4328).
            let [hold_x, hold_y, hold_angle] = self.held_text_place(id);
            let Some(t) = self.def.texts.iter_mut().find(|t| t.id == id) else {
                continue;
            };
            if t.path.is_some() {
                continue;
            }
            match corner {
                Some((at, angle)) => {
                    t.at = at;
                    t.angle = angle;
                }
                None if frame.is_empty() => {
                    let moved = map.apply(t.at);
                    if !hold_x {
                        t.at[0] = moved[0];
                    }
                    if !hold_y {
                        t.at[1] = moved[1];
                    }
                    if !hold_angle {
                        t.angle = wrapped(t.angle + turn);
                    }
                }
                None => {}
            }
        }
        Ok(())
    }

    /// Whether text `id` is in a frame, whose direction is its angle: it is
    /// turned by [`SketchEdit::turn_text_frame`].
    pub fn text_in_frame(&self, id: EntityUid) -> bool {
        self.text_of(id)
            .is_ok_and(|t| t.path.is_none() && t.frame.len() == 3)
    }

    /// The driving angle dimension that holds the direction of a frame
    /// whose rectangle is `sides` (mitcad#6990).
    fn frame_angle(&self, sides: &[Ref]) -> Option<FrameAngle> {
        let direction = |line: EntityUid| -> Option<f64> {
            let (start, end) = line_ends(self.def.entity(line)?)?;
            let d = sub(self.at(end).ok()?, self.at(start).ok()?);
            Some(d[1].atan2(d[0]))
        };
        self.def.dimensions.iter().find_map(|d| {
            let DimensionKind::Angle { a, b, .. } = &d.kind else {
                return None;
            };
            let param = d.value.filter(|_| d.active)?;
            let side = |line: EntityUid| sides.contains(&Ref::Curve(line));
            let (framed, other) = match (side(*a), side(*b)) {
                (true, false) => (*a, *b),
                (false, true) => (*b, *a),
                _ => return None,
            };
            let between = wrapped(direction(framed)? - direction(other)?);
            // Reversing both rays keeps the angle; one without a side
            // measures the angle or its supplement, whichever its value is.
            let supplement = match d.kind.angle_side() {
                Some([reverse_a, reverse_b]) => reverse_a != reverse_b,
                None => {
                    let value = self.params.value(param)?;
                    (PI - between.abs() - value).abs() < (between.abs() - value).abs()
                }
            };
            Some(FrameAngle {
                dimension: d.id,
                ray: if supplement {
                    wrapped(between + PI)
                } else {
                    between
                },
            })
        })
    }

    /// Turns the frame of text `id` so that the text runs at `value` (its
    /// angle from the sketch's x axis; mitcad#6990): the frame's rectangle
    /// about its corner, as Move/Copy's Rotate about it does, its other
    /// constraints kept. Where a driving angle dimension holds the frame's
    /// direction its value changes, to an expression of parameters too;
    /// without one an expression is read once, as a rotation is. Refused in
    /// words where the frame's other constraints hold its direction.
    pub fn turn_text_frame(&mut self, id: EntityUid, value: &ValueInput) -> Result<(), String> {
        // Off by more than the solve's rounding (radians).
        const TURNED: f64 = 1e-6;
        let frame = self.text_of(id)?.frame.clone();
        let target = self.text_number_value(TextNumberKind::Angle, value)?;
        let (corner, now) = self.frame_corner(&frame).ok_or("the text has no frame")?;
        let turn = wrapped(target - now);
        let turns = turn.abs() > 1e-9;
        let follows = self.follows_parameters(value);
        let sides = self.frame_rectangle(&frame);
        if let Some(held) = self.frame_angle(&sides).filter(|_| turns || follows) {
            let ray = wrapped(held.ray + turn);
            let sign = if ray < 0.0 { -1.0 } else { 1.0 };
            let value = angle_from(value, follows, target, sign, ray.abs() - sign * target);
            // Not what blocks its own new value (mitcad#1566).
            self.changing.push(held.dimension);
            self.set_dimension(held.dimension, &value)?;
        }
        if !turns {
            return Ok(());
        }
        self.turn_entities(&sides, &Map2::rotation(corner, turn))?;
        let placed = self
            .frame_corner(&frame)
            .filter(|(_, angle)| wrapped(angle - target).abs() <= TURNED);
        let Some((at, angle)) = placed else {
            return Err(crate::said(
                "the text's frame cannot turn to this angle: other constraints or dimensions of \
                 the sketch hold it",
                format!("the frame of t{} is held off {target} rad", id.0),
            ));
        };
        if let Some(t) = self.def.texts.iter_mut().find(|t| t.id == id) {
            t.at = at;
            t.angle = angle;
        }
        Ok(())
    }

    /// Copies texts by a map (mitcad#1911, Move/Copy's Create Copy):
    /// `copies` gives the copy of each entity the copy of the entities made
    /// (a frame's rectangle among them). A copy follows the text parameter
    /// its text follows, where that is a parameter or an expression of
    /// parameters. Returns the copies, in the order of `texts`.
    pub fn copy_texts(
        &mut self,
        texts: &[EntityUid],
        map: &Map2,
        copies: &BTreeMap<EntityUid, EntityUid>,
    ) -> Result<Vec<EntityUid>, String> {
        let turn = map.turn().unwrap_or(0.0);
        let mut made = Vec::new();
        for &id in texts {
            let mut text = self.text_of(id)?.clone();
            text.id = self.id();
            text.at = map.apply(text.at);
            text.angle = wrapped(text.angle + turn);
            for p in &mut text.frame {
                *p = *copies
                    .get(p)
                    .ok_or_else(|| format!("text t{} has a frame point it lacks", id.0))?;
            }
            if let Some((at, angle)) = self.frame_corner(&text.frame) {
                text.at = at;
                text.angle = angle;
            }
            let copy = text.id;
            self.report.texts.push(copy);
            self.def.texts.push(text);
            // Its text parameter: a constant of its own is the text itself.
            if let Some(param) = self.def.text_value(id) {
                let (expression, _) = super::clipboard::value_of(self.params, self.owner(), param);
                if let Some(expression) = expression {
                    self.set_text_value(copy, Some(&ValueInput::Name(expression)))?;
                }
            }
            made.push(copy);
        }
        Ok(made)
    }
}
