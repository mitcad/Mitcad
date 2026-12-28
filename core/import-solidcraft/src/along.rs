// SPDX-License-Identifier: MIT
//! Paths of the reference forms of format 80 (mitcad#3969, mitcad#3981): a
//! Plane or Point Along Path with Tangent chain (`chain`), and a Plane
//! Along Path that lies along its path (`lie_along`).
//!
//! - **A chain of edges** is MitCad's path of the edges, in order: the
//!   group of the kernel's tangent chains (the edges a fillet's tangent
//!   chain takes, as SolidCraft's walk takes Fillet's) that holds the
//!   picked edge, from the far end behind it, through it the way it runs,
//!   to the far end ahead; a closed chain from the picked edge's start.
//! - **A chain of sketch curves** is MitCad's path of the curves, walked
//!   as SolidCraft walks it: the curves of the picked curve's kind (drawn
//!   or construction; infinite lines and centerlines left out), with drawn
//!   ones the sketch's 3D curves, whose ends meet with their directions
//!   within 2 degrees. A chain that branches is refused, as SolidCraft
//!   refuses it. Lines, arcs, conics and control splines give their ends
//!   and directions from the file's points; a fit spline's and a 3D
//!   curve's are read from the MitCad sketch's curve (mitcad#3981), whose
//!   fit runs through the same points. A chain of curves is a sketch's
//!   path of the curves, a chain of 3D curves the 3D sketch's; a chain
//!   that runs from the curves on into the 3D curves is refused, as one
//!   MitCad path takes the curves of one sketch.
//! - **A plane lying along a path** (mitcad#3981) is MitCad's Plane Lying
//!   Along Path on the same path at the same position
//!   (`construction_plane` `lying_along_path`): it holds the path's
//!   tangent, stands square to the plane the path turns in and faces out
//!   of its turn, or out of the material where a face beside an edge of
//!   the model decides it, worked out from the path on every recompute as
//!   SolidCraft's `plane_along_path` works it out; along any path the
//!   import takes (a sketch's lines, arcs, conics, ellipses and splines, a
//!   3D curve, an edge, a chain of them).

use mitcad_model::datum::PathParameter;
use mitcad_model::{BodyUid, ComponentUid, EdgeName, Kernel, PathRef};
use mitcad_solidcraft::inputs::Kind;
use mitcad_solidcraft::kinds::{Expr, GeoRef};
use mitcad_solidcraft::sketch::{CurveKind, Sketch};
use serde_json::{Value, json};

use super::Importer;
use super::planes::{Frame, PlaneMade};
use super::sketch::SketchMade;
use mitcad_import_base::geom::{distance, dot, scale, unit};

/// SolidCraft's Tangent chain angle (`solidcraft_geom::TANGENT_CHAIN`).
const TANGENT_CHAIN: f64 = 2.0 * std::f64::consts::PI / 180.0;

/// Curve ends closer than this meet (mm): the file's own points, and the
/// MitCad curves' ends, which its sketches solve onto them.
const MEET: f64 = 1e-5;

type Vec3 = [f64; 3];

/// Where a curve of a chain starts and ends, in its component's
/// coordinates, and which way it runs there (unit directions).
#[derive(Debug, Clone, Copy)]
struct Ends {
    start: Vec3,
    end: Vec3,
    leave: Vec3,
    arrive: Vec3,
}

impl Ends {
    fn reversed(self) -> Self {
        Ends {
            start: self.end,
            end: self.start,
            leave: scale(self.arrive, -1.0),
            arrive: scale(self.leave, -1.0),
        }
    }
}

/// What the file's points tell of a sketch curve's ends.
enum FileEnds {
    /// A closed curve, its own path.
    Closed,
    Known(Ends),
    /// A fit spline from `start`: its directions are its fit's.
    Fit {
        start: Vec3,
    },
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
                let chain = self.curve_chain(*sketch, curve)?;
                if chain.len() < 2 {
                    return self.path_of(g, component, notes);
                }
                let s = self
                    .sketches
                    .get(sketch)
                    .ok_or("the sketch did not come in")?;
                let spatial = |id: &str| s.spatial.as_ref().is_some_and(|sp| sp.wire(id).is_some());
                let ids: Vec<String> = chain.iter().map(|(id, _)| id.clone()).collect();
                if ids.iter().all(|id| spatial(id)) {
                    // A 3D sketch's path runs through its first curve the
                    // way that curve runs, the other way when reversed.
                    let sp = s.spatial.as_ref().ok_or("the 3D curves did not come in")?;
                    let mut path = sp.path(&ids)?;
                    if chain[0].1 {
                        path["reversed"] = json!(true);
                    }
                    return Ok(path);
                }
                if ids.iter().any(|id| spatial(id)) {
                    return Err(
                        "a tangent chain that runs from the sketch's curves on into its 3D curves, which one MitCad path does not hold"
                            .to_owned(),
                    );
                }
                let curves: Vec<String> =
                    ids.iter().map(|id| s.curve(id)).collect::<Result<_, _>>()?;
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

    /// The curves of the chain the sketch's curve or 3D curve `curve`
    /// starts, in walking order, each with whether the walk runs against
    /// its own direction: the curve alone where nothing continues it.
    fn curve_chain(&self, sketch: u64, curve: &str) -> Result<Vec<(String, bool)>, String> {
        let s = self
            .sketches
            .get(&sketch)
            .ok_or("the sketch did not come in")?;
        let picked = s.sketch.curves.iter().find(|c| c.id == curve);
        if picked.is_some_and(|c| c.infinite || c.centerline) {
            return Ok(vec![(curve.to_owned(), false)]);
        }
        let Some(own) = self.chain_ends(s, curve)? else {
            // A closed curve is its own path.
            return Ok(vec![(curve.to_owned(), false)]);
        };
        let construction = picked.is_some_and(|c| c.construction);
        let mut ids = vec![curve.to_owned()];
        let mut ends = vec![own];
        let mut others: Vec<&str> = s
            .sketch
            .curves
            .iter()
            .filter(|c| !c.infinite && !c.centerline && c.construction == construction)
            .map(|c| c.id.as_str())
            .collect();
        if !construction && let Some(sp) = &s.spatial {
            others.extend(sp.wires.iter().map(|w| w.id.as_str()));
        }
        for id in others {
            if id == curve {
                continue;
            }
            // A curve that cannot be read is no part of the chain.
            if let Ok(Some(e)) = self.chain_ends(s, id) {
                ids.push(id.to_owned());
                ends.push(e);
            }
        }
        let order = walk_smooth(&ends)?;
        Ok(order
            .into_iter()
            .map(|(i, r)| (ids[i].clone(), r))
            .collect())
    }

    /// The ends of a sketch's curve or 3D curve for a chain; none for a
    /// closed one.
    fn chain_ends(&self, s: &SketchMade, id: &str) -> Result<Option<Ends>, String> {
        if let Some(sp) = &s.spatial
            && let Some(w) = sp.wire(id)
        {
            let read = self.read_ends(&sp.path(&[id.to_owned()])?)?;
            if distance(read.start, read.end) <= MEET {
                return Ok(None);
            }
            return Ok(Some(match w.pts.first() {
                Some(first) => from_start(read, *first),
                None => read,
            }));
        }
        let c = s
            .sketch
            .curves
            .iter()
            .find(|c| c.id == id)
            .ok_or_else(|| format!("the sketch has no curve {id}"))?;
        match file_ends(&s.sketch, &s.frame, &c.kind) {
            FileEnds::Closed => Ok(None),
            FileEnds::Known(e) => Ok(Some(e)),
            FileEnds::Fit { start } => {
                let path = json!({"sketch": s.uid.to_string(), "curve": s.curve(id)?});
                Ok(Some(from_start(self.read_ends(&path)?, start)))
            }
        }
    }

    /// The ends of a MitCad path and its directions there, as the
    /// document reads them now.
    fn read_ends(&self, path: &Value) -> Result<Ends, String> {
        let path: PathRef = serde_json::from_value(path.clone()).map_err(|e| e.to_string())?;
        let a = self
            .doc
            .resolve_path_point(&path, PathParameter::Fraction(0.0))?;
        let b = self
            .doc
            .resolve_path_point(&path, PathParameter::Fraction(1.0))?;
        let (Some(leave), Some(arrive)) = (unit(a.tangent), unit(b.tangent)) else {
            return Err("a curve of the chain has no direction at an end".to_owned());
        };
        Ok(Ends {
            start: a.point,
            end: b.point,
            leave,
            arrive,
        })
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
        let path_ref = if chain {
            self.chain_path_of(path, component, &mut notes)?
        } else {
            self.path_of(path, component, &mut notes)?
        };
        let slot = self
            .params
            .slot(self.doc, t_name, t.as_str(), Kind::Unitless)?;
        self.constructed(
            json!({"type": "lying_along_path", "path": path_ref, "distance": slot,
                "physical": false}),
            component,
            final_name,
            notes,
        )
    }
}

/// `e` running from the end nearer `start`.
fn from_start(e: Ends, start: Vec3) -> Ends {
    if distance(e.end, start) < distance(e.start, start) {
        e.reversed()
    } else {
        e
    }
}

/// What the file's points tell of a sketch curve's ends, in component
/// coordinates through the sketch's `frame`.
fn file_ends(sketch: &Sketch, frame: &Frame, kind: &CurveKind) -> FileEnds {
    let at = |i: usize| sketch.points.get(i).map(|p| p.pos);
    let along = |a: [f64; 2], b: [f64; 2]| unit(frame.direction([b[0] - a[0], b[1] - a[1]]));
    let known =
        |a: [f64; 2], b: [f64; 2], leave: Option<Vec3>, arrive: Option<Vec3>| match (leave, arrive)
        {
            (Some(leave), Some(arrive)) => FileEnds::Known(Ends {
                start: frame.point(a),
                end: frame.point(b),
                leave,
                arrive,
            }),
            // Points missing or on each other: no curve to walk.
            _ => FileEnds::Closed,
        };
    let missing = FileEnds::Closed;
    match kind {
        CurveKind::Line { a, b } => {
            let (Some(a), Some(b)) = (at(*a), at(*b)) else {
                return missing;
            };
            known(a, b, along(a, b), along(a, b))
        }
        CurveKind::Arc { c, a, b } => {
            let (Some(c), Some(a), Some(b)) = (at(*c), at(*a), at(*b)) else {
                return missing;
            };
            // Counter-clockwise: the radius turned a quarter.
            let ccw = |p: [f64; 2]| unit(frame.direction([c[1] - p[1], p[0] - c[0]]));
            known(a, b, ccw(a), ccw(b))
        }
        CurveKind::Conic { a, b, apex, .. } => {
            let (Some(a), Some(b), Some(apex)) = (at(*a), at(*b), at(*apex)) else {
                return missing;
            };
            known(a, b, along(a, apex), along(apex, b))
        }
        CurveKind::Spline {
            pts,
            control,
            periodic,
            ..
        } if !*periodic && pts.len() >= 2 => {
            let (Some(first), Some(last)) = (at(pts[0]), pts.last().and_then(|i| at(*i))) else {
                return missing;
            };
            if !*control {
                return FileEnds::Fit {
                    start: frame.point(first),
                };
            }
            // A clamped spline leaves along its first leg and arrives
            // along its last.
            let (Some(second), Some(before)) = (at(pts[1]), at(pts[pts.len() - 2])) else {
                return missing;
            };
            known(first, last, along(first, second), along(before, last))
        }
        _ => FileEnds::Closed,
    }
}

/// The chain of curves from curve 0, walked where the next curve goes on
/// within [`TANGENT_CHAIN`] of the way the walk runs: in walking order,
/// each with whether the walk runs against its own direction.
fn walk_smooth(ends: &[Ends]) -> Result<Vec<(usize, bool)>, String> {
    let n = ends.len();
    let mut used = vec![false; n];
    used[0] = true;
    let meets = |a: Vec3, b: Vec3| distance(a, b) <= MEET;
    // From a point running along a direction: the curve that goes on.
    let step = |used: &[bool], at: Vec3, way: Vec3| -> Result<Option<(usize, bool)>, String> {
        let mut found = None;
        for (j, e) in ends.iter().enumerate() {
            if used[j] {
                continue;
            }
            let (reversed, dir) = if meets(e.start, at) {
                (false, e.leave)
            } else if meets(e.end, at) {
                (true, scale(e.arrive, -1.0))
            } else {
                continue;
            };
            if dot(way, dir).clamp(-1.0, 1.0).acos() <= TANGENT_CHAIN {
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
    let onward = |e: &Ends, reversed: bool| {
        if reversed {
            (e.start, scale(e.leave, -1.0))
        } else {
            (e.end, e.arrive)
        }
    };
    // Ahead, from the picked curve's end.
    let mut ahead = Vec::new();
    let (mut at, mut way) = (ends[0].end, ends[0].arrive);
    let mut closed = false;
    while let Some((j, reversed)) = step(&used, at, way)? {
        used[j] = true;
        ahead.push((j, reversed));
        (at, way) = onward(&ends[j], reversed);
        if meets(at, ends[0].start) {
            closed = true;
            break;
        }
    }
    let mut behind = Vec::new();
    if !closed {
        // Behind, from the picked curve's start, the other way.
        let (mut at, mut way) = (ends[0].start, scale(ends[0].leave, -1.0));
        while let Some((j, reversed)) = step(&used, at, way)? {
            used[j] = true;
            // The path runs the other way from this walk.
            behind.push((j, !reversed));
            (at, way) = onward(&ends[j], reversed);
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
    ends: impl Fn(usize) -> (Vec3, Vec3),
    meet: impl Fn(Vec3, Vec3) -> bool,
) -> Result<Vec<(usize, bool)>, String> {
    let mut used = vec![false; n];
    used[picked] = true;
    let next = |used: &[bool], at: Vec3| -> Result<Option<(usize, bool)>, String> {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn sketch(json: serde_json::Value) -> Sketch {
        serde_json::from_value(json).unwrap()
    }

    /// The ends of the curves of `s` by id, in the sketch's own plane;
    /// none for a fit spline.
    fn ends_of(s: &Sketch, ids: &[&str]) -> Vec<Ends> {
        ids.iter()
            .map(|id| {
                let c = s.curves.iter().find(|c| c.id == *id).unwrap();
                match file_ends(s, &Frame::XY, &c.kind) {
                    FileEnds::Known(e) => e,
                    _ => panic!("{id} has no known ends"),
                }
            })
            .collect()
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
        let ids = ["a1", "l1", "l2", "l3"];
        let order = walk_smooth(&ends_of(&s, &ids)).unwrap();
        let walked: Vec<&str> = order.iter().map(|(i, _)| ids[*i]).collect();
        assert_eq!(walked, ["l1", "a1", "l2"]);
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
        let ends = ends_of(&s, &["l1", "l2", "l3"]);
        assert!(walk_smooth(&ends).unwrap_err().contains("branches"));
    }

    /// A fit spline's ends come from the MitCad curve, which may run the
    /// other way: it is turned to run from the file's first point.
    #[test]
    fn read_ends_run_from_the_files_first_point() {
        let read = Ends {
            start: [10.0, 0.0, 0.0],
            end: [0.0, 0.0, 0.0],
            leave: [-1.0, 0.0, 0.0],
            arrive: [0.0, -1.0, 0.0],
        };
        let e = from_start(read, [0.0, 0.0, 0.0]);
        assert_eq!(e.start, [0.0, 0.0, 0.0]);
        assert_eq!(e.leave, [0.0, 1.0, 0.0]);
        assert_eq!(e.arrive, [1.0, 0.0, 0.0]);
    }
}
