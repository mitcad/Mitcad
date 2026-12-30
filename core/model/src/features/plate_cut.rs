// SPDX-License-Identifier: MIT
//! Plate cut (mitcad#7286; `reference/build.md`, "Frame plates"): what a
//! frame plate ([`super::frame_plate`]) does to a member, named
//! `PlateCut<n>`, a feature of the member's own component after the plate:
//!
//! - `level`: the member's end cut to a level base plate. The cut face is
//!   the end's face (`<F>:end_a`, `<F>:end_b`), as a miter's is.
//! - `holes`: the plate's bolt holes through the member's wall under the
//!   plate, or through the whole of it when the bolts go through.
//!
//! It reads the plate's definition and works the plate out from the members
//! as they are, so it follows the plate and both members.

use std::collections::BTreeMap;
use std::marker::PhantomData;

use serde::{Deserialize, Serialize};

use super::derived_part::end_tool;
use super::face_refs::kernel_error;
use super::frame_plate::{FramePlateDef, PlateAt, PlateKind, PlateLevel, PlateReader, work_out};
use super::mapping::map_params;
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureDef, FeatureInfo,
    FeatureOutput, RecomputeRole, References,
};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{BooleanOp, ExtrudeFeatureSpec, ExtrudeSide, ExtrudeStart, Kernel, SideEnd};
use crate::links::OccurrenceLink;
use crate::parameters::ParamId;
use crate::profile::{ProfileRegion, SketchFrame};
use crate::topo::RegionKey;
use crate::transform::Transform;

/// How far (mm) a hole's tool reaches before the member and past the wall
/// it goes through.
const PAST: f64 = 0.5;

/// What a frame plate cuts out of a member (the module's comment).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlateCutDef<P = ParamId> {
    /// The member's derived part, in this feature's component.
    pub member: FeatureUid,
    /// The plate's feature.
    pub plate: FeatureUid,
    /// Where the plate's members are seen, by their bodies.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub links: BTreeMap<BodyUid, OccurrenceLink>,
    #[serde(default, skip_serializing_if = "super::is_false")]
    pub level: bool,
    #[serde(default, skip_serializing_if = "super::is_false")]
    pub holes: bool,
    #[serde(skip)]
    pub values: PhantomData<P>,
}

impl<P> PlateCutDef<P> {
    pub const TYPE: &'static str = "plate_cut";
    pub const BASE_NAME: &'static str = "PlateCut";

    map_params! {
        PlateCutDef {
            member: copy,
            plate: copy,
            links: clone,
            level: copy,
            holes: copy,
            values: phantom,
        }
    }
}

impl FeatureInfo for PlateCutDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.features.insert(self.member);
        references.features.insert(self.plate);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(BodyUid::new(self.member, 0))?;
        let FeatureDef::FramePlate(plate) = &ctx.feature(self.plate)?.def else {
            return Err("a plate cut is made by a frame plate".to_owned());
        };
        if self.member != plate.member && Some(self.member) != plate.other {
            return Err("the plate is not on this member".to_owned());
        }
        if self.level && (plate.level == PlateLevel::None || self.member != plate.member) {
            return Err("only a level plate cuts its member's end".to_owned());
        }
        Ok(())
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these([BodyUid::new(self.member, 0)])
    }

    fn stored(&self) -> bool {
        // Not stored: it is cut again with the plate and its members.
        false
    }

    fn role(&self) -> RecomputeRole {
        RecomputeRole::Waits
    }
}

/// The tool of hole `i`: its outline from `low` to `high` along the plate's
/// z, in the member's coordinates by `into`.
fn hole_tool<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    at: &PlateAt,
    i: usize,
    into: &Transform,
    (low, high): (f64, f64),
) -> Result<K::Shape, String> {
    // The plate's own region has the outline first, then a loop per hole.
    let hole = at
        .shape
        .region()
        .loops
        .into_iter()
        .nth(i + 1)
        .ok_or("the plate has no such hole")?;
    let region = ProfileRegion {
        key: RegionKey::new(hole.segments.iter().map(|s| s.key.clone()))
            .ok_or("the hole has no outline")?,
        loops: vec![hole],
    };
    let direction = into.apply_vector([0.0, 0.0, 1.0]);
    ctx.kernel
        .extrude_feature(&ExtrudeFeatureSpec {
            feature: ctx.uid,
            frame: SketchFrame {
                origin: into.apply_point([0.0, 0.0, low]),
                x_axis: into.apply_vector([1.0, 0.0, 0.0]),
                y_axis: into.apply_vector([0.0, 1.0, 0.0]),
            },
            regions: std::slice::from_ref(&region),
            direction,
            start: ExtrudeStart::Offset(0.0),
            side1: ExtrudeSide {
                end: SideEnd::Distance(high - low),
                taper: 0.0,
                thin: None,
                walls: None,
            },
            side2: None,
            direction_by_offset: false,
        })
        .map_err(kernel_error)
}

impl<K: Kernel> Evaluate<K> for PlateCutDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let mut plate: FramePlateDef = match ctx
            .env
            .features
            .iter()
            .find(|f| f.uid == self.plate)
            .map(|f| &f.def)
        {
            Some(FeatureDef::FramePlate(def)) => def.clone(),
            _ => return Err("the frame plate is gone".to_owned()),
        };
        // As this feature sees the members.
        plate.links = self.links.clone();
        let values = plate.values(&mut |id| ctx.param(*id))?;
        let at = work_out(ctx, &plate, values)?;
        let body = BodyUid::new(self.member, 0);
        let mut shape = ctx.body(body)?;
        let own = self.member == plate.member;
        // From the plate's coordinates into this member's.
        let into = if own {
            at.end.after(&at.shape.frame)
        } else {
            let link = self
                .links
                .get(&body)
                .ok_or("the plate cut does not say where its member stands")?;
            let place = ctx.path_place(&link.source);
            crate::build::inverse(&place).after(&at.world())
        };
        if self.level {
            let b = plate.end.is_b();
            let point = into.translation;
            let normal = into.apply_vector([0.0, 0.0, 1.0]);
            let length = ctx
                .kernel
                .bounding_box(&shape)
                .map_err(kernel_error)?
                .map_or(1000.0, |box_| box_.max[2] - box_.min[2]);
            let tool = end_tool(ctx.kernel, self.member, b, length, (point, normal))
                .map_err(kernel_error)?;
            shape = cut(ctx, &shape, &tool)?.ok_or("the level cut does not meet the member")?;
        }
        if self.holes {
            let t = at.shape.thickness;
            let splice = plate.kind == PlateKind::Splice;
            for (i, hole) in at.shape.holes.iter().enumerate() {
                // A splice plate's holes before the joint are the first
                // member's, those past it the second's.
                if splice && (hole.center[1] < 0.0) != own {
                    continue;
                }
                let Some(clamp) = at.clamps.get(i).copied().flatten() else {
                    ctx.warn("a bolt hole does not reach the member");
                    continue;
                };
                let depth = if plate.both_sides { clamp - t } else { clamp };
                let span = if splice {
                    (-depth - PAST, PAST)
                } else {
                    (t - PAST, t + depth + PAST)
                };
                let tool = hole_tool(ctx, &at, i, &into, span)?;
                match cut(ctx, &shape, &tool)? {
                    Some(cut) => shape = cut,
                    None => ctx.warn("a bolt hole does not reach the member"),
                }
            }
        }
        Ok(FeatureOutput {
            changes: vec![BodyChange::Set(body, shape)],
            ..FeatureOutput::default()
        })
    }
}

/// `body` less `tool`: its largest piece; None when they do not meet.
fn cut<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: &K::Shape,
    tool: &K::Shape,
) -> Result<Option<K::Shape>, String> {
    let output = ctx
        .boolean(BooleanOp::Cut, &[body], tool)
        .map_err(kernel_error)?;
    if !output.touched.first().copied().unwrap_or(false) {
        return Ok(None);
    }
    let pieces: Vec<K::Shape> = output
        .pieces
        .into_iter()
        .filter(|p| p.sources.contains(&0))
        .map(|p| p.shape)
        .collect();
    largest(ctx.kernel, pieces)
        .map(Some)
        .ok_or_else(|| "the cut leaves nothing of the member".to_owned())
}

/// The piece with the largest box.
fn largest<K: Kernel>(kernel: &K, pieces: Vec<K::Shape>) -> Option<K::Shape> {
    if pieces.len() < 2 {
        return pieces.into_iter().next();
    }
    let size = |shape: &K::Shape| {
        kernel
            .bounding_box(shape)
            .ok()
            .flatten()
            .map_or(0.0, |b| (0..3).map(|i| b.max[i] - b.min[i]).sum::<f64>())
    };
    pieces
        .into_iter()
        .map(|p| (size(&p), p))
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, p)| p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_reads_and_writes_what_it_cuts() {
        let def: PlateCutDef<f64> = serde_json::from_value(serde_json::json!({
            "member": "F3", "plate": "F9", "holes": true
        }))
        .unwrap();
        assert!(def.holes && !def.level);
        let written = serde_json::to_value(&def).unwrap();
        assert_eq!(
            written,
            serde_json::json!({"member": "F3", "plate": "F9", "holes": true})
        );
    }
}
