// SPDX-License-Identifier: MIT
//! Boundary patches (mitcad#2790): a `BoundaryPatchFeature` the `.ipt`
//! decoder read (`core/ipt/src/boundary_patch.rs`) as MitCad's patch of
//! sketch regions: a planar surface body of each.
//!
//! The detail: `profile`, profile references measured by area and centroid
//! as an extrusion's, which pick the sketch's regions
//! ([`Importer::region_sets`]): the region a boundary of sketch curves
//! closes, or the regions the file selected. The likeliest regions come
//! first; regions alike are guesses the history settles.

use mitcad_dump::Reference;
use serde_json::{Map, Value, json};

use crate::{Candidate, Importer, InputProvenance};

impl<K: crate::ImportKernel> Importer<'_, K> {
    pub(crate) fn boundary_patch(
        &mut self,
        index: i64,
        m: &Map<String, Value>,
    ) -> Result<Vec<Candidate>, String> {
        let profiles: Vec<Reference> = m
            .get("profile")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|v| Some(Reference::from_map(v.as_object()?.clone())))
                    .collect()
            })
            .unwrap_or_default();
        if profiles.is_empty() {
            return Err("a boundary patch: its regions were not decoded".to_owned());
        }
        let (sketch, _) = self.profile_sketch(&profiles, index)?;
        // No probes of the history's states: a patch adds no volume.
        let sets = self.region_sets_probing(&profiles, sketch, None, None, false)?;
        let uid = self.sketches[&sketch].uid.to_string();
        Ok(sets
            .iter()
            .enumerate()
            .map(|(k, set)| {
                let regions: Vec<Value> = set
                    .keys
                    .iter()
                    .map(|r| json!({"sketch": uid, "region": r}))
                    .collect();
                let mut c = Candidate::new(json!({"type": "patch", "profiles": regions}));
                c.guess = set.guess || k > 0;
                // Regions are read only where decoded loops select them
                // exactly (mitcad#186); measured ones are inferred.
                c.input_provenance = if k == 0 && set.exact && !set.guess {
                    InputProvenance::Read
                } else {
                    InputProvenance::Inferred
                };
                c
            })
            .collect())
    }
}
