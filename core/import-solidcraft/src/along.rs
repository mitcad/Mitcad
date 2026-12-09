// SPDX-License-Identifier: MIT
//! Paths of the reference forms of format 80 (mitcad#3969): a Plane or
//! Point Along Path with Tangent chain (`chain`), and a Plane Along Path
//! that lies along its path (`lie_along`).
//!
//! - **A chain of edges** is MitCad's path of the edges, in order: the
//!   group of the kernel's tangent chains (the edges a fillet's tangent
//!   chain takes, as SolidCraft's walk takes Fillet's) that holds the
//!   picked edge, from the far end behind it, through it the way it runs,
//!   to the far end ahead; a closed chain from the picked edge's start.
//! - **A chain of sketch curves** is MitCad's path of the curves, walked
//!   in the file's sketch as SolidCraft walks it: the curves of the picked
//!   curve's kind (drawn or construction; infinite lines and centerlines
//!   left out) whose ends meet with their directions within 2 degrees.
//!   A chain that branches is refused, as SolidCraft refuses it; a fit
//!   spline in the chain is not walked (its end directions are its fit's).
//! - **A plane lying along a sketch path** holds the path's tangent and
//!   stands square to the sketch's plane, facing out of the way the path
//!   turns in all (SolidCraft's `plane_along_path`): MitCad's Plane
//!   Perpendicular to Face at Point on the sketch's plane, through a hidden
//!   Point Along Path, its x axis the tangent (a hidden Plane Along Path at
//!   the same position as the reference), reversed where the turn faces
//!   the other way. Lines, arcs and conics give the turn exactly; a path
//!   along an edge of the model, or through a spline, is not resolved.

use mitcad_model::{BodyUid, ComponentUid, Datum, EdgeName, Kernel};
use mitcad_solidcraft::kinds::{Expr, GeoRef};
use mitcad_solidcraft::sketch::{CurveKind, Sketch};
use serde_json::{Value, json};

use super::Importer;
use super::planes::{Frame, PlaneMade};
use mitcad_import_base::geom::{distance, dot, scale};

/// SolidCraft's Tangent chain angle (`solidcraft_geom::TANGENT_CHAIN`).
const TANGENT_CHAIN: f64 = 2.0 * std::f64::consts::PI / 180.0;

/// Sketch points closer than this meet (mm).
const MEET: f64 = 1e-6;

/// Where a sketch curve starts and ends and which way it runs there (unit
/// directions; none where the import does not know it: a fit spline's).
#[derive(Debug, Clone, Copy)]
struct Ends {
    start: [f64; 2],
    end: [f64; 2],
    leave: Option<[f64; 2]>,
    arrive: Option<[f64; 2]>,
}

impl<K: Kernel> Importer<'_, '_, K> {
    /// A path with Tangent chain on (format 80) as a MitCad path
    /// reference: the edges or sketch curves of the chain the picked one
    /// starts, in walking order.
    pub(super) fn chain_path_of(
        &mut self,
        g: &GeoRef,
        component: ComponentUid,
        notes: &mut Vec<String>,
    ) -> Result<Value, String> {
        match g {
            GeoRef::Edge { at, .. } => {
                let (body, edge) = self.edge_at(component, None, *at)?;
                let edges = self.edge_chain(body, &edge)?;
                Ok(json!({"body": body.to_string(), "edges": edges}))
            }
            GeoRef::SketchCurve { sketch, curve } => {
                let s = self
                    .sketches
                    .get(sketch)
                    .ok_or("the sketch did not come in")?;
                if s.spatial
                    .as_ref()
                    .is_some_and(|sp| sp.wire(curve).is_some())
                {
                    return Err(
                        "a tangent chain of 3D curves, which this import does not walk".to_owned(),
                    );
                }
                let chain = sketch_chain(&s.sketch, curve)?;
                if chain.len() < 2 {
                    return self.path_of(g, component, notes);
                }
                let curves: Vec<String> = chain
                    .iter()
                    .map(|(id, _)| s.curve(id))
                    .collect::<Result<_, _>>()?;
                Ok(json!({"sketch": s.uid.to_string(), "curves": curves}))
            }
            other => Err(format!("{other:?} is not a path")),
        }
    }

    /// The edges of `edge`'s tangent chain on `body` in walking order;
    /// the edge alone where it is in no chain.
    fn edge_chain(&self, body: BodyUid, edge: &str) -> Result<Vec<String>, String> {
        let kernel = self.doc.kernel();
        let shape = self
            .doc
            .body_shape(body)
            .ok_or("the body of the path is gone")?;
        let chains = kernel
            .tangent_chains(shape, false)
            .map_err(|e| e.to_string())?;
        let Some(group) = chains.into_iter().find(|g| g.iter().any(|n| n == edge)) else {
            return Ok(vec![edge.to_owned()]);
        };
        let mut pieces = Vec::new();
        for name in group {
            let parsed: EdgeName = name.parse().map_err(|_| format!("edge {name}"))?;
            let g = kernel
                .edge_geometry(shape, &parsed)
                .map_err(|e| e.to_string())?;
            let (start, end) = super::refs::curve_ends(g);
            pieces.push((name, start, end));
        }
        let picked = pieces
            .iter()
            .position(|(n, ..)| n == edge)
            .ok_or("the picked edge is not in its chain")?;
        let order = walk(
            picked,
            pieces.len(),
            |i| (pieces[i].1, pieces[i].2),
            |a, b| distance(a, b) <= super::refs::REACH,
        )?;
        Ok(order
            .into_iter()
            .map(|(i, _)| pieces[i].0.clone())
            .collect())
    }

    /// The plane reference of the sketch the file's feature `sketch` made
    /// (format 78's `sketch_plane`): the plane the MitCad sketch lies on,
    /// found again on each recompute.
    pub(super) fn sketch_plane_geom(&self, sketch: u64) -> Result<Value, String> {
        let s = self
            .sketches
            .get(&sketch)
            .ok_or("the sketch did not come in")?;
        let feature = self
            .doc
            .feature(s.uid)
            .ok_or("the sketch did not come in")?;
        let mitcad_model::FeatureDef::Sketch(def) = &feature.def else {
            return Err("a 3D sketch, which lies on no plane".to_owned());
        };
        let plane = serde_json::to_value(&def.plane).map_err(|e| e.to_string())?;
        Ok(match plane {
            Value::Object(o) if o.contains_key("developed") => {
                return Err(
                    "the plane of a sketch on a developed face, which this import does not resolve"
                        .to_owned(),
                );
            }
            Value::Object(o) => {
                let mut face = serde_json::Map::new();
                for key in ["face", "body"] {
                    if let Some(v) = o.get(key) {
                        face.insert(key.to_owned(), v.clone());
                    }
                }
                Value::Object(face)
            }
            other => other,
        })
    }

    /// A Plane Along Path that lies along its path (format 80's
    /// `lie_along`), see the module documentation.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn lying_along(
        &mut self,
        path: &GeoRef,
        t: &Expr,
        t_name: Option<&str>,
        chain: bool,
        component: ComponentUid,
        final_name: Option<&str>,
        mut notes: Vec<String>,
    ) -> Result<PlaneMade, String> {
        let GeoRef::SketchCurve { sketch, curve } = path else {
            return Err(match path {
                GeoRef::Edge { .. } => {
                    "a plane lying along an edge of the model, which this import does not resolve"
                        .to_owned()
                }
                other => format!("{other:?} is not a path"),
            });
        };
        let s = self
            .sketches
            .get(sketch)
            .ok_or("the sketch did not come in")?;
        let curves = if chain {
            sketch_chain(&s.sketch, curve)?
        } else {
            vec![(curve.clone(), false)]
        };
        let turn = path_turn(&s.sketch, &curves)?;
        let up = scale(s.frame.normal(), turn.signum());
        let sketch_plane = self.sketch_plane_geom(*sketch)?;
        let path_ref = if chain {
            self.chain_path_of(path, component, &mut notes)?
        } else {
            self.path_of(path, component, &mut notes)?
        };
        let slot = self.params.slot(self.doc, t_name, t.as_str())?;
        let point = self.add_helper(
            &json!({"type": "construction_point", "definition": {"type": "along_path",
                "path": path_ref, "distance": slot, "physical": false}}),
            component,
        )?;
        // The same position: the parameter the point's slot made.
        let again = slot
            .split_once('=')
            .map_or_else(|| slot.clone(), |(n, _)| n.trim().to_owned());
        let across = self.add_helper(
            &json!({"type": "construction_plane", "definition": {"type": "along_path",
                "path": path_ref, "distance": again, "physical": false}}),
            component,
        )?;
        let face_normal = self.mitcad_frame(&sketch_plane)?.normal();
        let mut def = json!({"type": "construction_plane", "definition": {
            "type": "perpendicular_at_point", "face": sketch_plane,
            "point": point.to_string(), "reference": across.to_string()}});
        if dot(up, face_normal) < 0.0 {
            def["flip"] = json!(true);
        }
        let uid = self.add_plane(&def, component, final_name)?;
        let world = self
            .doc
            .datum(uid.parse().map_err(|_| "a feature id")?)
            .and_then(|d| match d {
                Datum::Plane(p) => Some(Frame {
                    o: p.origin,
                    x: p.x_axis,
                    y: p.y_axis,
                }),
                _ => None,
            });
        notes.push("the side the plane faces is the one the path's turn gives now".to_owned());
        Ok(PlaneMade {
            geom: json!(uid),
            world,
            notes,
        })
    }
}

/// The curves of the chain `curve` starts in `sketch`, in walking order,
/// each with whether the walk runs against its own direction: the curve
/// alone where nothing continues it.
fn sketch_chain(sketch: &Sketch, curve: &str) -> Result<Vec<(String, bool)>, String> {
    let picked = sketch
        .curves
        .iter()
        .find(|c| c.id == curve)
        .ok_or_else(|| format!("the sketch has no curve {curve}"))?;
    if picked.infinite || picked.centerline {
        return Ok(vec![(curve.to_owned(), false)]);
    }
    let Some(own) = curve_ends(sketch, &picked.kind) else {
        // A closed curve is its own path.
        return Ok(vec![(curve.to_owned(), false)]);
    };
    let mut ids = vec![curve.to_owned()];
    let mut ends = vec![own];
    for c in &sketch.curves {
        if c.id == curve || c.infinite || c.centerline || c.construction != picked.construction {
            continue;
        }
        if let Some(e) = curve_ends(sketch, &c.kind) {
            ids.push(c.id.clone());
            ends.push(e);
        }
    }
    let order = walk_smooth(&ends)?;
    Ok(order
        .into_iter()
        .map(|(i, r)| (ids[i].clone(), r))
        .collect())
}

/// The ends of an open sketch curve; none for a closed one or a curve
/// whose points are missing.
fn curve_ends(sketch: &Sketch, kind: &CurveKind) -> Option<Ends> {
    let at = |i: usize| sketch.points.get(i).map(|p| p.pos);
    let along = |a: [f64; 2], b: [f64; 2]| unit2([b[0] - a[0], b[1] - a[1]]);
    match kind {
        CurveKind::Line { a, b } => {
            let (a, b) = (at(*a)?, at(*b)?);
            Some(Ends {
                start: a,
                end: b,
                leave: along(a, b),
                arrive: along(a, b),
            })
        }
        CurveKind::Arc { c, a, b } => {
            let (c, a, b) = (at(*c)?, at(*a)?, at(*b)?);
            // Counter-clockwise: the radius turned a quarter.
            let ccw = |p: [f64; 2]| unit2([c[1] - p[1], p[0] - c[0]]);
            Some(Ends {
                start: a,
                end: b,
                leave: ccw(a),
                arrive: ccw(b),
            })
        }
        CurveKind::Conic { a, b, apex, .. } => {
            let (a, b, apex) = (at(*a)?, at(*b)?, at(*apex)?);
            Some(Ends {
                start: a,
                end: b,
                leave: along(a, apex),
                arrive: along(apex, b),
            })
        }
        CurveKind::Spline {
            pts,
            control,
            periodic,
            ..
        } if !*periodic && pts.len() >= 2 => {
            let first = at(pts[0])?;
            let last = at(*pts.last()?)?;
            if !*control {
                return Some(Ends {
                    start: first,
                    end: last,
                    leave: None,
                    arrive: None,
                });
            }
            // A clamped spline leaves along its first leg and arrives
            // along its last.
            let second = at(pts[1])?;
            let before = at(pts[pts.len() - 2])?;
            Some(Ends {
                start: first,
                end: last,
                leave: along(first, second),
                arrive: along(before, last),
            })
        }
        _ => None,
    }
}

fn unit2(v: [f64; 2]) -> Option<[f64; 2]> {
    let l = v[0].hypot(v[1]);
    (l > 1e-12).then(|| [v[0] / l, v[1] / l])
}

fn meets(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) <= MEET
}

/// The chain of sketch curves from curve 0, walked where the next curve
/// goes on within [`TANGENT_CHAIN`] of the way the walk runs.
fn walk_smooth(ends: &[Ends]) -> Result<Vec<(usize, bool)>, String> {
    let n = ends.len();
    let mut used = vec![false; n];
    used[0] = true;
    // From a point running along a direction: the curves that go on.
    let step = |used: &[bool],
                at: [f64; 2],
                way: Option<[f64; 2]>|
     -> Result<Option<(usize, bool)>, String> {
        let Some(way) = way else {
            return Err(
                "a tangent chain through a fit spline, which this import does not walk".to_owned(),
            );
        };
        let mut found = None;
        for (j, e) in ends.iter().enumerate() {
            if used[j] {
                continue;
            }
            let goes = if meets(e.start, at) {
                Some((false, e.leave))
            } else if meets(e.end, at) {
                Some((true, e.arrive.map(|d| [-d[0], -d[1]])))
            } else {
                None
            };
            let Some((reversed, dir)) = goes else {
                continue;
            };
            let Some(dir) = dir else {
                return Err(
                    "a tangent chain through a fit spline, which this import does not walk"
                        .to_owned(),
                );
            };
            let cos = (way[0] * dir[0] + way[1] * dir[1]).clamp(-1.0, 1.0);
            if cos.acos() <= TANGENT_CHAIN {
                if found.is_some() {
                    return Err(
                        "the tangent chain branches at a point, so it has no one way round"
                            .to_owned(),
                    );
                }
                found = Some((j, reversed));
            }
        }
        Ok(found)
    };
    // Ahead, from the picked curve's end.
    let mut ahead = Vec::new();
    let (mut at, mut way) = (ends[0].end, ends[0].arrive);
    let mut closed = false;
    while let Some((j, reversed)) = step(&used, at, way)? {
        used[j] = true;
        ahead.push((j, reversed));
        let e = ends[j];
        (at, way) = if reversed {
            (e.start, e.leave.map(|d| [-d[0], -d[1]]))
        } else {
            (e.end, e.arrive)
        };
        if meets(at, ends[0].start) {
            closed = true;
            break;
        }
    }
    let mut behind = Vec::new();
    if !closed {
        // Behind, from the picked curve's start, the other way.
        let (mut at, mut way) = (ends[0].start, ends[0].leave.map(|d| [-d[0], -d[1]]));
        while let Some((j, reversed)) = step(&used, at, way)? {
            used[j] = true;
            // The path runs the other way from this walk.
            behind.push((j, !reversed));
            let e = ends[j];
            (at, way) = if reversed {
                (e.start, e.leave.map(|d| [-d[0], -d[1]]))
            } else {
                (e.end, e.arrive)
            };
        }
    }
    behind.reverse();
    behind.push((0, false));
    behind.extend(ahead);
    Ok(behind)
}

/// Pieces given by their ends in walking order from `picked`: from the far
/// end behind it, through it, to the far end ahead (a closed run from
/// `picked`). Two pieces at one end of another are a branch.
fn walk(
    picked: usize,
    n: usize,
    ends: impl Fn(usize) -> ([f64; 3], [f64; 3]),
    meet: impl Fn([f64; 3], [f64; 3]) -> bool,
) -> Result<Vec<(usize, bool)>, String> {
    let mut used = vec![false; n];
    used[picked] = true;
    let next = |used: &[bool], at: [f64; 3]| -> Result<Option<(usize, bool)>, String> {
        let mut found = None;
        for (j, done) in used.iter().enumerate() {
            if *done {
                continue;
            }
            let (s, e) = ends(j);
            let hit = if meet(s, at) {
                Some((j, false))
            } else if meet(e, at) {
                Some((j, true))
            } else {
                None
            };
            if hit.is_some() {
                if found.is_some() {
                    return Err(
                        "the tangent chain branches at a vertex, so it has no one way round"
                            .to_owned(),
                    );
                }
                found = hit;
            }
        }
        Ok(found)
    };
    let (start, mut at) = ends(picked);
    let mut ahead = Vec::new();
    let mut closed = false;
    while let Some((j, reversed)) = next(&used, at)? {
        used[j] = true;
        ahead.push((j, reversed));
        let (s, e) = ends(j);
        at = if reversed { s } else { e };
        if meet(at, start) {
            closed = true;
            break;
        }
    }
    let mut behind = Vec::new();
    if !closed {
        let mut at = start;
        while let Some((j, reversed)) = next(&used, at)? {
            used[j] = true;
            behind.push((j, !reversed));
            let (s, e) = ends(j);
            at = if reversed { s } else { e };
        }
    }
    behind.reverse();
    behind.push((picked, false));
    behind.extend(ahead);
    Ok(behind)
}

/// How far a sketch path of `curves` (in walking order, each reversed or
/// not) turns in all about the sketch's normal (radians, counter-clockwise
/// positive): the side SolidCraft's plane along the path faces. A path
/// that turns as much each way takes its first turn's; a straight one is
/// refused, as SolidCraft refuses it.
fn path_turn(sketch: &Sketch, curves: &[(String, bool)]) -> Result<f64, String> {
    let mut turns = Vec::new();
    let mut last: Option<[f64; 2]> = None;
    for (id, reversed) in curves {
        let c = sketch
            .curves
            .iter()
            .find(|c| &c.id == id)
            .ok_or_else(|| format!("the sketch has no curve {id}"))?;
        let at = |i: usize| {
            sketch
                .points
                .get(i)
                .map(|p| p.pos)
                .ok_or("a curve of the path has a point the sketch does not have")
        };
        let sign = if *reversed { -1.0 } else { 1.0 };
        let (turn, leave, arrive) = match &c.kind {
            CurveKind::Line { a, b } => {
                let (a, b) = (at(*a)?, at(*b)?);
                let d = unit2([b[0] - a[0], b[1] - a[1]]).ok_or("a line of no length")?;
                (0.0, d, d)
            }
            CurveKind::Arc { c: m, a, b } => {
                let (m, a, b) = (at(*m)?, at(*a)?, at(*b)?);
                let from = (a[1] - m[1]).atan2(a[0] - m[0]);
                let to = (b[1] - m[1]).atan2(b[0] - m[0]);
                let mut sweep = (to - from).rem_euclid(std::f64::consts::TAU);
                if sweep <= 1e-12 {
                    sweep = std::f64::consts::TAU;
                }
                let ccw = |p: [f64; 2]| unit2([m[1] - p[1], p[0] - m[0]]);
                (
                    sweep,
                    ccw(a).ok_or("an arc of no radius")?,
                    ccw(b).ok_or("an arc of no radius")?,
                )
            }
            CurveKind::Circle { .. } => (std::f64::consts::TAU, [1.0, 0.0], [1.0, 0.0]),
            CurveKind::Conic { a, b, apex, .. } => {
                let (a, b, apex) = (at(*a)?, at(*b)?, at(*apex)?);
                let leave = unit2([apex[0] - a[0], apex[1] - a[1]]).ok_or("a conic of no size")?;
                let arrive = unit2([b[0] - apex[0], b[1] - apex[1]]).ok_or("a conic of no size")?;
                (angle_between(leave, arrive), leave, arrive)
            }
            _ => {
                return Err(
                    "a plane lying along a spline or an ellipse, which this import does not resolve"
                        .to_owned(),
                );
            }
        };
        let (leave, arrive) = if *reversed {
            ([-arrive[0], -arrive[1]], [-leave[0], -leave[1]])
        } else {
            (leave, arrive)
        };
        if let Some(before) = last {
            turns.push(angle_between(before, leave));
        }
        turns.push(sign * turn);
        last = Some(arrive);
    }
    let total: f64 = turns.iter().sum();
    let sense = if total.abs() > 1e-9 {
        total
    } else {
        turns
            .iter()
            .copied()
            .find(|a| a.abs() > 1e-9)
            .unwrap_or(0.0)
    };
    if sense == 0.0 {
        return Err(
            "a plane lying along a straight path, which turns in no plane for the plane to lie in"
                .to_owned(),
        );
    }
    Ok(sense)
}

/// The signed angle from `a` to `b` (unit directions; counter-clockwise
/// positive).
fn angle_between(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sketch(json: serde_json::Value) -> Sketch {
        serde_json::from_value(json).unwrap()
    }

    /// A line, a quarter arc going on from it and a line going on from
    /// the arc: picked in the middle, the chain runs from the first line;
    /// a line at a corner is not taken.
    #[test]
    fn a_sketch_chain_runs_through_smooth_joints_only() {
        let s = sketch(json!({
            "points": [
                {"id": "origin", "pos": [0, 0]},
                {"id": "p1", "pos": [0, 0]}, {"id": "p2", "pos": [10, 0]},
                {"id": "p3", "pos": [10, 5]}, {"id": "p4", "pos": [15, 5]},
                {"id": "p5", "pos": [15, 15]}, {"id": "p6", "pos": [0, -10]}],
            "curves": [
                {"id": "l1", "type": "line", "a": 1, "b": 2},
                {"id": "a1", "type": "arc", "c": 3, "a": 2, "b": 4},
                {"id": "l2", "type": "line", "a": 4, "b": 5},
                {"id": "l3", "type": "line", "a": 1, "b": 6}]
        }));
        let chain = sketch_chain(&s, "a1").unwrap();
        let ids: Vec<&str> = chain.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, ["l1", "a1", "l2"]);
        // The arc turns a quarter counter-clockwise: the plane along it
        // faces out of that turn.
        let turn = path_turn(&s, &chain).unwrap();
        assert!((turn - std::f64::consts::FRAC_PI_2).abs() < 1e-9, "{turn}");
        // A straight line turns in no plane.
        assert!(path_turn(&s, &[("l1".to_owned(), false)]).is_err());
    }

    /// Three pieces meeting at one point are a branch.
    #[test]
    fn a_branching_chain_is_refused() {
        let s = sketch(json!({
            "points": [
                {"id": "origin", "pos": [0, 0]},
                {"id": "p1", "pos": [0, 0]}, {"id": "p2", "pos": [10, 0]},
                {"id": "p3", "pos": [20, 0]}, {"id": "p4", "pos": [20, 0]}],
            "curves": [
                {"id": "l1", "type": "line", "a": 1, "b": 2},
                {"id": "l2", "type": "line", "a": 2, "b": 3},
                {"id": "l3", "type": "line", "a": 2, "b": 4}]
        }));
        assert!(sketch_chain(&s, "l1").unwrap_err().contains("branches"));
    }
}
