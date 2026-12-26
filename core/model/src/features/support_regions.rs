// SPDX-License-Identifier: MIT
//! Support Regions (mitcad#4406; the marks in
//! `crate::mesh_tools::support_marks`, the 3MF export in
//! `crate::exchange::support_marks`): areas of a solid or mesh body
//! marked as support enforcers or support blockers for the slicer.
//!
//! Each region has a state and picks: whole faces by their names (which
//! follow the design's changes), sketch profiles projected along their
//! sketch's normal onto the body, or both (what the profiles cover of the
//! faces). A later region overrides an earlier one where they overlap.
//!
//! The feature changes no geometry: the body stays as it is. Its build
//! checks the picks on the body (a face that is not on it, a profile that
//! meets none of it are refused in words) and keeps the outlines of the
//! marked areas as its inputs, which the view draws while the feature is
//! selected (`feature_inputs`). A 3MF export for a slicer that reads
//! support painting marks the triangles of the mesh it writes.

use std::marker::PhantomData;

use serde::{Deserialize, Serialize};

use super::extrude::ProfileRef;
use super::face_refs::{add_faces, check_faces};
use super::inputs::FeatureInputs;
use super::mapping::map_params;
use super::mesh_tools::AS_STORED;
use super::renamed::faces_found;
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput, References,
};
use crate::exchange::{BodyKind, Refinement, RefinementPreset};
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::mesh_tools::support_marks::{
    MarkRegion, ProfileArea, ProfilePick, SupportState, mark, outlines,
};
use crate::parameters::ParamId;
use crate::topo::FaceName;

/// The most regions one feature marks.
pub const MAX_REGIONS: usize = 100;

/// A region: its state and its picks, faces, sketch profiles or both.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SupportRegion {
    pub state: SupportState,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<FaceName>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub profiles: Vec<ProfileRef>,
}

/// Regions of a solid or mesh body marked as support enforcers or
/// blockers (see the module docs). Has no values; `P` only matches the
/// other feature types.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SupportRegionsDef<P = ParamId> {
    pub body: BodyUid,
    pub regions: Vec<SupportRegion>,
    #[serde(skip)]
    pub values: PhantomData<P>,
}

impl<P> SupportRegionsDef<P> {
    pub const TYPE: &'static str = "support_regions";
    pub const BASE_NAME: &'static str = "SupportRegions";

    map_params! {
        SupportRegionsDef {
            body: copy,
            regions: clone,
            values: phantom,
        }
    }
}

/// What is wrong with the regions as written, in words.
fn check_regions(regions: &[SupportRegion]) -> Result<(), String> {
    if regions.is_empty() {
        return Err("Support Regions needs a region to mark".to_owned());
    }
    if regions.len() > MAX_REGIONS {
        return Err(format!(
            "Support Regions marks at most {MAX_REGIONS} regions, got {}",
            regions.len()
        ));
    }
    for (k, region) in regions.iter().enumerate() {
        let number = k + 1;
        if region.faces.is_empty() && region.profiles.is_empty() {
            return Err(format!(
                "region {number} has no picks: pick faces or a sketch profile for it, or remove it"
            ));
        }
        if region.profiles.iter().any(|p| p.link.is_some()) {
            return Err(format!(
                "region {number}: a profile must be of a sketch of the body's own component"
            ));
        }
    }
    Ok(())
}

/// A profile as the marks take it: its sketch's frame and the areas the
/// reference finds, refused in words when it finds none.
fn profile_pick<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    profile: &ProfileRef,
    number: usize,
) -> Result<ProfilePick, String> {
    let output = ctx.sketch(profile.sketch)?;
    let found = output.found(&profile.region).ok_or_else(|| {
        format!("region {number}: a sketch profile it marks is no longer in its sketch")
    })?;
    Ok(ProfilePick {
        frame: output.frame,
        areas: found
            .regions
            .iter()
            .map(|r| ProfileArea {
                outline: r.outline.clone(),
                holes: r.holes.clone(),
            })
            .collect(),
    })
}

impl FeatureInfo for SupportRegionsDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        for region in &self.regions {
            add_faces(&mut references, &region.faces);
            references
                .features
                .extend(region.profiles.iter().map(|p| p.sketch));
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        check_regions(&self.regions)?;
        for region in &self.regions {
            if !region.faces.is_empty() {
                check_faces(ctx, &region.faces, "faces")?;
            }
            for profile in &region.profiles {
                ctx.sketch(profile.sketch)?;
            }
        }
        Ok(())
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::uses([self.body])
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for SupportRegionsDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let shape = ctx.body(self.body)?;
        let kind = ctx
            .kernel
            .body_kind(&shape)
            .map_err(|e| format!("the body's kind: {e}"))?;
        let tolerance = match kind {
            BodyKind::Mesh => AS_STORED,
            BodyKind::Solid => Refinement::Preset(RefinementPreset::Medium).tolerance(),
            _ => {
                let from = ctx.feature_name(self.body.feature);
                return Err(crate::notice::said(
                    "Support Regions marks solid and mesh bodies; the body picked is neither",
                    format!(
                        "body {} (from {from}) is neither a solid nor a mesh body",
                        self.body
                    ),
                ));
            }
        };
        let faced = ctx
            .kernel
            .triangle_mesh_faces(&shape, &tolerance)
            .map_err(|e| format!("the body's triangles: {e}"))?;
        if faced.mesh.triangles.is_empty() || faced.faces.len() != faced.mesh.triangles.len() {
            return Err("the body has no triangles to mark".to_owned());
        }
        let names: Vec<Vec<FaceName>> = ctx
            .kernel
            .faces(&shape)
            .map_err(|e| format!("the body's faces: {e}"))?
            .into_iter()
            .map(|face| face.names.iter().filter_map(|n| n.parse().ok()).collect())
            .collect();
        let mut regions = Vec::with_capacity(self.regions.len());
        for (k, region) in self.regions.iter().enumerate() {
            let number = k + 1;
            let found = ctx.faces_on(self.body, &shape, &region.faces)?;
            let mut faces: Vec<u32> = Vec::new();
            for name in &found {
                faces.extend(faces_found(&names, name).into_iter().map(|(i, _)| i as u32));
            }
            faces.sort_unstable();
            faces.dedup();
            let mut profiles = Vec::with_capacity(region.profiles.len());
            for profile in &region.profiles {
                profiles.push(profile_pick(ctx, profile, number)?);
            }
            regions.push(MarkRegion {
                state: region.state,
                faces,
                profiles,
            });
        }
        let marks = mark(&faced.mesh, &faced.faces, &regions);
        for (k, region) in self.regions.iter().enumerate() {
            let number = k + 1;
            if marks.covered[k].contains(&0) {
                return Err(if region.faces.is_empty() {
                    format!(
                        "Region {number}: a sketch profile it marks meets none of the body \
                         where its sketch's plane sees the body through it"
                    )
                } else {
                    format!(
                        "Region {number}: a sketch profile it marks meets none of its faces \
                         where its sketch's plane sees the body through it"
                    )
                });
            }
            if marks.taken[k] == 0 {
                return Err(format!(
                    "Region {number} takes none of the body: pick more of the body for it, or \
                     remove it"
                ));
            }
        }
        let mut output = FeatureOutput::default();
        let lines = outlines(&faced.mesh, &marks.states);
        if !lines.is_empty() {
            output.inputs = Some(FeatureInputs {
                edges: lines,
                ..FeatureInputs::default()
            });
        }
        // A line for each count, each a whole message for one and for
        // several (mitcad#3077).
        let plural_count = self.regions.len();
        ctx.inform(if plural_count == 1 {
            "Marked 1 region of the body for the slicer's supports".to_owned()
        } else {
            format!("Marked {plural_count} regions of the body for the slicer's supports")
        });
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(faces: &[&str], profiles: &[&str]) -> SupportRegion {
        SupportRegion {
            state: SupportState::Enforcer,
            faces: faces.iter().map(|f| f.parse().unwrap()).collect(),
            profiles: profiles
                .iter()
                .map(|r| ProfileRef::new("F1".parse().unwrap(), r.parse().unwrap()))
                .collect(),
        }
    }

    #[test]
    fn regions_are_checked_in_words() {
        assert_eq!(
            check_regions(&[]).unwrap_err(),
            "Support Regions needs a region to mark"
        );
        let error = check_regions(&[region(&["F2:end(r{c1})"], &[]), region(&[], &[])]);
        assert!(error.unwrap_err().starts_with("region 2 has no picks"));
        assert!(check_regions(&[region(&[], &["r{c1}"])]).is_ok());
    }

    #[test]
    fn the_file_form_reads_and_writes_back() {
        let value = serde_json::json!({
            "type": "support_regions",
            "body": "F2.b0",
            "regions": [
                {"state": "enforcer", "profiles": [{"sketch": "F3", "region": "r{c1}"}]},
                {"state": "blocker", "faces": ["F2:start(r{c1})"]}
            ]
        });
        let def: super::super::FeatureDef<String> = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(def.type_name(), "support_regions");
        assert_eq!(serde_json::to_value(&def).unwrap(), value);
        let wrong = serde_json::json!({"type": "support_regions", "body": "F2.b0",
            "regions": [{"state": "everywhere", "faces": ["F2:start(r{c1})"]}]});
        assert!(serde_json::from_value::<super::super::FeatureDef<String>>(wrong).is_err());
    }
}
