// SPDX-License-Identifier: MIT
//! Ribs (mitcad#2790): a `RibFeature` the `.ipt` decoder read
//! (`core/ipt/src/rib.rs`) as MitCad's rib.
//!
//! The detail: `ribCurves` (the sketch curves it grows from, in order
//! along its chain, `PathEntity` items as a sweep's path), `thickness`,
//! `thicknessLocation` (`symmetric`), `extent` (`{"type": "to_next"}` or
//! `{"type": "depth", "depth": <parameter>}`), `_ipt_flip` (MitCad's flip
//! that grows it to the side the file's does: MitCad grows a rib to the
//! left of its chain with the sketch normal up), `extendEnds` (its ends
//! run on to the body past the sketch's, the `.sldprt` decoder's
//! `core/sldprt/src/history/on_faces.rs`) and `participantBodies`.
//! What the decoder could not settle is `_ipt_rib_error`. The decoded side
//! is tried first; the other one after it, where the history checks the
//! item, as a guess.

use mitcad_dump::Reference;
use serde_json::{Map, Value, json};

use crate::{Candidate, Importer, InputProvenance};

fn reference(v: &Value) -> Option<Reference> {
    Some(Reference::from_map(v.as_object()?.clone()))
}

impl<K: crate::ImportKernel> Importer<'_, K> {
    pub(crate) fn rib(&self, m: &Map<String, Value>) -> Result<Vec<Candidate>, String> {
        if let Some(e) = m.get("_ipt_rib_error").and_then(Value::as_str) {
            return Err(format!("a rib: {e}"));
        }
        let curves = self.path_of(m.get("ribCurves"), "curves")?;
        let thickness = self
            .value(&m.get("thickness").and_then(reference))
            .ok_or("a rib: its thickness was not decoded")?;
        let location = match m.get("thicknessLocation").and_then(Value::as_str) {
            Some("symmetric") => "symmetric",
            Some("side1") => "side1",
            Some("side2") => "side2",
            _ => return Err("a rib: where its thickness lies was not decoded".to_owned()),
        };
        let extent = match m
            .get("extent")
            .and_then(|e| e.get("type"))
            .and_then(Value::as_str)
        {
            Some("to_next") => json!({"type": "to_next"}),
            Some("depth") => {
                let depth = self
                    .value(&m["extent"].get("depth").and_then(reference))
                    .ok_or("a rib: its depth was not decoded")?;
                json!({"type": "depth", "depth": depth})
            }
            _ => return Err("a rib: its extent was not decoded".to_owned()),
        };
        let flip = m
            .get("_ipt_flip")
            .and_then(Value::as_bool)
            .ok_or("a rib: the side it grows to was not decoded")?;
        let bodies: Option<Vec<Reference>> = m
            .get("participantBodies")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(reference).collect());
        let participants = self.participants(&bodies);
        let def = |flip: bool| {
            let mut d = json!({"type": "rib", "curves": curves, "thickness": thickness,
                               "extent": extent});
            if location != "symmetric" {
                d["thickness_location"] = json!(location);
            }
            if flip {
                d["flip"] = json!(true);
            }
            if m.get("extendEnds") == Some(&json!(true)) {
                d["extend_ends"] = json!(true);
            }
            if !participants.is_empty() {
                d["participants"] = json!(participants);
            }
            d
        };
        let depth_read = extent["type"] == "to_next";
        let mut first = Candidate::new(def(flip));
        // The curves, the thickness and its place, the extent and the side
        // are decoded fields (a depth only by the parameter's place).
        first.input_provenance = if depth_read {
            InputProvenance::Read
        } else {
            InputProvenance::Inferred
        };
        let mut other = Candidate::new(def(!flip));
        other.guess = true;
        other.note = Some("grown to the other side of its curves".to_owned());
        other.input_provenance = InputProvenance::Inferred;
        Ok(vec![first, other])
    }
}
