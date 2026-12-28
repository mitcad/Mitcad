// SPDX-License-Identifier: MIT
//! Sketch Chamfer at several corners at once (mitcad#3942): the corners of
//! lines that `curves` and `points` name, found as Sketch Fillet finds them
//! (`corners_of`), all checked on the sketch as it is before any changes,
//! then bevelled in one edit. The first corner has the chamfer's
//! dimensions; each other one has the same dimensions as expressions of the
//! first one's parameters, so editing the first changes them all.
//!
//! Which line takes the first distance: with exactly two lines and no
//! points, the first given (as `a` and `b` order it). At every other corner,
//! the line from which a turn counter-clockwise about the sketch's normal
//! reaches the other line through less than half a turn; `flip` swaps the
//! two lines of a corner.

use std::collections::BTreeMap;

use super::{Corner, SketchEdit, short};
use crate::geometry::{add, cross, dist, dot, scale, sub, unit};
use crate::ids::EntityUid;
use crate::parameters::ParamId;
use crate::values::ValueInput;
use crate::{DimensionKind, Entity, EntityKind, Ref};

/// The distances of a chamfer at `corner` along its first and its second
/// line: `d1`, and `second`, or what an `angle` (radians) from the first
/// line gives, or `d1` again. Both must be positive.
pub(super) fn chamfer_sides(
    corner: &Corner,
    d1: f64,
    second: Option<f64>,
    angle: Option<f64>,
) -> Result<(f64, f64), String> {
    let d2 = match (second, angle) {
        (Some(_), Some(_)) => {
            return Err("give a second distance or an angle, not both".to_owned());
        }
        (Some(d2), None) => d2,
        (None, Some(angle)) => {
            // The chamfer line leaves the first line at the angle.
            let corner_angle = dot(corner.dir_a, corner.dir_b).clamp(-1.0, 1.0).acos();
            let third = std::f64::consts::PI - angle - corner_angle;
            if !(angle > 0.0 && third > 0.0) {
                return Err("the chamfer angle does not fit the corner".to_owned());
            }
            d1 * angle.sin() / third.sin()
        }
        (None, None) => d1,
    };
    if !(d1.is_finite() && d1 > 0.0 && d2.is_finite() && d2 > 0.0) {
        return Err("the chamfer distances must be positive".to_owned());
    }
    Ok((d1, d2))
}

/// A chamfer line made at a corner: the line, the kept corner on each of
/// the two lines (one point, or the two ends held together) and the new end
/// of each line.
pub(super) struct Bevel {
    pub(super) line: EntityUid,
    at_a: EntityUid,
    at_b: EntityUid,
    pa: EntityUid,
    pb: EntityUid,
}

/// The parameters of the first corner's dimensions: its distance, and its
/// second distance or angle.
pub(super) struct FirstParams {
    distance: ParamId,
    other: Option<ParamId>,
}

/// A corner to bevel: its two lines (the first takes the first distance),
/// its corner point when it has one, and both distances.
struct Planned {
    a: EntityUid,
    b: EntityUid,
    at: Option<EntityUid>,
    d1: f64,
    d2: f64,
}

impl SketchEdit<'_> {
    /// Bevels the corners of lines that `curves` and `points` name
    /// (mitcad#3942), as Sketch Fillet finds them
    /// ([`SketchEdit::fillet_corners`]): where two of the lines end
    /// together (or end at places held together, as Trim leaves them), at
    /// each corner point, and two lines without a shared end where they
    /// meet. A corner found twice counts once. `distance` along the first
    /// line of each corner and `second` (or `distance` again) along the
    /// other, or `distance` and an `angle` from the first line. `flip`
    /// names corners by their two lines (either order) whose lines swap.
    /// Every corner is checked on the sketch as it is before anything
    /// changes; one that fails names it, and nothing changes. The chamfer
    /// lines are returned in the order of the corners.
    pub fn chamfer_corners(
        &mut self,
        curves: &[EntityUid],
        points: &[EntityUid],
        flip: &[(EntityUid, EntityUid)],
        distance: &ValueInput,
        second: Option<&ValueInput>,
        angle: Option<&ValueInput>,
    ) -> Result<Vec<EntityUid>, String> {
        if second.is_some() && angle.is_some() {
            return Err("give a second distance or an angle, not both".to_owned());
        }
        let planned = self.plan_chamfers(curves, points, flip, distance, second, angle)?;
        self.check_chamfers_fit(&planned)?;
        // Offsets' curves are first freed from their sources (mitcad#1755),
        // patterns' from their patterns (mitcad#2007).
        let bevelled: Vec<EntityUid> = planned.iter().flat_map(|c| [c.a, c.b]).collect();
        self.free_offsets_of(&bevelled)?;
        // Linked Convert to Curve records unlinked (mitcad#4153).
        self.free_curve_fits_of(&bevelled, true)?;
        self.free_patterns_of(&bevelled);
        for &line in &bevelled {
            self.shape_editable(line)?;
        }
        let mut lines = Vec::with_capacity(planned.len());
        let mut first: Option<FirstParams> = None;
        for corner in &planned {
            // The corner of the lines as the chamfers before left them: the
            // same place and directions, the far ends moved.
            let geometry = self.corner(corner.a, corner.b)?;
            let made = self.bevel(
                corner.a,
                corner.b,
                &geometry,
                corner.d1,
                corner.d2,
                corner.at.is_some(),
            );
            match &first {
                None => {
                    first =
                        Some(self.chamfer_dimensions(corner.a, &made, distance, second, angle)?);
                }
                Some(params) => {
                    self.following_chamfer_dimensions(corner.a, &made, params, second, angle)?;
                }
            }
            lines.push(made.line);
        }
        Ok(lines)
    }

    /// The corners to bevel, in the order Sketch Fillet finds them, each
    /// with its lines in the order that gives the first distance and both
    /// distances, or why one cannot be bevelled.
    fn plan_chamfers(
        &self,
        curves: &[EntityUid],
        points: &[EntityUid],
        flip: &[(EntityUid, EntityUid)],
        distance: &ValueInput,
        second: Option<&ValueInput>,
        angle: Option<&ValueInput>,
    ) -> Result<Vec<Planned>, String> {
        let mut picked: Vec<EntityUid> = Vec::new();
        for &c in curves {
            let kind = &self.curve(c)?.kind;
            if !matches!(kind, EntityKind::Line { .. }) {
                return Err(crate::said(
                    "Sketch Chamfer bevels corners of lines, and the selection has another kind of curve",
                    format!(
                        "c{} is not a line: Sketch Chamfer bevels corners of lines",
                        c.0
                    ),
                ));
            }
            if !picked.contains(&c) {
                picked.push(c);
            }
        }
        // Exactly two lines and no points: the order given decides.
        let ordered = points.is_empty() && picked.len() == 2;
        let mut corners = Vec::new();
        for (a, b, at) in self.corners_of(&picked, points, true)? {
            for (curve, other) in [(a, b), (b, a)] {
                if !self.is_line(curve) {
                    return Err(crate::said(
                        "a corner of a line and another kind of curve cannot be chamfered: \
                         Sketch Chamfer bevels corners of two lines",
                        format!(
                            "the corner of c{} and c{} is no corner of two lines: c{} is not a line",
                            other.0, curve.0, curve.0
                        ),
                    ));
                }
            }
            let geometry = self.corner(a, b).map_err(|e| {
                crate::said(
                    "the lines of a corner are parallel: they make no corner to chamfer",
                    format!("c{} and c{} make no corner to chamfer: {e}", a.0, b.0),
                )
            })?;
            let (a, b) = if ordered {
                (picked[0], picked[1])
            } else if cross(geometry.dir_a, geometry.dir_b) < 0.0 {
                (b, a)
            } else {
                (a, b)
            };
            corners.push((a, b, at));
        }
        // Flipped corners, each once.
        let mut flipped: Vec<usize> = Vec::new();
        for &(x, y) in flip {
            let index = corners
                .iter()
                .position(|&(a, b, _)| (a, b) == (x, y) || (a, b) == (y, x))
                .ok_or_else(|| {
                    crate::said(
                        "a corner to flip is not one of the corners the chamfer bevels",
                        format!("c{} and c{} are no corner the chamfer bevels", x.0, y.0),
                    )
                })?;
            if !flipped.contains(&index) {
                flipped.push(index);
            }
        }
        for index in flipped {
            let (a, b, at) = corners[index];
            corners[index] = (b, a, at);
        }
        let d1 = self.value_of(distance, crate::expr::Unit::MM)?;
        let second = second
            .map(|v| self.value_of(v, crate::expr::Unit::MM))
            .transpose()?;
        let angle = angle
            .map(|v| self.value_of(v, crate::expr::Unit::DEG))
            .transpose()?;
        let mut planned = Vec::with_capacity(corners.len());
        for (a, b, at) in corners {
            let geometry = self.corner(a, b)?;
            let (d1, d2) = chamfer_sides(&geometry, d1, second, angle).map_err(|e| {
                crate::said(
                    e.clone(),
                    format!("{e} at the corner of c{} and c{}", a.0, b.0),
                )
            })?;
            planned.push(Planned { a, b, at, d1, d2 });
        }
        Ok(planned)
    }

    /// Refuses chamfers whose distances on a line, at one or both of its
    /// ends, take all of it, naming the line and its corners: what is left
    /// of a line between its corners (or between a corner and its far end)
    /// must be more than the distances the chamfers take of it.
    fn check_chamfers_fit(&self, planned: &[Planned]) -> Result<(), String> {
        // Per line: at its start and at its end, where along it the corner
        // is, what the chamfer takes and the other line of the corner.
        type Taken = Vec<(f64, f64, EntityUid)>;
        let mut taken: BTreeMap<EntityUid, [Taken; 2]> = BTreeMap::new();
        for corner in planned {
            let geometry = self.corner(corner.a, corner.b)?;
            for (line, end, take, other) in [
                (corner.a, geometry.end_a, corner.d1, corner.b),
                (corner.b, geometry.end_b, corner.d2, corner.a),
            ] {
                let (start, finish) = self.line_ends(line)?;
                let (ps, pf) = (self.at(start)?, self.at(finish)?);
                let along = dot(sub(geometry.point, ps), unit(sub(pf, ps)));
                let side = usize::from(end != start);
                taken.entry(line).or_default()[side].push((along, take, other));
            }
        }
        for (line, [at_start, at_end]) in taken {
            let (start, finish) = self.line_ends(line)?;
            let length = dist(self.at(start)?, self.at(finish)?);
            let others: Vec<String> = at_start
                .iter()
                .chain(&at_end)
                .map(|&(_, _, other)| format!("c{}", other.0))
                .collect();
            if at_start.len() > 1 || at_end.len() > 1 {
                return Err(crate::said(
                    "two of the corners are at the same end of a line",
                    format!(
                        "the corners of c{} with {} are at the same end of it",
                        line.0,
                        others.join(" and ")
                    ),
                ));
            }
            let (from, need_start) = at_start.first().map_or((0.0, 0.0), |&(t, d, _)| (t, d));
            let (to, need_end) = at_end.first().map_or((length, 0.0), |&(t, d, _)| (t, d));
            let (room, need) = (to - from, need_start + need_end);
            if need >= room {
                let (said, named) = if others.len() > 1 {
                    (
                        format!(
                            "the chamfers do not fit on a {} mm line: its two corners take {} mm of it",
                            short(room),
                            short(need)
                        ),
                        format!(
                            "the chamfers do not fit on c{}: its corners with {} take {} mm of its {} mm",
                            line.0,
                            others.join(" and "),
                            short(need),
                            short(room)
                        ),
                    )
                } else {
                    (
                        format!(
                            "the chamfer does not fit on a {} mm line: it takes {} mm of it",
                            short(room),
                            short(need)
                        ),
                        format!(
                            "the chamfer does not fit on c{}: its corner with {} takes {} mm of its {} mm",
                            line.0,
                            others.join(" and "),
                            short(need),
                            short(room)
                        ),
                    )
                };
                return Err(crate::said(said, named));
            }
        }
        Ok(())
    }

    /// Bevels a corner of the lines `a` and `b` with a line from `d1` along
    /// `a` to `d2` along `b`, without dimensions. The corner stays as a
    /// point on both lines ([`SketchEdit::keep_corner`]); two ends held
    /// together stay so, each on its own line, when `keep_held` (Sketch
    /// Chamfer's corners, mitcad#3942).
    pub(super) fn bevel(
        &mut self,
        a: EntityUid,
        b: EntityUid,
        corner: &Corner,
        d1: f64,
        d2: f64,
        keep_held: bool,
    ) -> Bevel {
        let line = self.id();
        let pa = self.add_point(add(corner.point, scale(corner.dir_a, d1)));
        let pb = self.add_point(add(corner.point, scale(corner.dir_b, d2)));
        self.move_end(a, corner.end_a, pa);
        self.move_end(b, corner.end_b, pb);
        self.push(Entity::new(
            line,
            EntityKind::Line {
                start: pa,
                end: pb,
                centerline: false,
            },
        ));
        let (at_a, at_b) = if keep_held && corner.end_a != corner.end_b {
            self.keep_shared_corner(&[(a, corner.end_a, pa), (b, corner.end_b, pb)]);
            (corner.end_a, corner.end_b)
        } else {
            let p = self.keep_corner(corner, a, b);
            (p, p)
        };
        self.note_corner(a, b, &[line, at_a, at_b]);
        Bevel {
            line,
            at_a,
            at_b,
            pa,
            pb,
        }
    }

    /// The dimensions of a chamfer (`a` its first line): the distance
    /// along `a`, and the second distance, the angle from `a`, or the
    /// distance again (one parameter for both).
    pub(super) fn chamfer_dimensions(
        &mut self,
        a: EntityUid,
        made: &Bevel,
        distance: &ValueInput,
        second: Option<&ValueInput>,
        angle: Option<&ValueInput>,
    ) -> Result<FirstParams, String> {
        let first = self.add_dimension(
            DimensionKind::Distance {
                a: Ref::Point(made.at_a),
                b: Ref::Point(made.pa),
            },
            Some(distance),
            false,
            Some("chamfer distance"),
        )?;
        let other = match (second, angle) {
            (_, Some(angle)) => Some(self.add_dimension(
                DimensionKind::Angle {
                    a,
                    b: made.line,
                    reverse_a: None,
                    reverse_b: None,
                },
                Some(angle),
                false,
                Some("chamfer angle"),
            )?),
            (Some(v), None) => Some(self.add_dimension(
                DimensionKind::Distance {
                    a: Ref::Point(made.at_b),
                    b: Ref::Point(made.pb),
                },
                Some(v),
                false,
                Some("chamfer distance"),
            )?),
            (None, None) => {
                // The same parameter for both.
                let name = self.dimension_param(first).map(|id| self.params.name(id));
                self.add_dimension(
                    DimensionKind::Distance {
                        a: Ref::Point(made.at_b),
                        b: Ref::Point(made.pb),
                    },
                    Some(&ValueInput::Name(name.unwrap_or_default())),
                    false,
                    None,
                )?;
                None
            }
        };
        let missing = || "the chamfer's dimension has no parameter".to_owned();
        Ok(FirstParams {
            distance: self.dimension_param(first).ok_or_else(missing)?,
            other: match other {
                Some(id) => Some(self.dimension_param(id).ok_or_else(missing)?),
                None => None,
            },
        })
    }

    /// The dimensions of a chamfer after the first one of a command
    /// (mitcad#3942): the same ones, each driven by its own parameter whose
    /// expression names the first chamfer's (`d4`), an ordinary expression
    /// that can be edited.
    fn following_chamfer_dimensions(
        &mut self,
        a: EntityUid,
        made: &Bevel,
        first: &FirstParams,
        second: Option<&ValueInput>,
        angle: Option<&ValueInput>,
    ) -> Result<(), String> {
        let along_a = DimensionKind::Distance {
            a: Ref::Point(made.at_a),
            b: Ref::Point(made.pa),
        };
        let along_b = DimensionKind::Distance {
            a: Ref::Point(made.at_b),
            b: Ref::Point(made.pb),
        };
        let distance = self.add_following_dimension(along_a, first.distance, "chamfer distance")?;
        match (second, angle, first.other) {
            (_, Some(_), Some(other)) => {
                let angle = DimensionKind::Angle {
                    a,
                    b: made.line,
                    reverse_a: None,
                    reverse_b: None,
                };
                self.add_following_dimension(angle, other, "chamfer angle")?;
            }
            (Some(_), None, Some(other)) => {
                self.add_following_dimension(along_b, other, "chamfer distance")?;
            }
            _ => {
                // The corner's own parameter for both distances.
                let name = self.params.name(distance);
                self.add_dimension(along_b, Some(&ValueInput::Name(name)), false, None)?;
            }
        }
        Ok(())
    }

    /// A dimension of `kind` driven by a new parameter of its own whose
    /// expression is the name of the parameter `source`.
    fn add_following_dimension(
        &mut self,
        kind: DimensionKind,
        source: ParamId,
        comment: &str,
    ) -> Result<ParamId, String> {
        let angle = matches!(kind, DimensionKind::Angle { .. });
        let value = self.params.value(source).unwrap_or(1.0);
        // The value as the slot reads a number (degrees for an angle); the
        // expression replaces it at once.
        let value = if angle { value.to_degrees() } else { value };
        let id =
            self.add_dimension(kind, Some(&ValueInput::Number(value)), false, Some(comment))?;
        let param = self
            .dimension_param(id)
            .ok_or_else(|| "the chamfer's dimension has no parameter".to_owned())?;
        let name = self.params.name(source);
        self.params
            .set_expression(param, &name)
            .map_err(|e| e.to_string())?;
        Ok(param)
    }

    /// The parameter that drives the dimension `id`.
    fn dimension_param(&self, id: crate::ConstraintUid) -> Option<ParamId> {
        self.def
            .dimensions
            .iter()
            .find(|d| d.id == id)
            .and_then(|d| d.value)
    }
}
