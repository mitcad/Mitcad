// SPDX-License-Identifier: MIT
//! Joint origins on edges, between two walls and on sketch points, and the
//! geometry of the assembly's relations (mitcad#7141).
//!
//! - An origin on an edge lies at the edge's middle, or at the vertex where
//!   it meets the edge its `corner` names. Its z is the normal of the
//!   planar face it was picked on, or its own (along the edge, or a fixed
//!   direction): MitCad's origin on the edge or the vertex with that face,
//!   edge or direction as its direction.
//! - An origin between two walls lies on the plane midway between them,
//!   at the foot of another snap's point or of the middle of the two picks:
//!   a hidden Midplane and a hidden point on it, which follow the walls.
//! - An origin on a sketch point is that point, z along the sketch's
//!   normal.

use mitcad_import_base::geom::{cross, distance, dot, scale, sub, unit};
use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::topo::{EdgeName, FaceName};
use mitcad_model::{BodyUid, ComponentUid, Kernel};
use mitcad_solidcraft::sketch::CurveKind;
use serde_json::{Value, json};

use super::Importer;

/// How close two edges' ends lie where they meet at a corner (mm).
const MEET: f64 = 1e-4;

/// Three numbers.
pub(super) fn vec3(v: &Value) -> Option<[f64; 3]> {
    let a = v.as_array()?;
    Some([
        a.first()?.as_f64()?,
        a.get(1)?.as_f64()?,
        a.get(2)?.as_f64()?,
    ])
}

/// The name a pick saves under `key`, when it has one.
fn name_of<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str).filter(|n| !n.is_empty())
}

/// The sketch point a name means: the point itself, or a curve's (`c1.center`,
/// `l1.end`).
fn named_point<'a>(
    sketch: &'a mitcad_solidcraft::sketch::Sketch,
    name: &str,
) -> Option<&'a mitcad_solidcraft::sketch::Point> {
    if let Some(p) = sketch.points.iter().find(|p| p.id == name) {
        return Some(p);
    }
    let (curve, role) = name.rsplit_once('.')?;
    let curve = sketch.curves.iter().find(|c| c.id == curve)?;
    let role = match (role, curve.reversed) {
        ("start", true) => "end",
        ("end", true) => "start",
        (role, _) => role,
    };
    let index = match (&curve.kind, role) {
        (
            CurveKind::Circle { c, .. } | CurveKind::Arc { c, .. } | CurveKind::Ellipse { c, .. },
            "center",
        ) => *c,
        (CurveKind::Ellipse { m, .. }, "major") => *m,
        (CurveKind::Conic { apex, .. }, "apex") => *apex,
        (
            CurveKind::Line { a, .. } | CurveKind::Arc { a, .. } | CurveKind::Conic { a, .. },
            "start",
        ) => *a,
        (
            CurveKind::Line { b, .. } | CurveKind::Arc { b, .. } | CurveKind::Conic { b, .. },
            "end",
        ) => *b,
        (CurveKind::Spline { pts, .. }, "start") => *pts.first()?,
        (CurveKind::Spline { pts, .. }, "end") => *pts.last()?,
        _ => return None,
    };
    sketch.points.get(index)
}

/// What a relation needs of an origin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Needs {
    /// A plane or a line: only where it points.
    Direction,
    /// The plane through the origin, square to its z.
    Plane,
    /// The line through the origin along its z.
    Line,
    /// The origin itself.
    Point,
}

impl<K: Kernel> Importer<'_, '_, K> {
    /// The outward normal of a planar face of a body.
    pub(super) fn planar_normal(&self, body: BodyUid, face: &str) -> Option<[f64; 3]> {
        let shape = self.doc.body_shape(body)?;
        let name: FaceName = face.parse().ok()?;
        match self.doc.kernel().face_geometry(shape, &name) {
            Ok(SurfaceGeometry::Plane { normal, .. }) => unit(normal),
            _ => None,
        }
    }

    /// The two ends of an edge of a body.
    fn edge_ends(&self, body: BodyUid, edge: &str) -> Option<([f64; 3], [f64; 3])> {
        let shape = self.doc.body_shape(body)?;
        let name: EdgeName = edge.parse().ok()?;
        let g = self.doc.kernel().edge_geometry(shape, &name).ok()?;
        Some(super::refs::curve_ends(g))
    }

    /// The direction a snap's `x` gives its frame: a direction, or a planar
    /// face's normal as it is now. `None`, with a note, for the others.
    pub(super) fn origin_x(
        &self,
        x: &Value,
        at: [f64; 3],
        component: ComponentUid,
        notes: &mut Vec<String>,
    ) -> Option<[f64; 3]> {
        if x.is_null() {
            return None;
        }
        if let Some(d) = vec3(x) {
            return Some(d);
        }
        let name = name_of(x, "planar_face").or_else(|| name_of(x, "face"));
        let pick = vec3(&x["pick"]).unwrap_or(at);
        let found = name
            .and_then(|n| self.face_named(component, None, pick, Some(n)).ok())
            .and_then(|(body, face)| self.planar_normal(body, &face));
        let Some(normal) = found else {
            notes.push("the turn of the origin's frame about z is MitCad's".to_owned());
            return None;
        };
        notes.push(
            "the turn of the origin's frame about z is fixed where the face it follows points now"
                .to_owned(),
        );
        let reverse = x["reverse"].as_bool().unwrap_or(false);
        Some(scale(normal, if reverse { -1.0 } else { 1.0 }))
    }

    /// An origin on an edge, into `out`.
    pub(super) fn edge_origin(
        &mut self,
        snap: &Value,
        component: ComponentUid,
        out: &mut Value,
        notes: &mut Vec<String>,
    ) -> Result<(), String> {
        let pick = vec3(&snap["pick"]).ok_or("an edge origin without its pick")?;
        let (body, edge) = self.edge_named(component, None, pick, name_of(snap, "edge"))?;
        let on_edge = json!({"body": body.to_string(), "edge": edge});
        let ends = self.edge_ends(body, &edge);
        // Where it lies: the vertex both edges end at, or the edge's middle.
        // And the two edges' ways out of the corner.
        let mut ways = None;
        out["geometry"] = match name_of(snap, "corner") {
            None => on_edge.clone(),
            Some(other) => {
                // The other edge is one of the same body.
                let own = self.bodies.iter().find(|(_, uid)| **uid == body);
                let own = own.map(|(name, _)| name.as_str());
                let (b, second) = self.edge_named(component, own, pick, Some(other))?;
                let gone = "the edges a joint origin's corner is between do not meet";
                if b != body || second == edge {
                    return Err(gone.to_owned());
                }
                let (Some((s1, e1)), Some((s2, e2))) = (ends, self.edge_ends(b, &second)) else {
                    return Err(gone.to_owned());
                };
                let (at, far, far2) = [(s1, e1), (e1, s1)]
                    .into_iter()
                    .flat_map(|(at, far)| [(at, far, s2, e2), (at, far, e2, s2)])
                    .find(|(at, _, near, _)| distance(*at, *near) <= MEET)
                    .map(|(at, far, _, far2)| (at, far, far2))
                    .ok_or(gone)?;
                ways = Some((sub(far, at), sub(far2, at)));
                let vertex = self.vertex_of(body, at).ok_or(gone)?;
                json!({"body": body.to_string(), "vertex": vertex})
            }
        };
        // Its z.
        if let Some(z) = vec3(&snap["axis"]["fixed"]) {
            out["frame_override"] = json!({"z_axis": z});
            return Ok(());
        }
        if let Some(along) = vec3(&snap["axis"]["along"]) {
            let run = ends.map_or(along, |(start, end)| sub(end, start));
            out["direction"] = json!({"geometry": on_edge, "reverse": dot(run, along) < 0.0});
            return Ok(());
        }
        let Some(face) = name_of(snap, "face") else {
            notes.push("an origin on an edge points along the edge".to_owned());
            return Ok(());
        };
        let (body, face) = self.face_named(component, None, pick, Some(face))?;
        out["direction"] =
            json!({"geometry": {"body": body.to_string(), "face": face}, "reverse": false});
        // Its x: along the edge, the face on the left of it (at a corner
        // along the edge whose other one is on its left), as it is now.
        let Some(z) = self.planar_normal(body, &face) else {
            return Ok(());
        };
        let x = match (ways, ends) {
            (Some((a, b)), _) => Some(if dot(z, cross(a, b)) >= 0.0 { a } else { b }),
            (None, Some((start, end))) => {
                let shape = self.doc.body_shape(body).ok_or("the body is gone")?;
                let name: FaceName = face.parse().map_err(|_| format!("a face name {face}"))?;
                self.doc
                    .kernel()
                    .face_plane(shape, &name)
                    .ok()
                    .and_then(|plane| {
                        let along = unit(sub(end, start))?;
                        let middle = scale(
                            [start[0] + end[0], start[1] + end[1], start[2] + end[2]],
                            0.5,
                        );
                        let to = sub(plane.origin, middle);
                        let into = sub(to, scale(along, dot(to, along)));
                        // y into the face: x = y × z.
                        Some(cross(into, z))
                    })
            }
            _ => None,
        };
        if let Some(x) = x.and_then(unit) {
            out["frame_override"] = json!({"x_axis": x});
        }
        Ok(())
    }

    /// An origin on the plane midway between two walls, into `out`; `inner`
    /// is the snap it is centred from, already found.
    pub(super) fn between_origin(
        &mut self,
        snap: &Value,
        inner: Option<&Value>,
        component: ComponentUid,
        out: &mut Value,
    ) -> Result<(), String> {
        // The wall that gives the normal, whichever was picked first.
        let mut walls = [&snap["a"], &snap["b"]]
            .into_iter()
            .map(|w| {
                let pick = vec3(&w["pick"])?;
                Some((name_of(w, "face").unwrap_or("").to_owned(), pick))
            })
            .collect::<Option<Vec<_>>>()
            .ok_or("an origin between two faces without its picks")?;
        walls.sort_by(|(n, p), (m, q)| {
            n.cmp(m)
                .then_with(|| p[0].total_cmp(&q[0]))
                .then_with(|| p[1].total_cmp(&q[1]))
                .then_with(|| p[2].total_cmp(&q[2]))
        });
        let mut faces = Vec::new();
        for (name, pick) in &walls {
            let name = Some(name.as_str()).filter(|n| !n.is_empty());
            let (body, face) = self.face_named(component, None, *pick, name)?;
            faces.push(json!({"body": body.to_string(), "face": face}));
        }
        // Parallel walls: the midplane takes its first plane's normal, the
        // origin the second wall's.
        let middle = self.add_helper(
            &json!({"type": "construction_plane", "definition": {
                "type": "midplane", "plane1": faces[1], "plane2": faces[0]}}),
            component,
        )?;
        let middle = json!(middle.to_string());
        let from = match inner {
            Some(o) => self.origin_point(o, component)?,
            None => {
                let (p, q) = (walls[0].1, walls[1].1);
                json!({"point": [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0, (p[2] + q[2]) / 2.0]})
            }
        };
        let across = self.add_helper(
            &json!({"type": "construction_axis", "definition": {
                "type": "normal_to_face_at_point", "face": middle, "point": from}}),
            component,
        )?;
        let foot = self.add_helper(
            &json!({"type": "construction_point", "definition": {
                "type": "edge_and_plane", "line": across.to_string(), "plane": middle}}),
            component,
        )?;
        out["geometry"] = json!(foot.to_string());
        out["direction"] = json!({"geometry": middle, "reverse": false});
        if let Some(x) = inner.and_then(|o| vec3(&o["frame_override"]["x_axis"])) {
            out["frame_override"] = json!({"x_axis": x});
        }
        Ok(())
    }

    /// An origin on a sketch's point, into `out`.
    pub(super) fn sketch_point_origin(
        &mut self,
        snap: &Value,
        component: ComponentUid,
        out: &mut Value,
        notes: &mut Vec<String>,
    ) -> Result<(), String> {
        let id = snap["sketch"].as_u64().unwrap_or(0);
        let name = snap["point"].as_str().unwrap_or("");
        let made = self
            .sketches
            .get(&id)
            .ok_or("the sketch of a joint origin did not come in")?;
        let frame = made.frame;
        let (geometry, at) = if name == "origin" {
            (json!({"point": frame.o}), frame.o)
        } else {
            let found = named_point(&made.sketch, name)
                .ok_or("the sketch point of a joint origin did not come in")?;
            let at = frame.point(found.pos);
            let point = made.point(&found.id)?;
            (json!({"sketch": made.uid.to_string(), "point": point}), at)
        };
        out["geometry"] = geometry;
        let x = self
            .origin_x(&snap["x"], at, component, notes)
            .unwrap_or(frame.x);
        out["frame_override"] = json!({"z_axis": frame.normal(), "x_axis": x});
        Ok(())
    }

    /// The point of a joint origin already found, as a point reference.
    fn origin_point(&mut self, o: &Value, component: ComponentUid) -> Result<Value, String> {
        let g = &o["geometry"];
        if o["frame_override"].get("origin").is_some() {
            return Ok(json!({"point": o["frame_override"]["origin"]}));
        }
        if g.get("edge").is_some() {
            // A circle's centre, or a straight edge's middle.
            let reference = serde_json::from_value(g.clone())
                .map_err(|e| format!("a joint origin's edge: {e}"))?;
            self.doc.resolve_point(&reference)?;
            let def = json!({"type": "construction_point", "definition":
                {"type": "point", "point": g}});
            return Ok(json!(self.add_helper(&def, component)?.to_string()));
        }
        if g.get("face").is_some() {
            return Err("the middle of a face is no point MitCad keeps".to_owned());
        }
        Ok(g.clone())
    }

    /// The geometry a relation holds, from a joint origin already found,
    /// and whether it points the other way than the origin's z.
    pub(super) fn relation_geometry(
        &mut self,
        o: &Value,
        needs: Needs,
        component: ComponentUid,
    ) -> Result<(Value, bool), String> {
        let occurrence = o["occurrence"].clone();
        let row = |geometry: Value| json!({"occurrence": occurrence.clone(), "geometry": geometry});
        if needs == Needs::Point {
            let point = self.origin_point(o, component)?;
            return Ok((row(point), false));
        }
        let what = "the relation is on geometry of another kind";
        let is_line = |g: &Value| g.get("edge").is_some() || g.get("direction").is_some();
        if let Some(direction) = o.get("direction") {
            let g = &direction["geometry"];
            let reverse = direction["reverse"].as_bool().unwrap_or(false);
            // A construction feature is a plane or an axis; which one it is
            // the document knows.
            let line = is_line(g)
                || serde_json::from_value(g.clone())
                    .is_ok_and(|r| self.doc.resolve_plane(&r).is_err());
            return match (needs, line) {
                (Needs::Direction, _) | (Needs::Plane, false) | (Needs::Line, true) => {
                    Ok((row(g.clone()), reverse))
                }
                _ => Err(what.to_owned()),
            };
        }
        let g = &o["geometry"];
        // A fixed frame: its plane or its line.
        if let Some(p) = vec3(&g["point"]) {
            let z = vec3(&o["frame_override"]["z_axis"]).unwrap_or([0.0, 0.0, 1.0]);
            return Ok((
                row(if needs == Needs::Line {
                    json!({"origin": p, "direction": z})
                } else {
                    json!({"origin": p, "normal": z})
                }),
                false,
            ));
        }
        let planar = g.get("face").is_some()
            || serde_json::from_value(g.clone()).is_ok_and(|r| self.doc.resolve_plane(&r).is_ok());
        match (needs, planar) {
            (Needs::Direction, _) => {}
            (Needs::Plane, true) if g.get("edge").is_none() => {}
            (Needs::Line, _) if g.get("edge").is_some() => {}
            _ => return Err(what.to_owned()),
        }
        let mut out = row(g.clone());
        // The way a circle's axis points out of its end.
        if let Some(z) = o["frame_override"].get("z_axis") {
            out["frame_override"] = json!({"z_axis": z});
        }
        Ok((out, false))
    }
}
