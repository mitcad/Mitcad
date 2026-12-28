// SPDX-License-Identifier: MIT
//! Snap points (format 55, mitcad#3967): the centre or the middle of an
//! edge, a face or a sketch curve, which SolidCraft finds again on that
//! geometry (`snap_point`), as MitCad point references that follow edits.
//!
//! - An edge: a circle's or an arc's centre (`centre`) or a straight
//!   edge's middle (`middle`) is the edge itself, which MitCad resolves to
//!   that point (`resolve_point`: a circular edge's centre, a straight
//!   edge's middle).
//! - A face: its circular edge whose centre lies at the snapped point
//!   (`centre`: a cylinder's or cone's end circle, a hole's edge on a
//!   planar face), or its straight edge whose middle does (`middle`).
//! - A sketch circle's or arc's centre: the sketch's centre point.
//!
//! The file keeps the snapped point itself (`at`); the edge found must
//! resolve to it within the import's geometric tolerance. Anything else (a
//! sphere's or torus's centre, an arc's middle, a sketch line's middle, an
//! edge or face that is not found) is the snapped point, fixed where it is
//! now, with a note.

use mitcad_model::datum::CurveGeometry;
use mitcad_model::{BodyUid, ComponentUid, EdgeName, Kernel};
use mitcad_solidcraft::kinds::GeoRef;
use mitcad_solidcraft::sketch::CurveKind;
use serde_json::{Value, json};

use super::Importer;
use mitcad_import_base::geom::distance;

/// How far the point MitCad resolves may lie from the file's snapped
/// point (mm): the import's geometric tolerance (mitcad#224).
const SNAP_TOLERANCE: f64 = 0.01;

/// What a snap takes of its geometry.
#[derive(Debug, Clone, Copy, PartialEq)]
enum SnapKind {
    Centre,
    Middle,
}

impl SnapKind {
    fn of(kind: &str) -> Option<Self> {
        match kind {
            "centre" | "center" => Some(SnapKind::Centre),
            "middle" => Some(SnapKind::Middle),
            _ => None,
        }
    }
}

impl<K: Kernel> Importer<'_, '_, K> {
    /// A snap point as a MitCad point reference (see the module
    /// documentation); the fixed point `at`, with a note, where MitCad has
    /// no reference that resolves to it.
    pub(super) fn snap(
        &mut self,
        of: &GeoRef,
        kind: &str,
        at: [f64; 3],
        component: ComponentUid,
        notes: &mut Vec<String>,
    ) -> Result<Value, String> {
        let snap = SnapKind::of(kind);
        let found = match (snap, of) {
            (Some(k), GeoRef::Edge { at: pick, name }) => {
                self.snap_on_edge(component, k, *pick, name.as_deref(), at)
            }
            (Some(k), GeoRef::Face { at: pick, name, .. }) => {
                self.snap_on_face(component, k, *pick, name.as_deref(), at)
            }
            (Some(SnapKind::Centre), GeoRef::SketchCurve { sketch, curve }) => {
                self.sketch_centre(*sketch, curve, at)
            }
            _ => None,
        };
        if let Some(found) = found {
            return Ok(found);
        }
        // Each kind as a whole message (mitcad#1999).
        notes.push(
            match snap {
                Some(SnapKind::Centre) => {
                    "the center of an edge, face or curve it snaps to is fixed where it is now"
                }
                Some(SnapKind::Middle) => {
                    "the middle of an edge, face or curve it snaps to is fixed where it is now"
                }
                None => "a point it snaps to is fixed where it is now",
            }
            .to_owned(),
        );
        Ok(json!({"point": at}))
    }

    /// The edge a snap on an edge means: the edge the pick and the file's
    /// name find, when it resolves to the snapped point; else the edge of
    /// the component's bodies that resolves to it, the nearest to the pick.
    fn snap_on_edge(
        &self,
        component: ComponentUid,
        kind: SnapKind,
        pick: [f64; 3],
        name: Option<&str>,
        at: [f64; 3],
    ) -> Option<Value> {
        if let Ok((body, edge)) = self.edge_named(component, None, pick, name)
            && self
                .snap_point_of(body, &edge, kind)
                .is_some_and(|p| distance(p, at) <= SNAP_TOLERANCE)
        {
            return Some(json!({"body": body.to_string(), "edge": edge}));
        }
        let kernel = self.doc.kernel();
        let mut best: Option<(f64, BodyUid, String)> = None;
        for body in self.component_bodies(component) {
            let Some(shape) = self.doc.body_shape(body) else {
                continue;
            };
            for (edge, _) in self.snap_edges(body, kind, at, None) {
                // Where the pick cannot be measured, the first edge found.
                let d = edge
                    .parse::<EdgeName>()
                    .ok()
                    .and_then(|parsed| {
                        kernel
                            .path_point(
                                shape,
                                std::slice::from_ref(&parsed),
                                mitcad_model::datum::PathParameter::Near(pick),
                            )
                            .ok()
                    })
                    .map_or(f64::INFINITY, |near| distance(near.point, pick));
                if best.as_ref().is_none_or(|(b, ..)| d < *b) {
                    best = Some((d, body, edge));
                }
            }
        }
        best.map(|(_, body, edge)| json!({"body": body.to_string(), "edge": edge}))
    }

    /// The edge of a face a snap on the face means: SolidCraft takes the
    /// centre of the face's circular edges (a cylinder's or cone's end
    /// circles, a hole's edge) or the middle of its edges, the one nearest
    /// the snapped point; here the face's edge that resolves to it.
    fn snap_on_face(
        &self,
        component: ComponentUid,
        kind: SnapKind,
        pick: [f64; 3],
        name: Option<&str>,
        at: [f64; 3],
    ) -> Option<Value> {
        let (body, face) = self.face_named(component, None, pick, name).ok()?;
        // Every name the face carries: an edge names its faces by one.
        let shape = self.doc.body_shape(body)?;
        let names: Vec<String> = self
            .doc
            .kernel()
            .faces(shape)
            .ok()?
            .into_iter()
            .find(|f| f.names.contains(&face))
            .map_or_else(|| vec![face.clone()], |f| f.names);
        self.snap_edges(body, kind, at, Some(&names))
            .into_iter()
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(edge, _)| json!({"body": body.to_string(), "edge": edge}))
    }

    /// The edges of a body (of the face named one of `faces`, when given)
    /// that resolve to a point within the tolerance of `at`, with that
    /// point's distance from it.
    fn snap_edges(
        &self,
        body: BodyUid,
        kind: SnapKind,
        at: [f64; 3],
        faces: Option<&[String]>,
    ) -> Vec<(String, f64)> {
        let kernel = self.doc.kernel();
        let Some(shape) = self.doc.body_shape(body) else {
            return Vec::new();
        };
        let Ok(edges) = kernel.edges(shape) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for info in edges {
            let Some(name) = info.name else { continue };
            let Ok(parsed) = name.parse::<EdgeName>() else {
                continue;
            };
            if let Some(faces) = faces
                && !parsed
                    .faces()
                    .iter()
                    .any(|f| faces.iter().any(|n| *n == f.to_string()))
            {
                continue;
            }
            let Ok(g) = kernel.edge_geometry(shape, &parsed) else {
                continue;
            };
            if let Some(p) = snap_point(&g, kind) {
                let d = distance(p, at);
                if d <= SNAP_TOLERANCE {
                    out.push((name, d));
                }
            }
        }
        out
    }

    /// The point MitCad resolves an edge of a body to, when it is the one
    /// the snap takes.
    fn snap_point_of(&self, body: BodyUid, edge: &str, kind: SnapKind) -> Option<[f64; 3]> {
        let shape = self.doc.body_shape(body)?;
        let parsed: EdgeName = edge.parse().ok()?;
        let g = self.doc.kernel().edge_geometry(shape, &parsed).ok()?;
        snap_point(&g, kind)
    }

    /// The centre point of a sketch's circle or arc, where the sketch
    /// puts it at the snapped point.
    fn sketch_centre(&self, sketch: u64, curve: &str, at: [f64; 3]) -> Option<Value> {
        let s = self.sketches.get(&sketch)?;
        let c = s.sketch.curves.iter().find(|c| c.id == curve)?;
        let centre = match c.kind {
            CurveKind::Circle { c, .. } | CurveKind::Arc { c, .. } => s.sketch.points.get(c)?,
            _ => return None,
        };
        if distance(s.frame.point(centre.pos), at) > SNAP_TOLERANCE {
            return None;
        }
        let point = s.point(&centre.id).ok()?;
        Some(json!({"sketch": s.uid.to_string(), "point": point}))
    }
}

/// The point MitCad resolves an edge of this geometry to, when it is the
/// one a snap of `kind` takes: a circle's or arc's centre, a straight
/// edge's middle.
fn snap_point(g: &CurveGeometry, kind: SnapKind) -> Option<[f64; 3]> {
    match (kind, g) {
        (SnapKind::Centre, CurveGeometry::Circle { center, .. }) => Some(*center),
        (SnapKind::Middle, CurveGeometry::Line { start, end }) => Some([
            (start[0] + end[0]) / 2.0,
            (start[1] + end[1]) / 2.0,
            (start[2] + end[2]) / 2.0,
        ]),
        _ => None,
    }
}
