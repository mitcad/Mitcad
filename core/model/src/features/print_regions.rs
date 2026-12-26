// SPDX-License-Identifier: MIT
//! Print Regions (mitcad#3837; the algorithms in
//! `crate::mesh_tools::print_regions`): areas of a solid or mesh body
//! picked for multicolour 3D printing, as a new mesh body coloured by
//! region, or split into closed mesh bodies printed on their own. The body
//! it starts from stays as it was and is hidden in the same undo step, as
//! the mesh edits do (`features/mesh_tools.rs`, `document/mesh_convert.rs`).
//!
//! A solid is triangulated as a 3MF export's Medium refinement does; a mesh
//! body's triangles are taken as stored. Each region is picked by height
//! bands, angle growths, lassos and brush strokes, each adding triangles or
//! taking them out; a later region paints over an earlier one.
//!
//! - Colours (the default): one new mesh body, a face per region, named
//!   `<feature>:import(<k + 1>)` for region k, and the triangles no region
//!   takes as the face `<feature>:import(0)`. Adding or editing the
//!   feature gives region k's face the appearance of its colour
//!   (`document/print_region_looks.rs`); the body shows as the body it was
//!   made from elsewhere.
//! - Split (`split`): a new closed mesh body per piece: body k the first
//!   piece of region k, then the regions' further pieces in order, then
//!   the pieces of the rest. A region's pieces show in its colour (the
//!   first piece's appearance, the further ones made from it), the rest's
//!   as the body they were made from. A split that cannot give closed
//!   pieces is refused in words.

#[cfg(test)]
#[path = "print_regions_tests.rs"]
mod tests;

use serde::{Deserialize, Serialize};

use super::mapping::map_params;
use super::mesh_tools::{AS_STORED, MeshLasso, check_range, mesh_body};
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    References, is_false,
};
use crate::exchange::{BodyKind, Refinement, RefinementPreset, TriangleMesh};
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::mesh_tools::print_regions::{PickBy, RegionPick, paint, split};
use crate::mesh_tools::region::{Brush, Lasso};
use crate::mesh_tools::{joined, volume};
use crate::parameters::ParamId;

/// The most regions one feature paints.
pub const MAX_REGIONS: usize = 100;

/// The most pieces a split makes bodies of.
pub const MAX_PIECES: usize = 1000;

/// A height band: the triangles whose middles lie between `from` and `to`
/// (mm along the component's Z axis, `from` below `to`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeightBand {
    pub from: f64,
    pub to: f64,
}

/// An angle growth: the triangles reached from the one nearest `seed` (a
/// point on the body, in the component's coordinates) across edges whose
/// triangles' normals differ by at most `angle` (radians, above 0 and at
/// most 180 degrees).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AngleGrowth {
    pub seed: [f64; 3],
    pub angle: f64,
}

/// One pick of a region: exactly one of a height band, an angle growth, a
/// lasso (as Remove Region's, the triangles facing the viewer) or a brush
/// stroke (points; the feature's `radius`), its triangles added to the
/// region, or taken out of it with `remove`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrintRegionPick {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<HeightBand>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle: Option<AngleGrowth>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lasso: Option<MeshLasso>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub brush: Vec<[f64; 3]>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub remove: bool,
}

/// A region: its colour (sRGB, each 0 to 1) and its picks in order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrintRegion {
    pub color: [f64; 3],
    pub picks: Vec<PrintRegionPick>,
}

/// Regions of a solid or mesh body painted for multicolour printing, or
/// split into closed pieces (see the module docs); `radius` is the brush
/// strokes' (mm), needed when a pick is one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(bound(deserialize = "P: Deserialize<'de>"))]
pub struct PrintRegionsDef<P = ParamId> {
    pub body: BodyUid,
    pub regions: Vec<PrintRegion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<P>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub split: bool,
}

impl<P> PrintRegionsDef<P> {
    pub const TYPE: &'static str = "print_regions";
    pub const BASE_NAME: &'static str = "PrintRegions";

    map_params! {
        PrintRegionsDef {
            body: copy,
            regions: clone,
            radius: option,
            split: copy,
        }
    }
}

fn finite(point: &[f64; 3]) -> bool {
    point.iter().all(|v| v.is_finite())
}

/// What is wrong with the regions as written, in words; `radius` whether
/// the feature has a brush radius.
fn check_regions(regions: &[PrintRegion], radius: bool) -> Result<(), String> {
    if regions.is_empty() {
        return Err("Print Regions needs a region to paint".to_owned());
    }
    if regions.len() > MAX_REGIONS {
        return Err(format!(
            "Print Regions paints at most {MAX_REGIONS} regions, got {}",
            regions.len()
        ));
    }
    for (k, region) in regions.iter().enumerate() {
        let number = k + 1;
        if !region
            .color
            .iter()
            .all(|c| c.is_finite() && (0.0..=1.0).contains(c))
        {
            return Err(format!(
                "region {number}: a color's parts must each be from 0 to 1"
            ));
        }
        if region.picks.is_empty() {
            return Err(format!(
                "region {number} has no picks: pick an area of the body for it, or remove it"
            ));
        }
        for pick in &region.picks {
            let kinds = usize::from(pick.height.is_some())
                + usize::from(pick.angle.is_some())
                + usize::from(pick.lasso.is_some())
                + usize::from(!pick.brush.is_empty());
            if kinds != 1 {
                return Err(format!(
                    "region {number}: each pick is one of a height band, an angle growth, a \
                     lasso or a brush stroke"
                ));
            }
            if let Some(band) = pick.height
                && !(band.from.is_finite() && band.to.is_finite() && band.from < band.to)
            {
                return Err(format!(
                    "region {number}: a height band's bottom must lie below its top"
                ));
            }
            if let Some(growth) = pick.angle
                && !(finite(&growth.seed)
                    && growth.angle.is_finite()
                    && growth.angle > 0.0
                    && growth.angle <= std::f64::consts::PI + 1e-12)
            {
                return Err(format!(
                    "region {number}: an angle growth's angle must be more than 0 and at most \
                     180 degrees"
                ));
            }
            if let Some(lasso) = &pick.lasso
                && (lasso.points.len() < 3 || !lasso.points.iter().all(finite))
            {
                return Err(format!("region {number}: a lasso needs at least 3 points"));
            }
            if !pick.brush.is_empty() && !radius {
                return Err("a brush stroke needs the brush's radius".to_owned());
            }
            if !pick.brush.iter().all(finite) {
                return Err(format!(
                    "region {number}: a brush stroke's points must be numbers"
                ));
            }
        }
    }
    Ok(())
}

/// The algorithm's pick of a definition's (checked: exactly one kind).
fn pick_of(pick: &PrintRegionPick, radius: f64) -> RegionPick {
    let by = if let Some(band) = pick.height {
        PickBy::Height {
            from: band.from,
            to: band.to,
        }
    } else if let Some(growth) = pick.angle {
        PickBy::Angle {
            seed: growth.seed,
            angle: growth.angle,
        }
    } else if let Some(lasso) = &pick.lasso {
        PickBy::Lasso(Lasso {
            normal: lasso.normal,
            points: lasso.points.clone(),
        })
    } else {
        PickBy::Brush(Brush {
            radius,
            points: pick.brush.clone(),
        })
    };
    RegionPick {
        by,
        remove: pick.remove,
    }
}

/// The body's triangles, their shared corners joined: a mesh body's as
/// stored, a solid's as the Medium refinement meshes it; refused, in
/// words, for a body of another kind.
fn body_mesh<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: BodyUid,
) -> Result<TriangleMesh, String> {
    let shape = ctx.body(body)?;
    let kind = ctx
        .kernel
        .body_kind(&shape)
        .map_err(|e| format!("the body's kind: {e}"))?;
    let tolerance = match kind {
        BodyKind::Mesh => AS_STORED,
        BodyKind::Solid => Refinement::Preset(RefinementPreset::Medium).tolerance(),
        _ => {
            let from = ctx.feature_name(body.feature);
            return Err(crate::notice::said(
                "Print Regions works on solid and mesh bodies; the body picked is neither",
                format!("body {body} (from {from}) is neither a solid nor a mesh body"),
            ));
        }
    };
    let mesh = ctx
        .kernel
        .triangle_mesh(&shape, &tolerance)
        .map_err(|e| format!("the body's triangles: {e}"))?;
    let mesh = joined(&mesh);
    if mesh.triangles.is_empty() {
        return Err("the body has no triangles with area".to_owned());
    }
    Ok(mesh)
}

impl FeatureInfo for PrintRegionsDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        check_regions(&self.regions, self.radius.is_some())?;
        ctx.body(self.body)
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        if let Some(id) = self.radius {
            check_range("the brush radius", value(id), 0.0, 1e6, " mm")?;
        }
        Ok(())
    }

    fn creates_bodies(&self) -> bool {
        true
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::uses([self.body])
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for PrintRegionsDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let radius = self.radius.map(|id| ctx.param(id)).transpose()?;
        if let Some(r) = radius {
            check_range("the brush radius", r, 0.0, 1e6, " mm")?;
        }
        let mesh = body_mesh(ctx, self.body)?;
        let regions: Vec<Vec<RegionPick>> = self
            .regions
            .iter()
            .map(|r| {
                r.picks
                    .iter()
                    .map(|p| pick_of(p, radius.unwrap_or(0.0)))
                    .collect()
            })
            .collect();
        let painted = paint(&mesh, &regions)?;
        if let Some(k) = (0..regions.len()).find(|k| painted.count(Some(*k)) == 0) {
            let number = k + 1;
            return Err(format!(
                "Region {number} takes none of the body: pick more of the body for it, or \
                 remove it"
            ));
        }
        let mut output = FeatureOutput::default();
        if !self.split {
            // One body, a face per region and one for the rest.
            let mut shapes = Vec::new();
            for slot in std::iter::once(None).chain((0..regions.len()).map(Some)) {
                let part = painted.part(slot);
                if part.triangles.is_empty() {
                    continue;
                }
                let face = slot.map_or(0, |k| k as u32 + 1);
                shapes.push(mesh_body(ctx, &part, face)?);
            }
            let shape = if shapes.len() == 1 {
                shapes.pop().expect("one face")
            } else {
                ctx.kernel
                    .compound(&shapes)
                    .map_err(|e| format!("the colored mesh body: {e}"))?
            };
            let uid = ctx.new_body();
            output.changes.push(BodyChange::Set(uid, shape));
            output.made_from.insert(uid, self.body);
            // A line for each count, each a whole message for one and for
            // several (mitcad#3077).
            let plural_count = regions.len();
            ctx.inform(if plural_count == 1 {
                "Colored 1 region of the body".to_owned()
            } else {
                format!("Colored {plural_count} regions of the body")
            });
            return Ok(output);
        }
        let pieces = split(&painted, regions.len())?;
        if pieces.len() > MAX_PIECES {
            return Err(format!(
                "the body splits into {} pieces; Print Regions makes at most {MAX_PIECES}",
                pieces.len()
            ));
        }
        // Body k the first piece of region k, then the regions' further
        // pieces, then the rest's.
        let mut order: Vec<usize> = Vec::with_capacity(pieces.len());
        for k in 0..regions.len() {
            if let Some(first) = pieces.iter().position(|p| p.region == Some(k)) {
                order.push(first);
            }
        }
        for (i, piece) in pieces.iter().enumerate() {
            if piece.region.is_some() && !order.contains(&i) {
                order.push(i);
            }
        }
        order.extend(
            pieces
                .iter()
                .enumerate()
                .filter(|(_, p)| p.region.is_none())
                .map(|(i, _)| i),
        );
        let mut firsts: Vec<Option<BodyUid>> = vec![None; regions.len()];
        let mut smallest = f64::INFINITY;
        for (n, &i) in order.iter().enumerate() {
            let piece = &pieces[i];
            let shape = mesh_body(ctx, &piece.mesh, n as u32)?;
            let uid = ctx.new_body();
            output.changes.push(BodyChange::Set(uid, shape));
            let from = match piece.region {
                Some(k) => match firsts[k] {
                    Some(first) => first,
                    None => {
                        firsts[k] = Some(uid);
                        self.body
                    }
                },
                None => self.body,
            };
            output.made_from.insert(uid, from);
            smallest = smallest.min(volume(&piece.mesh).abs());
        }
        let plural_count = order.len();
        let smallest = (smallest * 1000.0).round() / 1000.0;
        ctx.inform(if plural_count == 1 {
            format!("Split the body into 1 closed piece ({smallest} mm³)")
        } else {
            format!(
                "Split the body into {plural_count} closed pieces; the smallest holds \
                 {smallest} mm³"
            )
        });
        Ok(output)
    }
}
