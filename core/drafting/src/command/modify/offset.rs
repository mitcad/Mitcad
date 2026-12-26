// SPDX-License-Identifier: MIT
//! Offset (mitcad#4742): a copy of an object at a distance, to the side of
//! a point, or through a point (Through). The distance is kept in the
//! drawing (`$OFFSETDIST`, -1 for Through) as the next run's default.
//! Lines, arcs, circles, ellipses and splines go through geom2d's offset
//! (an ellipse's or a spline's offset is a spline); a polyline's segments
//! with their arcs are offset together with sharp corners and keep their
//! widths ([`mitcad_geom2d::bulge::BulgePath::offset`]).

use mitcad_geom2d::geometry::{P2, cross, dist, sub};
use mitcad_geom2d::offset::{compute, made_curve};

use super::super::pick::picked;
use super::super::{Ask, Command, Context, Request, Step, Value};
use super::{Shape, entity, kind_of, polyline_of, set_setting, setting};
use crate::entity::EntityKind;
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};

/// The header variable of the offset distance.
const OFFSETDIST: &str = "$OFFSETDIST";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    Distance(f64),
    Through,
}

/// The command `offset`.
#[derive(Default)]
pub struct OffsetCommand {
    mode: Option<Mode>,
    /// The object picked, whose side is asked for next.
    object: Option<Handle>,
}

/// A new run of Offset.
pub fn make_offset() -> Box<dyn Command> {
    Box::<OffsetCommand>::default()
}

impl Command for OffsetCommand {
    fn request(&self, drafting: &Drafting, _space: &SpaceId) -> Request {
        match (self.mode, self.object) {
            (None, _) => {
                let request =
                    Request::new(Ask::Distance, "Offset distance").option("through", "Through");
                match setting(drafting, OFFSETDIST) {
                    Some(d) if d > 0.0 => request.default(Value::Distance(d)),
                    Some(d) if d < 0.0 => request.default(Value::Option("through".to_string())),
                    _ => request,
                }
            }
            (Some(_), None) => Request::new(Ask::Entity, "Object to offset"),
            (Some(Mode::Through), Some(_)) => Request::new(Ask::Point, "Point to pass through"),
            (Some(Mode::Distance(_)), Some(_)) => Request::new(Ask::Point, "Side to offset to"),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let Some(mode) = self.mode else {
            match value {
                Value::Distance(d) if d > 0.0 && d.is_finite() => {
                    self.mode = Some(Mode::Distance(d));
                    set_setting(cx.drafting, OFFSETDIST, d);
                }
                Value::Distance(_) => {
                    return Err("The offset distance must be greater than zero.".to_string());
                }
                Value::Option(id) if id == "through" => {
                    self.mode = Some(Mode::Through);
                    set_setting(cx.drafting, OFFSETDIST, -1.0);
                }
                _ => return Err("Type the offset distance, or choose Through.".to_string()),
            }
            return Ok(Step::Next);
        };
        let Some(object) = self.object else {
            let Some(pick) = picked(&value, cx.drafting, cx.space)? else {
                return Ok(Step::Done);
            };
            let e = entity(cx, pick.handle)?;
            Shape::of(&e.kind)
                .ok_or("Offset takes lines, arcs, circles, ellipses, splines and polylines.")?;
            self.object = Some(pick.handle);
            return Ok(Step::Next);
        };
        match value {
            Value::Point(side) => {
                offset(cx, object, mode, side)?;
                self.object = None;
                Ok(Step::Next)
            }
            Value::Enter => Ok(Step::Done),
            _ => Err("Give a point.".to_string()),
        }
    }
}

/// Adds the offset of an object to the side of a point (Through: through
/// it).
fn offset(cx: &mut Context<'_>, handle: Handle, mode: Mode, side: P2) -> Result<(), String> {
    let e = entity(cx, handle)?;
    let shape = Shape::of(&e.kind).ok_or("The object cannot be offset.")?;
    let (u, near) = shape.closest(side);
    let at = shape.point(u);
    let distance = match mode {
        Mode::Distance(d) => d,
        Mode::Through => near,
    };
    let turn = cross(shape.direction(u), sub(side, at));
    if near <= 1e-9 * dist(at, [0.0, 0.0]).max(1.0) || turn.abs() < f64::MIN_POSITIVE {
        return Err("The point is on the object: give a point beside it.".to_string());
    }
    // geom2d offsets to the right of the direction; to the left negative.
    let d = if turn > 0.0 { -distance } else { distance };
    let kinds: Vec<EntityKind> = match &shape {
        Shape::Curve(c) => {
            let name = |_: usize| "the object".to_string();
            let made = compute(&[(c.clone(), true)], d, c.is_closed(), None, &name)?;
            made.made.iter().map(|m| kind_of(&made_curve(m))).collect()
        }
        Shape::Path {
            path,
            width,
            linetype_gen,
        } => path
            .offset(d)?
            .iter()
            .map(|p| polyline_of(p, *width, *linetype_gen))
            .collect(),
    };
    if kinds.is_empty() {
        return Err("Nothing is left of the object at this distance.".to_string());
    }
    for kind in kinds {
        cx.drafting.add(cx.space, e.common.clone(), kind);
    }
    Ok(())
}
