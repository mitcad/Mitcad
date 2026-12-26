// SPDX-License-Identifier: MIT
//! Join (mitcad#4742): the objects selected made one. Lines on
//! one line become one line from end to end (across gaps); arcs of one
//! circle one arc counter-clockwise from the first selected (a circle
//! when they go round); lines, arcs and open polylines that meet end to
//! end one polyline, closed when its ends meet, keeping the polylines'
//! widths. The result keeps the first object's handle and properties; the
//! others are erased.

use std::f64::consts::TAU;

use mitcad_geom2d::bulge::{BulgePath, BulgeVertex, bulge_of};
use mitcad_geom2d::geometry::{Curve2, P2, add, angle_after, cross, dist, dot, scale, sub, unit};

use super::super::select::selected;
use super::super::{Ask, Command, Context, Request, Step, Value};
use super::{entity, path_of, polyline_of, replace_with};
use crate::entity::{
    Arc as ArcEntity, Circle as CircleEntity, Entity, EntityKind, Line as LineEntity,
};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};

/// The command `join`.
#[derive(Default)]
pub struct JoinCommand;

/// A new run of Join.
pub fn make_join() -> Box<dyn Command> {
    Box::new(JoinCommand)
}

impl Command for JoinCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        Request::new(Ask::Selection, "Objects to join")
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let handles = selected(value, cx.drafting, cx.space, |_| None)?;
        join(cx, &handles)?;
        Ok(Step::Done)
    }
}

/// Joins the objects into the first.
fn join(cx: &mut Context<'_>, handles: &[Handle]) -> Result<(), String> {
    if handles.len() < 2 {
        return Err("Select two or more objects to join.".to_string());
    }
    let entities = handles
        .iter()
        .map(|h| entity(cx, *h))
        .collect::<Result<Vec<Entity>, String>>()?;
    let size = entities
        .iter()
        .flat_map(|e| points_of(&e.kind))
        .fold(1.0_f64, |m, p| m.max(p[0].abs()).max(p[1].abs()));
    let tol = 1e-6 * size;
    let kind =
        match lines_on_one_line(&entities, tol).or_else(|| arcs_on_one_circle(&entities, tol)) {
            Some(kind) => kind,
            None => chain(&entities, tol)?,
        };
    replace_with(cx, handles[0], vec![kind])?;
    for h in &handles[1..] {
        replace_with(cx, *h, Vec::new())?;
    }
    Ok(())
}

/// The points an object's size is judged by.
fn points_of(kind: &EntityKind) -> Vec<P2> {
    match kind {
        EntityKind::Line(l) => vec![l.start, l.end],
        EntityKind::Arc(a) => vec![a.center],
        EntityKind::Polyline(p) => p.vertices.iter().map(|v| v.at).collect(),
        _ => Vec::new(),
    }
}

/// Lines all on the line of the first: one line over them all.
fn lines_on_one_line(entities: &[Entity], tol: f64) -> Option<EntityKind> {
    let lines: Vec<&LineEntity> = entities
        .iter()
        .map(|e| match &e.kind {
            EntityKind::Line(l) => Some(l),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    let first = lines.first()?;
    let dir = unit(sub(first.end, first.start));
    if dist(first.start, first.end) <= tol {
        return None;
    }
    let off = |p: P2| cross(dir, sub(p, first.start)).abs();
    if lines.iter().any(|l| off(l.start) > tol || off(l.end) > tol) {
        return None;
    }
    let along = |p: P2| dot(dir, sub(p, first.start));
    let (lo, hi) = lines
        .iter()
        .flat_map(|l| [along(l.start), along(l.end)])
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), t| {
            (lo.min(t), hi.max(t))
        });
    Some(EntityKind::Line(LineEntity {
        start: add(first.start, scale(dir, lo)),
        end: add(first.start, scale(dir, hi)),
    }))
}

/// Arcs all on the circle of the first: one arc counter-clockwise from the
/// first's start over them all, or the circle.
fn arcs_on_one_circle(entities: &[Entity], tol: f64) -> Option<EntityKind> {
    let arcs: Vec<&ArcEntity> = entities
        .iter()
        .map(|e| match &e.kind {
            EntityKind::Arc(a) => Some(a),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    let first = arcs.first()?;
    if arcs
        .iter()
        .any(|a| dist(a.center, first.center) > tol || (a.radius - first.radius).abs() > tol)
    {
        return None;
    }
    let s0 = first.start_angle;
    let mut reach = s0;
    for a in &arcs {
        let start = s0 + (a.start_angle - s0).rem_euclid(TAU);
        let sweep = angle_after(a.start_angle, a.end_angle) - a.start_angle;
        reach = reach.max(start + sweep);
    }
    if reach - s0 >= TAU - 1e-9 {
        return Some(EntityKind::Circle(CircleEntity {
            center: first.center,
            radius: first.radius,
        }));
    }
    Some(EntityKind::Arc(ArcEntity {
        center: first.center,
        radius: first.radius,
        start_angle: s0,
        end_angle: reach.rem_euclid(TAU),
    }))
}

/// An object as a path from its start to its end.
fn path_from(kind: &EntityKind) -> Result<BulgePath, String> {
    let refusal = "Join takes lines, arcs and open polylines.";
    match kind {
        EntityKind::Line(l) => Ok(BulgePath::new(
            vec![BulgeVertex::at(l.start), BulgeVertex::at(l.end)],
            false,
        )),
        EntityKind::Arc(a) => {
            let sweep = angle_after(a.start_angle, a.end_angle) - a.start_angle;
            let curve = Curve2::Arc {
                center: a.center,
                radius: a.radius,
                start: a.start_angle,
                end: a.start_angle + sweep,
            };
            let (start, end) = curve.ends().ok_or(refusal)?;
            Ok(BulgePath::new(
                vec![
                    BulgeVertex {
                        at: start,
                        bulge: bulge_of(sweep),
                        widths: [0.0; 2],
                    },
                    BulgeVertex::at(end),
                ],
                false,
            ))
        }
        EntityKind::Polyline(p) if !p.closed && p.vertices.len() >= 2 => {
            let mut path = path_of(p);
            // A polyline's constant width goes to its segments.
            if p.width > 0.0 {
                for v in &mut path.vertices {
                    if v.widths == [0.0; 2] {
                        v.widths = [p.width; 2];
                    }
                }
            }
            Ok(path)
        }
        EntityKind::Polyline(_) => Err("A closed polyline cannot be joined.".to_string()),
        _ => Err(refusal.to_string()),
    }
}

/// Objects that meet end to end as one polyline.
fn chain(entities: &[Entity], tol: f64) -> Result<EntityKind, String> {
    let mut paths = entities
        .iter()
        .map(|e| path_from(&e.kind))
        .collect::<Result<Vec<_>, String>>()?;
    let mut joined = paths.remove(0);
    let near = |a: P2, b: P2| dist(a, b) <= tol;
    let ends = |p: &BulgePath| (p.vertices[0].at, p.vertices[p.vertices.len() - 1].at);
    while !paths.is_empty() {
        let (start, end) = ends(&joined);
        let found = paths.iter().position(|p| {
            let (a, b) = ends(p);
            near(a, end) || near(b, end) || near(a, start) || near(b, start)
        });
        let Some(i) = found else {
            return Err("The objects do not meet end to end.".to_string());
        };
        let next = paths.remove(i);
        let (a, b) = ends(&next);
        if near(a, end) {
            joined.append(&next);
        } else if near(b, end) {
            joined.append(&next.reversed());
        } else if near(b, start) {
            let mut before = next;
            before.append(&joined);
            joined = before;
        } else {
            let mut before = next.reversed();
            before.append(&joined);
            joined = before;
        }
    }
    let (start, end) = ends(&joined);
    if joined.vertices.len() > 2 && near(start, end) {
        joined.vertices.pop();
        joined.closed = true;
    }
    // The first object's setting, as its other properties.
    let linetype_gen = matches!(&entities[0].kind, EntityKind::Polyline(p) if p.linetype_gen);
    Ok(polyline_of(&joined, 0.0, linetype_gen))
}
