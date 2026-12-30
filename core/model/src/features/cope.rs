// SPDX-License-Identifier: MIT
//! Cope (mitcad#7286; `reference/build.md`, "Copes"): a member's end cut to
//! the outer surface of the members it meets, named `Cope<n>`, a feature of
//! the member's own component after the joints that place them all. Round on
//! round at any angle and offset, round on square, square on round; an open
//! section (a beam, an angle) against an open one is cut to its real
//! outline, so that its web reaches the other's web.
//!
//! What is taken away for each member met ([`tools`]):
//!
//! - everything past the middle of a closed section (a tube, a bar), or
//!   past where the coped member's axis meets an open one, so that what is
//!   wider than the other member ends beside it;
//! - the other member's outline, filled and grown by the `gap`, as long as
//!   it takes.
//!
//! The end keeps its frame (`end_a`, `end_b`), and the cut's face nearest
//! the member is the end's face. The members met are read where they stand
//! at this point of the timeline, so the cope follows them. [`unrolled`]
//! gives the coped end's outside unrolled flat, for a template.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::derived_part::end_tool;
use super::end_cap::{CapEnd, Outline, any_outer_loop, end_face};
use super::face_refs::kernel_error;
use super::frame_plate::PlateReader;
use super::frame_plate::shape::keyed;
use super::mapping::map_params;
use super::pattern::none;
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureDef, FeatureInfo,
    FeatureOutput, RecomputeRole, References,
};
use crate::datum::DatumPlane;
use crate::ids::{BodyUid, ComponentUid, FeatureUid};
use crate::kernel::{
    BooleanOp, Curve3, ExtrudeFeatureSpec, ExtrudeSide, ExtrudeStart, Kernel, SideEnd,
};
use crate::links::OccurrenceLink;
use crate::parameters::ParamId;
use crate::profile::{ProfileLoop, ProfileRegion, SegmentGeometry, SketchFrame};
use crate::topo::{FaceName, RegionKey};
use crate::transform::Transform;
use mitcad_vec3::{add, dot, norm, scale, sub};

type V3 = [f64; 3];

/// Two members nearer to parallel than this have no cope: 5 degrees.
const LEAST_SINE: f64 = 0.087;
/// The curve ids of the tools of two members met are this far apart.
const STRIDE: u32 = 1000;

/// A coped end (the module's comment).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CopeDef<P = ParamId> {
    /// The coped member's derived part, in this feature's component, and
    /// its end.
    pub member: FeatureUid,
    pub end: CapEnd,
    /// The derived parts of the members it is cut to, in the frame's order.
    pub to: Vec<FeatureUid>,
    /// Where they all are seen, by their bodies.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub links: BTreeMap<BodyUid, OccurrenceLink>,
    /// The room left for the weld, mm; none when left out.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub gap: Option<P>,
}

impl<P> CopeDef<P> {
    pub const TYPE: &'static str = "cope";
    pub const BASE_NAME: &'static str = "Cope";

    map_params! {
        CopeDef {
            member: copy,
            end: copy,
            to: clone,
            links: clone,
            gap: option,
        }
    }
}

impl FeatureInfo for CopeDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.features.insert(self.member);
        references.features.extend(self.to.iter().copied());
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(BodyUid::new(self.member, 0))?;
        if self.to.is_empty() {
            return Err("a cope is cut to another member: pick it".to_owned());
        }
        for part in std::iter::once(&self.member).chain(&self.to) {
            let entry = ctx.feature(*part)?;
            if !matches!(entry.def, FeatureDef::DerivedPart(_)) {
                return Err(format!(
                    "{} is no member placed by the Build tab",
                    entry.name
                ));
            }
        }
        if self.to.contains(&self.member) {
            return Err("a member is not cut to itself".to_owned());
        }
        Ok(())
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        check_gap(self.gap.map_or(0.0, value))
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these([BodyUid::new(self.member, 0)])
    }

    fn stored(&self) -> bool {
        // Not stored: it is cut again where the members stand.
        false
    }

    fn role(&self) -> RecomputeRole {
        RecomputeRole::Waits
    }
}

fn check_gap(gap: f64) -> Result<(), String> {
    if gap.is_nan() || gap < 0.0 {
        return Err("the cope's gap must be zero or more".to_owned());
    }
    Ok(())
}

/// A member's section across its axis: its outline, whether it is closed,
/// and the frame it is in (z along the member), in the part's coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct MemberOutline {
    pub outline: Outline,
    pub closed: bool,
    pub frame: Transform,
}

/// A member's section: from a square end's face, or cut across its middle
/// when both its ends are cut.
pub fn member_outline<R: PlateReader>(
    r: &mut R,
    part: FeatureUid,
) -> Result<MemberOutline, String> {
    let body = r.member_body(part)?;
    let frames = [
        r.member_frame(part, CapEnd::A.frame())?,
        r.member_frame(part, CapEnd::B.frame())?,
    ];
    for (end, frame) in [CapEnd::A, CapEnd::B].into_iter().zip(&frames) {
        let into = crate::build::inverse(frame);
        let curves: Vec<Curve3> = r
            .plate_kernel()
            .face_boundary(&body, &end_face(part, end))
            .unwrap_or_default()
            .into_iter()
            .map(|(_, c)| c)
            .collect();
        if !square(&curves, &into) {
            continue;
        }
        if let Some((outline, closed)) = any_outer_loop(&curves, &into) {
            return Ok(MemberOutline {
                outline,
                closed,
                frame: *frame,
            });
        }
    }
    // Both ends cut: across the middle.
    let [origin, x, y, _] = crate::build::parts(&frames[1]);
    let middle = scale(add(origin, frames[0].translation), 0.5);
    let plane = DatumPlane {
        origin: middle,
        x_axis: x,
        y_axis: y,
    };
    let curves: Vec<Curve3> = r
        .plate_kernel()
        .section_curves(&body, None, &plane)
        .map_err(kernel_error)?
        .into_iter()
        .map(|c| c.curve)
        .collect();
    let mut frame = frames[1];
    frame.translation = middle;
    let (outline, closed) = any_outer_loop(&curves, &crate::build::inverse(&frame))
        .ok_or_else(|| format!("{} has no section to cut to", r.member_name(part)))?;
    Ok(MemberOutline {
        outline,
        closed,
        frame,
    })
}

/// Whether a boundary lies square across the axis of a frame.
fn square(curves: &[Curve3], into: &Transform) -> bool {
    let mut heights: Vec<f64> = Vec::new();
    for curve in curves {
        match curve {
            Curve3::Line { start, end } => {
                heights.push(into.apply_point(*start)[2]);
                heights.push(into.apply_point(*end)[2]);
            }
            Curve3::Conic { center, normal, .. } => {
                heights.push(into.apply_point(*center)[2]);
                if into.apply_vector(*normal)[2].abs() < 1.0 - 1e-9 {
                    return false;
                }
            }
            Curve3::BSpline { poles, .. } => {
                heights.extend(poles.iter().map(|p| into.apply_point(*p)[2]));
            }
            Curve3::Point(_) | Curve3::Helix { .. } => return false,
        }
    }
    let Some(first) = heights.first().copied() else {
        return false;
    };
    heights.iter().all(|h| (h - first).abs() < 1e-5)
}

/// What a cope takes away for one member met, in the coped member's
/// coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct CopeTool {
    /// Everything past this plane (a point and its outward normal).
    pub plane: (V3, V3),
    /// The other member's outline grown by the gap, extruded along the
    /// frame's normal by `length`.
    pub frame: SketchFrame,
    pub region: ProfileRegion,
    pub length: f64,
    /// The outline's piece nearest the coped member, by its place.
    pub nearest: usize,
    /// The angle between the two members' axes, radians (at most 90°).
    pub angle: f64,
}

/// The tools of a cope, one per member met; `gap` in mm.
pub fn tools<P, R: PlateReader>(
    r: &mut R,
    def: &CopeDef<P>,
    gap: f64,
) -> Result<Vec<CopeTool>, String> {
    check_gap(gap)?;
    let place = |r: &mut R, part: FeatureUid| -> Result<Transform, String> {
        let link = def
            .links
            .get(&BodyUid::new(part, 0))
            .ok_or("the cope does not say where its members stand")?;
        Ok(r.path_place(&link.source))
    };
    let own = place(r, def.member)?;
    let end = r.member_frame(def.member, def.end.frame())?;
    let far = r.member_frame(def.member, def.end.other().frame())?;
    let length = norm(sub(end.translation, far.translation));
    let out = crate::build::z_axis(&end);
    let mut made = Vec::with_capacity(def.to.len());
    for (k, part) in def.to.iter().enumerate() {
        let other = member_outline(r, *part)?;
        // From the other part's coordinates into this one's.
        let seen = crate::build::inverse(&own).after(&place(r, *part)?);
        let frame = seen.after(&other.frame);
        let [origin, x, y, axis] = crate::build::parts(&frame);
        let along = dot(out, axis);
        let across = sub(out, scale(axis, along));
        let sine = norm(across);
        if sine < LEAST_SINE {
            return Err(format!(
                "{} runs along the member: an end is coped to one it meets",
                r.member_name(*part)
            ));
        }
        let normal = scale(across, 1.0 / sine);
        let grown = other.outline.grown(gap)?;
        let (min, max) = grown.bounds();
        let size = (max[0] - min[0]) + (max[1] - min[1]);
        // The frame's origin moved along the other's axis beside the end.
        let beside = add(origin, scale(axis, dot(sub(end.translation, origin), axis)));
        let middle = frame.apply_vector([(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0, 0.0]);
        let centre = add(beside, middle);
        let past = if other.closed {
            centre
        } else {
            // Where the member's axis meets the open section: its web.
            let body = r.member_body(*part)?;
            let back = crate::build::inverse(&seen);
            let from = far.translation;
            let to = add(end.translation, scale(out, size + 1.0));
            let hit = r
                .plate_kernel()
                .segment_crossings(&body, back.apply_point(from), back.apply_point(to))
                .ok()
                .and_then(|hits| hits.into_iter().find(|(_, enters)| *enters))
                .map(|(f, _)| add(from, scale(sub(to, from), f)));
            hit.unwrap_or(centre)
        };
        let segments = grown.segments();
        let nearest = (0..segments.len())
            .min_by(|a, b| {
                let depth = |i: &usize| {
                    let p = middle_of(&segments[*i]);
                    dot(frame.apply_vector([p[0], p[1], 0.0]), normal)
                };
                depth(a).total_cmp(&depth(b))
            })
            .unwrap_or(0);
        let mut next = 1 + STRIDE * k as u32;
        let edge = keyed(&segments, &mut next);
        let half = length + size + 100.0;
        made.push(CopeTool {
            plane: (past, normal),
            frame: SketchFrame {
                origin: sub(beside, scale(axis, half)),
                x_axis: x,
                y_axis: y,
            },
            region: region_of(edge)?,
            length: 2.0 * half,
            nearest,
            angle: sine.atan2(along.abs()),
        });
    }
    Ok(made)
}

fn region_of(edge: ProfileLoop) -> Result<ProfileRegion, String> {
    Ok(ProfileRegion {
        key: RegionKey::new(edge.segments.iter().map(|s| s.key.clone()))
            .ok_or("the other member has no outline")?,
        loops: vec![edge],
    })
}

/// A point about the middle of a piece of an outline.
fn middle_of(segment: &SegmentGeometry) -> [f64; 2] {
    match segment {
        SegmentGeometry::Line { start, end } => {
            [(start[0] + end[0]) / 2.0, (start[1] + end[1]) / 2.0]
        }
        SegmentGeometry::Arc {
            center,
            radius,
            start_angle,
            end_angle,
        } => {
            let mut to = *end_angle;
            if to < *start_angle {
                to += std::f64::consts::TAU;
            }
            let a = (start_angle + to) / 2.0;
            [center[0] + radius * a.cos(), center[1] + radius * a.sin()]
        }
        SegmentGeometry::Circle { center, .. }
        | SegmentGeometry::Ellipse { center, .. }
        | SegmentGeometry::EllipseArc { center, .. } => *center,
        SegmentGeometry::BSpline { poles, .. } => {
            poles.get(poles.len() / 2).copied().unwrap_or_default()
        }
    }
}

/// The filled outline of a member met, as a solid.
fn tool_solid<K: Kernel>(
    kernel: &K,
    feature: FeatureUid,
    tool: &CopeTool,
) -> Result<K::Shape, String> {
    kernel
        .extrude_feature(&ExtrudeFeatureSpec {
            feature,
            frame: tool.frame,
            regions: std::slice::from_ref(&tool.region),
            direction: tool.frame.normal(),
            start: ExtrudeStart::Offset(0.0),
            side1: ExtrudeSide {
                end: SideEnd::Distance(tool.length),
                taper: 0.0,
                thin: None,
                walls: None,
            },
            side2: None,
            direction_by_offset: false,
        })
        .map_err(kernel_error)
}

/// `body` less `tool`, the piece that holds the member's other end; and
/// whether the tool met the body.
fn cut<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: &K::Shape,
    tool: &K::Shape,
    far: V3,
) -> Result<(K::Shape, bool), String> {
    let output = ctx
        .boolean(BooleanOp::Cut, &[body], tool)
        .map_err(kernel_error)?;
    if !output.touched.first().copied().unwrap_or(false) {
        return Ok((body.clone(), false));
    }
    let kernel = ctx.kernel;
    let away = |shape: &K::Shape| {
        kernel
            .bounding_box(shape)
            .ok()
            .flatten()
            .map_or(f64::INFINITY, |b| {
                (b.min[2] - far[2]).abs().min((b.max[2] - far[2]).abs())
            })
    };
    output
        .pieces
        .into_iter()
        .filter(|p| p.sources.contains(&0))
        .map(|p| p.shape)
        .min_by(|a, b| away(a).total_cmp(&away(b)))
        .map(|shape| (shape, true))
        .ok_or_else(|| "the cope leaves nothing of the member".to_owned())
}

impl<K: Kernel> Evaluate<K> for CopeDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let gap = self.gap.map(|id| ctx.param(id)).transpose()?.unwrap_or(0.0);
        let made = tools(ctx, self, gap)?;
        let body = BodyUid::new(self.member, 0);
        let mut shape = ctx.body(body)?;
        let b = self.end.is_b();
        let far = ctx
            .mount(self.member, self.end.other().frame())?
            .translation;
        let length = made.first().map_or(1000.0, |t| t.length);
        let old_end = end_face(self.member, self.end);
        let mut near_face: Option<FaceName> = None;
        for (k, (tool, part)) in made.iter().zip(&self.to).enumerate() {
            let solid = tool_solid(ctx.kernel, ctx.uid, tool)?;
            // One coped before it that it no longer runs into.
            if k > 0 && !cut(ctx, &shape, &solid, far)?.1 {
                continue;
            }
            let past =
                end_tool(ctx.kernel, ctx.uid, b, length, tool.plane).map_err(kernel_error)?;
            shape = cut(ctx, &shape, &past, far)?.0;
            let (left, met) = cut(ctx, &shape, &solid, far)?;
            if !met {
                return Err(format!(
                    "the end does not reach {}: make the member longer",
                    ctx.member_name(*part)
                ));
            }
            shape = left;
            if near_face.is_none() {
                near_face = tool.region.loops[0]
                    .segments
                    .get(tool.nearest)
                    .map(|s| FaceName::side(ctx.uid, s.key.clone()));
            }
        }
        // Something of the old end left: the member ends in the middle of
        // the cut.
        if ctx
            .kernel
            .count_faces(&shape, &old_end)
            .is_ok_and(|n| n > 0)
        {
            return Err(
                "the end does not reach all of the other member: make the member longer".to_owned(),
            );
        }
        if let Some(near) = near_face {
            shape = ctx
                .kernel
                .rename_faces(&shape, "", &[(near, old_end)])
                .map_err(kernel_error)?;
        }
        Ok(FeatureOutput {
            changes: vec![BodyChange::Set(body, shape)],
            ..FeatureOutput::default()
        })
    }
}

/// A coped end's outside unrolled flat (mitcad#7286): `points` round the
/// tube, each its way round from the start of the outline and its height
/// along the tube, from the lowest point of the cut up; `around` the
/// length round the tube.
#[derive(Debug, Clone, PartialEq)]
pub struct Unrolled {
    pub points: Vec<[f64; 2]>,
    pub around: f64,
    /// From the cut's lowest point to its highest.
    pub height: f64,
}

/// A coped end as the lists give it.
#[derive(Debug, Clone, PartialEq)]
pub struct CopeNow {
    pub component: ComponentUid,
    pub feature: FeatureUid,
    pub def: CopeDef,
    /// The components of the members it is cut to.
    pub to: Vec<ComponentUid>,
    /// The gap, mm.
    pub gap: f64,
}

/// How far apart (mm) the unrolled outline's points are.
const UNROLL_STEP: f64 = 0.5;

/// The outside of a coped end unrolled: where each line along the member's
/// surface is cut.
pub fn unrolled<P, R: PlateReader>(
    r: &mut R,
    def: &CopeDef<P>,
    gap: f64,
) -> Result<Unrolled, String> {
    let made = tools(r, def, gap)?;
    let own = member_outline(r, def.member)?;
    let end = r.member_frame(def.member, def.end.frame())?;
    let out = crate::build::z_axis(&end);
    let (points, around) = own.outline.along(UNROLL_STEP);
    let solids: Vec<_> = made
        .iter()
        .map(|t| tool_solid(r.plate_kernel(), FeatureUid(1), t))
        .collect::<Result<_, _>>()?;
    let reach = made.iter().map(|t| t.length).fold(1000.0, f64::max);
    // The lines along the member through the outline's points, by their
    // feet in the end's frame.
    let feet: Vec<V3> = points
        .iter()
        .map(|(_, p)| {
            let at = own.frame.apply_point([p[0], p[1], 0.0]);
            sub(at, scale(out, dot(sub(at, end.translation), out)))
        })
        .collect();
    let mut heights = vec![f64::INFINITY; feet.len()];
    for (k, (tool, solid)) in made.iter().zip(&solids).enumerate() {
        let mut entered = Vec::with_capacity(feet.len());
        for foot in &feet {
            let from = sub(*foot, scale(out, reach));
            let to = add(*foot, scale(out, reach));
            let hits = r
                .plate_kernel()
                .segment_crossings(solid, from, to)
                .map_err(kernel_error)?;
            entered.push(
                hits.into_iter()
                    .find(|(_, enters)| *enters)
                    .map(|(f, _)| 2.0 * reach * f - reach),
            );
        }
        // As the cope itself: one before it that it no longer runs into
        // cuts nothing.
        if k > 0
            && !entered
                .iter()
                .zip(&heights)
                .any(|(e, h)| e.is_some_and(|e| e < *h))
        {
            continue;
        }
        let (point, normal) = tool.plane;
        let slope = dot(out, normal);
        for ((height, enters), foot) in heights.iter_mut().zip(&entered).zip(&feet) {
            if slope > 1e-9 {
                *height = height.min(dot(sub(point, *foot), normal) / slope);
            }
            if let Some(enters) = enters {
                *height = height.min(*enters);
            }
        }
    }
    let low = heights.iter().copied().fold(f64::INFINITY, f64::min);
    let high = heights.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if !low.is_finite() || !high.is_finite() {
        return Err("the coped end cannot be unrolled".to_owned());
    }
    // The way round as seen from outside with the end up: the outline runs
    // counter-clockwise about its frame's z, which may point the other way
    // along the member.
    let turned = dot(crate::build::z_axis(&own.frame), out) < 0.0;
    let mut out: Vec<[f64; 2]> = points
        .iter()
        .zip(&heights)
        .map(|((s, _), h)| [if turned { around - s } else { *s }, h - low])
        .collect();
    if turned {
        // From its start on: the first point is the seam's other side.
        out.reverse();
        if let Some(seam) = out.last().copied() {
            out.pop();
            out.insert(0, [0.0, seam[1]]);
        }
    }
    // Back at the start of the outline.
    if let Some(first) = out.first().copied() {
        out.push([around, first[1]]);
    }
    Ok(Unrolled {
        points: out,
        around,
        height: high - low,
    })
}

impl<K: Kernel> crate::document::Document<K> {
    /// The design's copes, in the timeline's order.
    pub fn copes(&self) -> Vec<CopeNow> {
        self.features()
            .filter_map(|entry| {
                let FeatureDef::Cope(def) = &entry.def else {
                    return None;
                };
                Some(CopeNow {
                    component: entry.component,
                    feature: entry.uid,
                    def: def.clone(),
                    to: def
                        .to
                        .iter()
                        .filter_map(|p| self.feature(*p).map(|e| e.component))
                        .collect(),
                    gap: def
                        .gap
                        .and_then(|id| self.parameters().value(id))
                        .unwrap_or(0.0),
                })
            })
            .collect()
    }

    /// The angle of a coped end between its member and the first it is cut
    /// to, radians.
    pub fn cope_angle(&self, cope: &CopeNow) -> Option<f64> {
        let mut r = super::frame_plate::in_document(self);
        Some(tools(&mut r, &cope.def, cope.gap).ok()?.first()?.angle)
    }

    /// A coped end's outside unrolled flat.
    pub fn unrolled_cope(&self, cope: &CopeNow) -> Result<Unrolled, String> {
        unrolled(
            &mut super::frame_plate::in_document(self),
            &cope.def,
            cope.gap,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_square_boundary_is_told_from_a_slanting_one() {
        let into = Transform::IDENTITY;
        let line = |a: V3, b: V3| Curve3::Line { start: a, end: b };
        let flat = [
            line([0.0, 0.0, 5.0], [10.0, 0.0, 5.0]),
            line([10.0, 0.0, 5.0], [0.0, 10.0, 5.0]),
            line([0.0, 10.0, 5.0], [0.0, 0.0, 5.0]),
        ];
        assert!(square(&flat, &into));
        let slant = [line([0.0, 0.0, 5.0], [10.0, 0.0, 6.0])];
        assert!(!square(&slant, &into));
        assert!(!square(&[], &into));
    }

    #[test]
    fn a_gap_below_zero_is_refused_in_words() {
        assert!(check_gap(0.0).is_ok());
        assert!(check_gap(-1.0).unwrap_err().contains("gap"));
    }

    #[test]
    fn the_middle_of_an_arc_lies_on_it() {
        let p = middle_of(&SegmentGeometry::Arc {
            center: [0.0, 0.0],
            radius: 2.0,
            start_angle: -std::f64::consts::FRAC_PI_2,
            end_angle: std::f64::consts::FRAC_PI_2,
        });
        assert!((p[0] - 2.0).abs() < 1e-12 && p[1].abs() < 1e-12);
    }
}
