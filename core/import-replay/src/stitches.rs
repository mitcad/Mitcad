// SPDX-License-Identifier: MIT
//! Surface features the `.sldprt` decoder read (mitcad#2930,
//! `core/sldprt`'s `history::design`): a `StitchFeature` (a surface knit)
//! as MitCad's `stitch`, a `SurfaceOffsetFeature` as `offset_surface` and
//! a `ThickenFeature` (a thicken of a wall) as `thicken`.
//!
//! The detail: `stitchSurfaces` (the bodies, each by the item that made it)
//! and `tolerance` (centimetres, how far apart edges may lie and still be
//! sewn). The model's stitch makes a solid where the faces close up, a
//! surface body elsewhere; the first body keeps its uid.

use mitcad_dump::Reference;
use serde_json::{Map, Value, json};

use crate::geom::mm;
use crate::{Candidate, Importer};

impl<K: crate::ImportKernel> Importer<'_, K> {
    /// A surface offset: `faces` (face references, each found on the
    /// replay's bodies; all of one body) and `distance` (a parameter,
    /// centimetres).
    pub(crate) fn surface_offset(&self, m: &Map<String, Value>) -> Result<Vec<Candidate>, String> {
        let mut body = None;
        let mut faces = Vec::new();
        for v in m
            .get("faces")
            .and_then(Value::as_array)
            .ok_or("the faces it offsets were not decoded")?
        {
            let Some(Reference::Face(fp)) = v.as_object().map(|o| Reference::from_map(o.clone()))
            else {
                return Err("a face it offsets was not decoded".to_owned());
            };
            let (b, face) = crate::refs::resolve_face(self.doc, &fp)
                .ok_or("a face it offsets was not found")?;
            if body.is_some_and(|known| known != b) {
                return Err("the faces it offsets lie on more than one body".to_owned());
            }
            body = Some(b);
            faces.push(face.to_string());
        }
        let body = body.ok_or("the faces it offsets were not decoded")?;
        let distance = parameter_cm(m.get("distance")).ok_or("its distance was not decoded")?;
        Ok(vec![Candidate::new(
            json!({"type": "offset_surface", "body": body.to_string(),
            "faces": faces, "distance": mm(distance)}),
        )])
    }

    /// A thicken of a wall: `body` (the surface body, by the item that
    /// made it) and `thickness` (a parameter, centimetres), along the
    /// faces' normals, a new body.
    pub(crate) fn thicken(&self, m: &Map<String, Value>) -> Result<Vec<Candidate>, String> {
        let body = match m
            .get("body")
            .and_then(Value::as_object)
            .map(|o| Reference::from_map(o.clone()))
        {
            Some(Reference::Body(fp)) => self.body_ref(&fp),
            _ => None,
        }
        .ok_or("the surface it thickens was not found")?;
        let thickness = parameter_cm(m.get("thickness")).ok_or("its thickness was not decoded")?;
        Ok(vec![Candidate::new(
            json!({"type": "thicken", "bodies": [body.to_string()],
            "thickness": mm(thickness), "operation": "new_body"}),
        )])
    }

    pub(crate) fn stitch(&self, m: &Map<String, Value>) -> Result<Vec<Candidate>, String> {
        let bodies: Vec<String> = m
            .get("stitchSurfaces")
            .and_then(Value::as_array)
            .ok_or("the surfaces it knits were not decoded")?
            .iter()
            .map(|v| {
                let r = Reference::from_map(v.as_object()?.clone());
                match &r {
                    Reference::Body(fp) => self.body_ref(fp).map(|b| b.to_string()),
                    _ => None,
                }
            })
            .collect::<Option<_>>()
            .ok_or("a surface it knits was not found")?;
        if bodies.len() < 2 {
            return Err("it knits fewer than two bodies".to_owned());
        }
        let tolerance = m.get("tolerance").and_then(Value::as_f64).map_or(0.0, mm);
        Ok(vec![Candidate::new(
            json!({"type": "stitch", "bodies": bodies, "tolerance": tolerance}),
        )])
    }
}

/// A parameter's value (`{"value": …}`, centimetres) or a plain number.
fn parameter_cm(v: Option<&Value>) -> Option<f64> {
    let v = v?;
    v.as_f64()
        .or_else(|| v.get("value").and_then(Value::as_f64))
        .filter(|x| x.is_finite())
}
