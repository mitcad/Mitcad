// SPDX-License-Identifier: MIT
//! Paths of sweeps, pipes and rails: curves of one sketch, of several
//! sketches (formats 63 and 77) joined by a hidden Composite Curve, or a
//! chain of a body's edges; and the points a loft joins its sections at
//! (format 77).

use mitcad_model::datum::PathParameter;
use mitcad_model::{BodyUid, ComponentUid, Kernel, PathRef};
use mitcad_solidcraft::Feature;
use mitcad_solidcraft::kinds as k;
use mitcad_solidcraft::sketch::CurveKind;
use serde_json::{Value, json};

use super::later_formats as later;
use super::{Importer, NotMapped};

/// A point a loft joins its sections at, on one section's sketch curve.
#[derive(serde::Deserialize)]
struct ConnectorPoint {
    curve: String,
    at: f64,
}

#[derive(serde::Deserialize)]
struct Connector {
    points: Vec<ConnectorPoint>,
}

impl<K: Kernel> Importer<'_, '_, K> {
    /// The path of a file's entries: curves of `sketch`, and of the
    /// sketches the entries name. Curves of several sketches are joined end
    /// to end by a hidden Composite Curve.
    pub(super) fn curve_path(
        &mut self,
        sketch: u64,
        entries: &[k::PathEntry],
        component: ComponentUid,
    ) -> Result<Value, NotMapped> {
        let of: Vec<(u64, &str)> = entries.iter().map(|e| e.split(sketch)).collect();
        let one = of.first().map_or(sketch, |(s, _)| *s);
        if of.iter().all(|(s, _)| *s == one) {
            // Its curves, or its 3D curves (mitcad#2157).
            let ids: Vec<String> = of.iter().map(|(_, id)| (*id).to_owned()).collect();
            return Ok(self
                .sketches
                .get(&one)
                .ok_or("the path's sketch did not come in")?
                .path(&ids)?);
        }
        let mut curves = Vec::new();
        for (s, id) in of {
            let made = self
                .sketches
                .get(&s)
                .ok_or("a sketch of the path did not come in")?;
            curves.push(made.curve_ref(id)?);
        }
        let joined = self.add_helper(
            &json!({"type": "composite_curve", "curves": curves}),
            component,
        )?;
        Ok(json!({"feature": joined.to_string()}))
    }

    /// A chain of the edges of one body, a point on each, as a path.
    pub(super) fn edge_path(
        &self,
        body: &str,
        picks: &[[f64; 3]],
        component: ComponentUid,
    ) -> Result<Value, NotMapped> {
        let mut on: Option<BodyUid> = None;
        let mut edges = Vec::new();
        for p in picks {
            let (b, edge) = self.edge_named(component, Some(body), *p, None)?;
            if on.is_some_and(|first| first != b) {
                return Err("the path's edges lie on more than one body".into());
            }
            on = Some(b);
            edges.push(edge);
        }
        let on = on.ok_or("the path has no edges")?;
        Ok(json!({"body": on.to_string(), "edges": edges}))
    }

    /// The points a loft joins its sections at (`/connectors`) as MitCad's
    /// matches: one point on every section with an outline. `sections`: the
    /// sketch of each, none for a section that is a point.
    pub(super) fn loft_matches(
        &self,
        f: &Feature,
        sections: &[Option<u64>],
        notes: &mut Vec<String>,
    ) -> Result<Vec<Value>, NotMapped> {
        let Some(given) = later::set(f, "/connectors") else {
            return Ok(Vec::new());
        };
        let connectors: Vec<Connector> = serde_json::from_value(given.clone())
            .map_err(|e| format!("the points its sections join at do not read: {e}"))?;
        let mut fixed = false;
        let mut matches = Vec::new();
        for connector in &connectors {
            if connector.points.len() != sections.len() {
                return Err("the points it joins its sections at are not one a section".into());
            }
            let mut points = Vec::new();
            for (p, sketch) in connector.points.iter().zip(sections) {
                let Some(sketch) = sketch else { continue };
                let made = self
                    .sketches
                    .get(sketch)
                    .ok_or("a section's sketch did not come in")?;
                let kind = made
                    .sketch
                    .curve_index(&p.curve)
                    .map(|i| &made.sketch.curves[i].kind);
                let end = |i: &usize| made.point_ref(&made.sketch.points[*i].id);
                let (first, last, even) = match kind {
                    Some(CurveKind::Line { a, b } | CurveKind::Arc { a, b, .. }) => {
                        (Some(a), Some(b), true)
                    }
                    Some(CurveKind::Conic { a, b, .. }) => (Some(a), Some(b), false),
                    Some(CurveKind::Spline { pts, periodic, .. }) if !periodic => {
                        (pts.first(), pts.last(), false)
                    }
                    // A circle's fraction runs evenly round it.
                    Some(CurveKind::Circle { .. }) => (None, None, true),
                    _ => (None, None, false),
                };
                points.push(match (first, last) {
                    (Some(a), _) if p.at == 0.0 => end(a)?,
                    (_, Some(b)) if p.at == 1.0 => end(b)?,
                    _ if even => {
                        let path: PathRef = serde_json::from_value(made.curve_ref(&p.curve)?)
                            .map_err(|e| e.to_string())?;
                        let at = self
                            .doc
                            .resolve_path_point(&path, PathParameter::Fraction(p.at))?;
                        fixed = true;
                        json!({"point": at.point})
                    }
                    _ => {
                        return Err(NotMapped::Unmapped(
                            "it joins its sections at points along a spline, an ellipse or a conic, counted by the curve's own parameter, where MitCad takes points"
                                .to_owned(),
                        ));
                    }
                });
            }
            matches.push(json!({"points": points}));
        }
        if fixed {
            notes.push(
                "the points it joins its sections at stay where they are now on their curves"
                    .to_owned(),
            );
        }
        Ok(matches)
    }
}
