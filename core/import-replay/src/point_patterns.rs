// SPDX-License-Identifier: MIT
//! Patterns at points (mitcad#2930): a `PointPatternFeature` the
//! `.sldprt` decoder read (a sketch-driven pattern, `core/sldprt`'s
//! `history::design`) as MitCad's `pattern_at_points`.
//!
//! The detail: `inputEntities` (the features it copies, as a pattern's),
//! `anchor` (a point on the original, centimetres) and `points` (where the
//! anchor goes at each copy, centimetres; the file's copies are
//! translations). The points come in as fixed points: the copies sit where
//! the file's do, without a link to the sketch that placed them. The
//! compute option is not decoded: every copy the original's tool moved
//! (`identical`) is tried first, then each copy rebuilt in its place
//! (`adjust`).

use mitcad_dump::Reference;
use serde_json::{Map, Value, json};

use crate::geom::mm3;
use crate::{Candidate, Importer};

const NOT_DECODED: &str = "a pattern at points: its points were not decoded";

fn point(v: &Value) -> Option<[f64; 3]> {
    serde_json::from_value::<[f64; 3]>(v.clone())
        .ok()
        .filter(|p| p.iter().all(|x| x.is_finite()))
}

impl<K: crate::ImportKernel> Importer<'_, K> {
    pub(crate) fn point_pattern(&self, m: &Map<String, Value>) -> Result<Vec<Candidate>, String> {
        let inputs: Vec<Reference> = m
            .get("inputEntities")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|v| Some(Reference::from_map(v.as_object()?.clone())))
                    .collect()
            })
            .unwrap_or_default();
        let anchor = m.get("anchor").and_then(point).ok_or(NOT_DECODED)?;
        let points: Vec<[f64; 3]> = m
            .get("points")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(point).collect())
            .unwrap_or_default();
        if points.is_empty() {
            return Err(NOT_DECODED.to_owned());
        }
        let targets: Vec<Value> = points
            .iter()
            .map(|p| json!({"point": {"point": mm3(*p)}}))
            .collect();
        let variants = self.object_variants(&inputs)?;
        let mut out = Vec::new();
        for compute in ["identical", "adjust"] {
            for (objects, dressed, provenance) in &variants {
                let def = json!({"type": "pattern_at_points", "objects": objects,
                    "targets": targets, "anchor": {"point": {"point": mm3(anchor)}},
                    "compute": compute});
                let mut c = Candidate::new(def).with_provenance(*provenance);
                if *dressed {
                    c = c.with_note(crate::ops::DRESSED);
                }
                out.push(c);
            }
        }
        Ok(out)
    }
}
