// SPDX-License-Identifier: MIT
//! Living Hinge (mitcad#7214; reference/build.md "Living Hinge"): rows of
//! staggered slits cut through a flat plate inside the closed profiles of a
//! sketch, so that the plate bends there. The slits are in the body, which
//! stays flat: a part to print or to cut as it is. (Kerf Bend bends a laser
//! sheet's plate instead and has its slits in the Flat Pattern only.)
//!
//! It works as Cell Grid does, with its code: the slits are planned in
//! plain Rust ([`plan`]), swept along the sketch's normal as one extrusion,
//! and cut from the targets once. The bodies keep their ids; the input
//! shapes are not changed.
//!
//! What the plan needs besides the area is where the plate ends, as a slit
//! may run out through the plate's own edge and must stop where the plate
//! goes on: the plate's outline ([`Plate`]) is its section between its two
//! flat faces parallel to the sketch, and for a body of several levels the
//! union of its sections between them, seen along the sketch's normal.
//!
//! A slit's side faces are named by its row and its place along it, as a
//! cell's are by its lattice index ([`cell_curve`]): side `s` of piece `p`
//! of a slit has the number `4 p + s`, 0 along it, 1 round its end, 2 back
//! and 3 round its start.

use mitcad_model_leaves::features::living_hinge::plan;

pub use plan::{EdgeSlits, HingePlan, HingeSpec, MAX_SLITS, Slit};

use mitcad_vec3::{add, dot, scale, sub};
use serde::{Deserialize, Serialize};

use super::base::apply_tool;
use super::cell_grid::{CellDirection, Sweep, cell_curve, field_regions, in_plane};
use super::extrude::{
    Operation, ProfileRef, check_profiles, profile_references, profile_regions, through_all_length,
};
use super::face_refs::kernel_error;
use super::finger_joint::one_tool;
use super::geom_ref::{GeomRef, Want};
use super::mapping::map_params;
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    References, is_false,
};
use crate::datum::{DatumPlane, SurfaceGeometry};
use crate::ids::{BodyUid, EntityUid};
use crate::kernel::{BooleanOp, Kernel};
use crate::parameters::ParamId;
use crate::profile::{ProfileLoop, ProfileRegion, ProfileSegment, SegmentGeometry, SketchFrame};
use crate::sheet::{SheetChange, SlitLattice};
use crate::topo::SegmentKey;

/// How far a flat face may lean from the sketch's plane and be parallel to
/// it (the cosine's distance from 1).
const PARALLEL: f64 = 1e-9;
/// Two flat faces nearer than this lie on one level, mm.
const ONE_LEVEL: f64 = 1e-4;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct LivingHingeDef<P = ParamId> {
    /// The area: regions of one sketch, nested as a Cell Grid's.
    #[serde(deserialize_with = "super::extrude::profile_set")]
    pub profiles: Vec<ProfileRef>,
    /// A slit's length, tip to tip.
    pub slit_length: P,
    /// The material between two slits of a row.
    pub gap: P,
    /// Between the centre lines of two rows.
    pub pitch: P,
    pub slit_width: P,
    /// How deep the slits go; not with `through_all`.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub depth: Option<P>,
    /// Through every target, both ways from the sketch, instead of a depth.
    #[serde(default, skip_serializing_if = "is_false")]
    pub through_all: bool,
    /// Which way a depth goes.
    #[serde(default, skip_serializing_if = "is_negative")]
    pub direction: CellDirection,
    /// The slits' direction from the sketch's x axis; default 0.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub angle: Option<P>,
    /// A point a slit's middle sits on, projected onto the sketch plane;
    /// none: the slits are centred on the area.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<GeomRef>,
    /// What happens to the slits at the plate's own edge.
    #[serde(default, skip_serializing_if = "is_run_out")]
    pub edge_slits: EdgeSlits,
    /// The least material between a slit's end and the edges; default 0.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub margin: Option<P>,
    /// The bodies cut; none: every body the slits reach.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<BodyUid>,
}

fn is_negative(direction: &CellDirection) -> bool {
    *direction == CellDirection::Negative
}

fn is_run_out(edge_slits: &EdgeSlits) -> bool {
    *edge_slits == EdgeSlits::RunOut
}

impl<P> LivingHingeDef<P> {
    pub const TYPE: &'static str = "living_hinge";
    pub const BASE_NAME: &'static str = "LivingHinge";

    map_params! {
        LivingHingeDef {
            profiles: clone,
            slit_length: param,
            gap: param,
            pitch: param,
            slit_width: param,
            depth: option,
            through_all: copy,
            direction: copy,
            angle: option,
            anchor: clone,
            edge_slits: copy,
            margin: option,
            targets: clone,
        }
    }
}

/// The slits' values of a definition, checked: the spec without its anchor,
/// and the depth (None: through all).
fn values(
    def: &LivingHingeDef,
    value: &mut dyn FnMut(ParamId) -> Result<f64, String>,
) -> Result<(HingeSpec, Option<f64>), String> {
    let spec = HingeSpec {
        slit_length: value(def.slit_length)?,
        gap: value(def.gap)?,
        pitch: value(def.pitch)?,
        slit_width: value(def.slit_width)?,
        angle: def.angle.map(&mut *value).transpose()?.unwrap_or(0.0),
        anchor: None,
        edge_slits: def.edge_slits,
        margin: def.margin.map(&mut *value).transpose()?.unwrap_or(0.0),
    };
    plan::check(&spec)?;
    let depth = match (def.through_all, def.depth) {
        (true, _) => None,
        (false, Some(id)) => {
            let depth = value(id)?;
            if !(depth.is_finite() && depth > 0.0) {
                return Err("the slits' depth must be greater than zero".to_owned());
            }
            Some(depth)
        }
        (false, None) => {
            return Err("a living hinge needs a depth, or through all".to_owned());
        }
    };
    Ok((spec, depth))
}

impl FeatureInfo for LivingHingeDef {
    fn references(&self) -> References {
        let mut references = References::default();
        profile_references(&self.profiles, &mut references);
        if let Some(anchor) = &self.anchor {
            anchor.add_to(&mut references);
        }
        for body in &self.targets {
            references.body(*body);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        check_profiles(ctx, &self.profiles)?;
        if let Some(anchor) = &self.anchor {
            anchor.check(ctx, Want::Point)?;
        }
        for (k, body) in self.targets.iter().enumerate() {
            if self.targets[..k].contains(body) {
                return Err(format!("body {body} is listed more than once"));
            }
            ctx.body(*body)?;
        }
        Ok(())
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        values(self, &mut |id| Ok(value(id))).map(|_| ())
    }

    fn profiles(&self) -> &[ProfileRef] {
        &self.profiles
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::by_operation(Operation::Cut, &self.targets).making_own_bodies()
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for LivingHingeDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let (mut spec, depth) = values(self, &mut |id| ctx.param(id))?;
        let (sketch, regions) = profile_regions(ctx, &self.profiles)?;
        let frame = sketch.frame;
        if let Some(anchor) = &self.anchor {
            spec.anchor = Some(in_plane(&frame, ctx.point(anchor)?));
        }
        let area: Vec<ProfileLoop> = regions.iter().flat_map(|r| r.loops.clone()).collect();
        let participants = if self.targets.is_empty() {
            ctx.surface_bodies()
        } else {
            self.targets
                .iter()
                .map(|uid| ctx.surface_body(*uid).map(|shape| (*uid, shape)))
                .collect::<Result<Vec<_>, _>>()?
        };
        if participants.is_empty() {
            return Err("there is no body to cut the slits in".to_owned());
        }
        // Through all goes both ways: the sketch may lie on either face of
        // the plate or in its middle.
        let symmetric = depth.is_none() || self.direction == CellDirection::Symmetric;
        let normal = frame.normal();
        let direction = if !symmetric && self.direction == CellDirection::Negative {
            normal.map(|v| -v)
        } else {
            normal
        };
        let corners = area_corners(&frame, &area);
        let depth = match depth {
            Some(depth) => depth,
            None => through_all_length(ctx.kernel, &corners, direction, &participants, true)?,
        };
        // The heights the slits reach, along the sketch's normal.
        let reach = match (symmetric, self.direction) {
            (true, _) => [-depth, depth],
            (false, CellDirection::Negative) => [-depth, 0.0],
            (false, _) => [0.0, depth],
        };
        let plate = Plate::read(
            ctx,
            &frame,
            &participants,
            !self.targets.is_empty(),
            &corners,
            reach,
        )?;
        let planned = plan::plan(&area, &plate.outline, &spec)?;

        let slits: Vec<ProfileRegion> = planned
            .slits
            .iter()
            .map(|slit| slit.region(cell_curve))
            .collect();
        let sweep = Sweep {
            feature: ctx.uid,
            frame,
            direction,
            depth,
            symmetric,
        };
        let tool = ctx
            .kernel
            .extrude_feature(&sweep.spec(&slits))
            .map_err(kernel_error)?;
        let changes = apply_tool(ctx, BooleanOp::Cut, &participants, &tool, "living hinge")?;
        // A body the cut added is a piece that came off the plate.
        if changes.iter().any(
            |change| matches!(change, BodyChange::Set(uid, _) if participants.iter().all(|(p, _)| p != uid)),
        ) {
            return Err(
                "the slits would cut a piece off the plate: change the area, use shorter slits or \
                 a larger gap, or choose another Edge Slits"
                    .to_owned(),
            );
        }
        for body in &self.targets {
            let reached = changes.iter().any(|change| match change {
                BodyChange::Set(uid, _) | BodyChange::Remove(uid) => uid == body,
            });
            if !reached {
                ctx.warn(format!("the slits do not reach body {body}"));
            }
        }
        if spec.slit_length <= spec.gap {
            ctx.warn(
                "the slits are not longer than the gap between them, so the rows do not overlap \
                 and the plate hardly bends",
            );
        }
        if planned.stopped > 0 {
            ctx.warn(
                "a solid border is left at the plate's edge across the bend, which keeps the plate \
                 from bending: choose Run Out for Edge Slits to cut through it",
            );
        }
        ctx.remark(counted(&planned), Vec::new());
        if let Some([low, high]) = plate.levels
            && reach[0] <= low + ONE_LEVEL
            && reach[1] >= high - ONE_LEVEL
        {
            ctx.remark(bending(&spec, planned.rows, high - low), Vec::new());
        }
        let mut output = FeatureOutput {
            changes,
            tool: Some(tool),
            ..FeatureOutput::default()
        };
        self.keep_sheets(ctx, &mut output)?;
        Ok(output)
    }
}

impl LivingHingeDef {
    /// A sheet-metal part takes the slits into its Flat Pattern as it does
    /// an ordinary cut's openings; a hinge it cannot be developed with is
    /// refused with the reason, as its slits are of use only in a part that
    /// is cut out flat.
    fn keep_sheets<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        output: &mut FeatureOutput<K::Shape>,
    ) -> Result<(), String> {
        crate::sheet::adapt(ctx, &super::FeatureDef::LivingHinge(self.clone()), output);
        for change in output.sheets.values() {
            let reason = match change {
                SheetChange::Invalidate(reason) => crate::sheet::user_reason(reason),
                SheetChange::Set(state) if state.status() != "valid" => state
                    .invalidated
                    .as_ref()
                    .map(|d| crate::sheet::user_reason(&d.message))
                    .unwrap_or_default(),
                _ => continue,
            };
            return Err(format!(
                "the slits cannot be cut into this sheet metal part, as it would have no Flat \
                 Pattern: {reason}"
            ));
        }
        Ok(())
    }
}

/// `95 slits (rows: 27, whole: 41, shortened: 26, run out: 28)`: a whole
/// message for one slit and one for several, the other counts after colons
/// (docs/translations.md, "Counts of several kinds"; mitcad#7374).
pub fn counted(plan: &HingePlan) -> String {
    let HingePlan {
        rows,
        whole,
        shortened,
        run_out,
        ..
    } = plan;
    let plural_count = plan.slits.len();
    if plural_count == 1 {
        format!("1 slit (rows: {rows}, whole: {whole}, shortened: {shortened}, run out: {run_out})")
    } else {
        format!(
            "{plural_count} slits (rows: {rows}, whole: {whole}, shortened: {shortened}, \
             run out: {run_out})"
        )
    }
}

/// Where the slits of `rows` rows through a plate of `thickness` close:
/// their geometry, not what the material takes.
pub fn bending(spec: &HingeSpec, rows: usize, thickness: f64) -> String {
    let lattice = SlitLattice {
        slit_length: spec.slit_length,
        gap: spec.gap,
        pitch: spec.pitch,
        slit_width: spec.slit_width,
    };
    let angle = 2.0 * rows as f64 * spec.slit_width / thickness;
    format!(
        "the slits close at an inside radius of {:.2} mm and an angle of {:.1}°",
        lattice.min_radius(thickness),
        angle.to_degrees()
    )
}

/// The corners of the area's box in the sketch plane, in 3D.
fn area_corners(frame: &SketchFrame, area: &[ProfileLoop]) -> Vec<[f64; 3]> {
    let (mut min, mut max) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in area
        .iter()
        .flat_map(|l| &l.segments)
        .flat_map(|s| s.geometry.sample())
    {
        for i in 0..2 {
            min[i] = min[i].min(p[i]);
            max[i] = max[i].max(p[i]);
        }
    }
    [min, [max[0], min[1]], max, [min[0], max[1]]]
        .map(|p| frame.point(p))
        .to_vec()
}

/// The plate the slits are cut in.
struct Plate {
    /// Its outline and its holes, in the sketch's plane, in no order.
    outline: Vec<SegmentGeometry>,
    /// The heights of its two faces along the sketch's normal, where it is
    /// one body of one thickness.
    levels: Option<[f64; 2]>,
}

impl Plate {
    /// The plate of `bodies` within `reach` over the area whose box has
    /// `corners`. A `picked` body has to have flat faces parallel to the
    /// sketch; of all bodies, the ones that have.
    fn read<K: Kernel>(
        ctx: &EvalContext<'_, K>,
        frame: &SketchFrame,
        bodies: &[(BodyUid, K::Shape)],
        picked: bool,
        corners: &[[f64; 3]],
        reach: [f64; 2],
    ) -> Result<Self, String> {
        let mut layers: Vec<Vec<SegmentGeometry>> = Vec::new();
        let mut thickness: Vec<Option<[f64; 2]>> = Vec::new();
        let mut near = false;
        for (_, shape) in bodies {
            if !picked && !meets(ctx, frame, shape, corners, reach)? {
                continue;
            }
            near = true;
            let levels = levels(ctx, frame, shape)?;
            if levels.len() < 2 {
                if picked {
                    return Err(NO_FLAT_FACE.to_owned());
                }
                continue;
            }
            thickness.push((levels.len() == 2).then(|| [levels[0], levels[1]]));
            for pair in levels.windows(2) {
                let section = section(ctx, frame, shape, (pair[0] + pair[1]) / 2.0)?;
                if !section.is_empty() {
                    layers.push(section);
                }
            }
        }
        if layers.is_empty() {
            return Err(if near {
                NO_FLAT_FACE.to_owned()
            } else {
                "the area does not lie over a plate the slits reach".to_owned()
            });
        }
        let levels = match thickness[..] {
            [one] => one,
            _ => None,
        };
        let outline = if layers.len() == 1 {
            layers.remove(0)
        } else {
            united(ctx, frame, &layers)?
        };
        Ok(Self { outline, levels })
    }
}

const NO_FLAT_FACE: &str =
    "the body has no flat faces parallel to the sketch: a living hinge is cut in a flat plate";

/// Whether the box of `shape` comes within `reach` of the area whose box
/// has `corners`.
fn meets<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    frame: &SketchFrame,
    shape: &K::Shape,
    corners: &[[f64; 3]],
    reach: [f64; 2],
) -> Result<bool, String> {
    let Some(bounds) = ctx.kernel.bounding_box(shape).map_err(kernel_error)? else {
        return Ok(false);
    };
    let along = |points: &mut dyn Iterator<Item = [f64; 3]>, axis: [f64; 3]| {
        points
            .map(|p| dot(sub(p, frame.origin), axis))
            .fold([f64::INFINITY, f64::NEG_INFINITY], |[low, high], t| {
                [low.min(t), high.max(t)]
            })
    };
    let overlap = |a: [f64; 2], b: [f64; 2]| a[0] < b[1] && b[0] < a[1];
    Ok([frame.x_axis, frame.y_axis].into_iter().all(|axis| {
        overlap(
            along(&mut bounds.corners(), axis),
            along(&mut corners.iter().copied(), axis),
        )
    }) && overlap(along(&mut bounds.corners(), frame.normal()), reach))
}

/// The heights of the flat faces of `shape` parallel to the sketch, along
/// its normal, each once and in order.
fn levels<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    frame: &SketchFrame,
    shape: &K::Shape,
) -> Result<Vec<f64>, String> {
    let up = frame.normal();
    let mut levels: Vec<f64> = ctx
        .kernel
        .face_geometries(shape)
        .map_err(kernel_error)?
        .into_iter()
        .filter_map(|(_, surface)| match surface {
            SurfaceGeometry::Plane { origin, normal }
                if dot(normal, up).abs() >= 1.0 - PARALLEL =>
            {
                Some(dot(sub(origin, frame.origin), up))
            }
            _ => None,
        })
        .collect();
    levels.sort_by(f64::total_cmp);
    levels.dedup_by(|a, b| (*a - *b).abs() <= ONE_LEVEL);
    Ok(levels)
}

/// Where the plane `height` over the sketch cuts `shape`, in the sketch's
/// coordinates.
fn section<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    frame: &SketchFrame,
    shape: &K::Shape,
    height: f64,
) -> Result<Vec<SegmentGeometry>, String> {
    let plane = DatumPlane {
        origin: add(frame.origin, scale(frame.normal(), height)),
        x_axis: frame.x_axis,
        y_axis: frame.y_axis,
    };
    ctx.kernel
        .section_curves(shape, None, &plane)
        .map_err(kernel_error)?
        .iter()
        .map(|piece| crate::sheet::planar_curve(&piece.curve, frame))
        .collect()
}

/// The outline of `layers` together: each swept to one height over the
/// sketch, united by the kernel, and the union's section.
fn united<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    frame: &SketchFrame,
    layers: &[Vec<SegmentGeometry>],
) -> Result<Vec<SegmentGeometry>, String> {
    const HEIGHT: f64 = 1.0;
    let sweep = Sweep {
        feature: ctx.uid,
        frame: *frame,
        direction: frame.normal(),
        depth: HEIGHT,
        symmetric: false,
    };
    let mut prisms = Vec::with_capacity(layers.len());
    for layer in layers {
        let loops = plan::closed_loops(layer)
            .ok_or("the outline of the plate could not be read as loops")?;
        let mut next = 0;
        let loops: Vec<ProfileLoop> = loops
            .into_iter()
            .map(|curves| ProfileLoop {
                segments: curves
                    .into_iter()
                    .map(|geometry| {
                        next += 1;
                        ProfileSegment {
                            key: SegmentKey::closed(EntityUid(next)),
                            geometry,
                        }
                    })
                    .collect(),
            })
            .collect();
        prisms.push(
            ctx.kernel
                .extrude_feature(&sweep.spec(&field_regions(&loops)?))
                .map_err(kernel_error)?,
        );
    }
    section(ctx, frame, &one_tool(ctx, prisms)?, HEIGHT / 2.0)
}
