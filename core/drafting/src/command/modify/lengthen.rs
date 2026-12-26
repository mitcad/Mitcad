// SPDX-License-Identifier: MIT
//! Lengthen (mitcad#4742): how the length changes first (a length to add,
//! negative to shorten; Percent of the length; Total, the length it gets),
//! then the objects to change, one pick each, until Enter. The end nearest
//! the pick moves: a line's along its line, an arc's round its circle, an
//! open polyline's end segment's along its line or circle.

use std::f64::consts::TAU;

use mitcad_geom2d::bulge::{BulgePath, arc_center, bulge_of, is_arc, sweep_of};
use mitcad_geom2d::geometry::{Curve2, P2, add, dist, scale, sub, unit};

use super::super::pick::{Picked, picked};
use super::super::{Ask, Command, Context, Request, Step, Value};
use super::{Shape, entity, path_of, polyline_of, set_kind};
use crate::entity::EntityKind;
use crate::space::{Drafting, SpaceId};

#[derive(Clone, Copy, Debug, PartialEq)]
enum How {
    Add(f64),
    Percent(f64),
    Total(f64),
}

/// The command `lengthen`.
#[derive(Default)]
pub struct LengthenCommand {
    how: Option<How>,
    /// The option asking for its value (`percent`, `total`).
    asking: Option<String>,
}

/// A new run of Lengthen.
pub fn make_lengthen() -> Box<dyn Command> {
    Box::<LengthenCommand>::default()
}

impl Command for LengthenCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        if self.how.is_some() {
            return Request::new(Ask::Entity, "Object to change");
        }
        match self.asking.as_deref() {
            Some("percent") => Request::new(Ask::Number, "Percent of the length"),
            Some(_) => Request::new(Ask::Distance, "Total length"),
            None => Request::new(Ask::Distance, "Length to add")
                .option("percent", "Percent")
                .option("total", "Total"),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        if let Some(how) = self.how {
            let Some(pick) = picked(&value, cx.drafting, cx.space)? else {
                return Ok(Step::Done);
            };
            lengthen(cx, pick, how)?;
            return Ok(Step::Next);
        }
        let positive = |v: f64| v > 0.0 && v.is_finite();
        let asking = self.asking.clone();
        match (asking.as_deref(), value) {
            (None, Value::Option(id)) if id == "percent" || id == "total" => {
                self.asking = Some(id);
                Ok(Step::Next)
            }
            (None, Value::Distance(d)) if d.is_finite() && d.abs() > 0.0 => {
                self.how = Some(How::Add(d));
                Ok(Step::Next)
            }
            (Some("percent"), Value::Number(p)) if positive(p) => {
                self.how = Some(How::Percent(p));
                Ok(Step::Next)
            }
            (Some("total"), Value::Distance(t)) if positive(t) => {
                self.how = Some(How::Total(t));
                Ok(Step::Next)
            }
            (None, Value::Enter) => Ok(Step::Done),
            (None, _) => Err("Type the length to add (negative to shorten).".to_string()),
            _ => Err("Type a value greater than zero.".to_string()),
        }
    }
}

/// The new length of something `length` long.
fn new_length(how: How, length: f64) -> f64 {
    match how {
        How::Add(d) => length + d,
        How::Percent(p) => length * p / 100.0,
        How::Total(t) => t,
    }
}

const NOTHING_LEFT: &str = "That would leave nothing of the object.";

/// Changes the length of the picked object at the end nearest the pick.
fn lengthen(cx: &mut Context<'_>, pick: Picked, how: How) -> Result<(), String> {
    let e = entity(cx, pick.handle)?;
    let shape = Shape::of(&e.kind).ok_or("Lengthen takes lines, arcs and open polylines.")?;
    let (lo, hi) = shape.domain();
    let at_end = shape.closest(pick.at).0 > (lo + hi) / 2.0;
    let kind = match (&e.kind, &shape) {
        (EntityKind::Line(l), _) => {
            let length = dist(l.start, l.end);
            let to = new_length(how, length);
            if to <= 1e-9 * length.max(1.0) || length <= 0.0 {
                return Err(NOTHING_LEFT.to_string());
            }
            let mut l = l.clone();
            if at_end {
                l.end = add(l.start, scale(unit(sub(l.end, l.start)), to));
            } else {
                l.start = add(l.end, scale(unit(sub(l.start, l.end)), to));
            }
            EntityKind::Line(l)
        }
        (EntityKind::Arc(a), Shape::Curve(Curve2::Arc { start, end, .. })) => {
            let sweep = end - start;
            let to = new_length(how, a.radius * sweep) / a.radius;
            if to <= 1e-12 {
                return Err(NOTHING_LEFT.to_string());
            }
            if to >= TAU {
                return Err("An arc cannot grow to a whole circle.".to_string());
            }
            let mut a = a.clone();
            if at_end {
                a.end_angle = (start + to).rem_euclid(TAU);
            } else {
                a.start_angle = (end - to).rem_euclid(TAU);
            }
            EntityKind::Arc(a)
        }
        (EntityKind::Polyline(p), _) if !p.closed => {
            let path = path_of(p);
            let length = path.length();
            let change = new_length(how, length) - length;
            let changed = if at_end {
                change_end(&path, change)?
            } else {
                change_end(&path.reversed(), change)?.reversed()
            };
            polyline_of(&changed, p.width, p.linetype_gen)
        }
        _ => return Err("Lengthen takes lines, arcs and open polylines.".to_string()),
    };
    set_kind(cx, pick.handle, kind)
}

/// An open path with its end segment made `change` longer.
fn change_end(path: &BulgePath, change: f64) -> Result<BulgePath, String> {
    let n = path.vertices.len();
    if n < 2 {
        return Err(NOTHING_LEFT.to_string());
    }
    let i = n - 2;
    let (p, q) = (path.vertices[i].at, path.vertices[n - 1].at);
    let bulge = path.vertices[i].bulge;
    let length = path.segment_length(i);
    let to = length + change;
    if to <= 1e-9 * length.max(1.0) {
        return Err("That would leave nothing of the end segment.".to_string());
    }
    let mut out = path.clone();
    if !is_arc(bulge) {
        out.vertices[n - 1].at = add(p, scale(unit(sub(q, p)), to));
        return Ok(out);
    }
    let (center, radius) = arc_center(p, q, bulge);
    let sweep = (to / radius).copysign(sweep_of(bulge));
    if sweep.abs() >= TAU {
        return Err("An arc segment cannot grow to a whole circle.".to_string());
    }
    let a0 = (p[1] - center[1]).atan2(p[0] - center[0]) + sweep;
    let end: P2 = [center[0] + radius * a0.cos(), center[1] + radius * a0.sin()];
    out.vertices[i].bulge = bulge_of(sweep);
    out.vertices[n - 1].at = end;
    Ok(out)
}
