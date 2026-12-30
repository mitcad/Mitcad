// SPDX-License-Identifier: MIT
//! Sheet Cut projected along the sketch's normal (mitcad#6262).
//!
//! The profiles of one sketch on any plane are swept along its normal onto
//! the folded sheet, and what the sweep meets on the chosen surface (the
//! front, the back, or the middle of the thickness) is cut square to the
//! material:
//!
//! - the sheet's solid is built from its charts and the swept profiles are
//!   cut from it by the kernel; what each chart lost on the chosen surface
//!   is read from the faces left there, as an ordinary cut across bends is
//!   ([`super::bends`]): exact edge curves in a panel, the faces' own
//!   parameter curves in a bend, where a hit at the bend angle `phi` has the
//!   developed `u = phi (r + K t)` whatever surface it lies on;
//! - the middle of the thickness is the back of the sheet's front half: the
//!   same charts, half as thick;
//! - the lost regions are cut from the developed charts through the whole
//!   thickness ([`super::bends::cut_lost`]), the bends they reach opened and
//!   folded again. The cut is an ordinary edit of the sheet's domains, no
//!   overlay: Unfold, Refold and the Flat Pattern follow it.
//!
//! Where a wall of the sweep runs along the chosen surface (a profile's edge
//! on the surface of a flange parallel to the direction, or on a bend's
//! outline seen along it), the place it meets the surface is not defined:
//! refused, the face named.

use std::collections::BTreeMap;

use mitcad_vec3::{add_scaled, cross, norm, scale};

use super::super::folded::cut::{straight_profiles, straight_range, straight_tool};
use super::super::folded::develop::{
    chart_coordinates, chart_point, chord, domain_label, region_area,
};
use super::super::folded::{lofted, name_walls, port_ends, publish_pieces, roll, swept};
use super::bends::{cut_lost, cylinder_footprint, difference};
use super::*;
use crate::features::sheet_cut::{SheetCutDef, SheetCutExtent, SheetCutSurface};
use crate::kernel::BooleanOp;
use crate::profile::SketchFrame;
use crate::sketch::geometry::dist;
use crate::topo::RegionKey;

/// A wall of the sweep within this sine (1 degree) of a surface's direction
/// runs along it.
const PARALLEL: f64 = 0.017_452_406;
/// How near (mm) such a wall is to the surface to lie on it.
const NEAR: f64 = 1.0e-3;
/// How near (mm) the projection of a hit's boundary is to the profile's
/// curve it comes from.
const ON_CURVE: f64 = 1.0e-3;
/// Regions smaller than this (mm2) outside the sweep are rounding between a
/// face's curves and its chart's.
const ROUNDING_AREA: f64 = 1.0e-4;
/// Points a curve is sampled at before a place on it is refined.
const SAMPLES: u32 = 64;

const NOT_FLAT: &str = "a projected sheet cut takes a sheet of flat faces and bends, not one with \
     curved faces (a lofted flange, a contour roll, a converted cylinder or cone): choose another \
     Type";
const MISSES: &str = "a profile's projection does not meet the sheet within the cut's extent: \
     change Extent or Flip, or move the sketch";

/// What each chart lost on the chosen surface, in its own coordinates.
type Lost = Vec<(SheetDomainRef, Vec<MaterialRegion>)>;

/// The profiles' sweep: along `direction` (a unit vector) from `start` to
/// `end`, measured from the sketch's plane.
struct Sweep {
    frame: SketchFrame,
    direction: V3,
    start: f64,
    end: f64,
}

impl Sweep {
    /// A model point seen along the direction, in the sketch's coordinates.
    fn seen(&self, x: V3) -> [f64; 2] {
        let d = sub(x, self.frame.origin);
        [dot(d, self.frame.x_axis), dot(d, self.frame.y_axis)]
    }

    /// Whether the sweep of the sketch point `p` runs along the surface of
    /// `patch` that lies `depth` behind its front, where its material is.
    /// (Asked only of points whose wall is parallel to the surface.)
    fn runs_along(
        &self,
        p: [f64; 2],
        patch: &SheetPatch,
        depth: f64,
        thickness: f64,
    ) -> Result<bool, String> {
        let from = self.frame.point(p);
        let at = |along: f64| add_scaled(from, self.direction, along);
        let on_material = |x: V3| -> Result<bool, String> {
            let Some((uv, _)) = chart_coordinates(&patch.embedding, x, thickness) else {
                return Ok(false);
            };
            // A chord on a tangent line itself is empty on one side of it.
            for u in [uv[0], uv[0] + NEAR, uv[0] - NEAR] {
                if chord(&patch.regions, u)?
                    .iter()
                    .any(|v| v[0] - NEAR <= uv[1] && uv[1] <= v[1] + NEAR)
                {
                    return Ok(true);
                }
            }
            Ok(false)
        };
        // Points along the sweep, for a surface it stays beside all the way.
        let beside = |off: &dyn Fn(f64) -> f64| -> Result<bool, String> {
            let steps = 4 * SAMPLES;
            for k in 0..=steps {
                let along = self.start + (self.end - self.start) * f64::from(k) / f64::from(steps);
                if off(along).abs() <= NEAR && on_material(at(along))? {
                    return Ok(true);
                }
            }
            Ok(false)
        };
        match &patch.embedding {
            SheetEmbedding::Plane {
                front_frame,
                front_to_back_sign,
            } => {
                let f = scale(front_frame.normal(), front_to_back_sign.sign());
                beside(&|along| dot(sub(at(along), front_frame.origin), f) - depth)
            }
            SheetEmbedding::Cylinder(c) => {
                let radius = c.inside_radius
                    + if c.inner_is_front {
                        depth
                    } else {
                        thickness - depth
                    };
                let offset = sub(from, c.centre);
                let across = cross(self.direction, c.axis);
                let sine = norm(across);
                if sine < PARALLEL {
                    let radial = add_scaled(offset, c.axis, -dot(offset, c.axis));
                    return beside(&|_| norm(radial) - radius);
                }
                // The sweep's line passes the axis at this distance.
                if (dot(offset, across).abs() / sine - radius).abs() > NEAR {
                    return Ok(false);
                }
                let square = add_scaled(self.direction, c.axis, -dot(self.direction, c.axis));
                let along = -dot(offset, square) / dot(square, square);
                Ok(along >= self.start - NEAR
                    && along <= self.end + NEAR
                    && on_material(at(along))?)
            }
            _ => Ok(false),
        }
    }

    /// Whether a wall of the sweep of `profile` lies along the surface of
    /// `patch` that lies `depth` behind its front: where the two meet is
    /// then not defined.
    fn grazes(
        &self,
        profile: &MaterialRegion,
        patch: &SheetPatch,
        depth: f64,
        thickness: f64,
    ) -> Result<bool, String> {
        // The direction in the sketch a curve runs along where its wall is
        // parallel to the surface; None along a bend's axis, where that is
        // the direction square to the radius.
        let line = match &patch.embedding {
            SheetEmbedding::Plane { front_frame, .. } => {
                let n = front_frame.normal();
                if dot(n, self.direction).abs() >= PARALLEL {
                    return Ok(false);
                }
                cross(self.direction, n)
            }
            SheetEmbedding::Cylinder(c) => c.axis,
            _ => return Ok(false),
        };
        let line = [dot(line, self.frame.x_axis), dot(line, self.frame.y_axis)];
        let length = line[0].hypot(line[1]);
        let line = (length >= PARALLEL).then(|| [line[0] / length, line[1] / length]);
        let axis = match &patch.embedding {
            SheetEmbedding::Cylinder(c) => self.seen(c.centre),
            _ => [0.0; 2],
        };
        for edge in profile.loops.iter().flat_map(|l| &l.edges) {
            let curve = edge.curve.support()?;
            let (first, last) = (
                edge.curve.range.first.min(edge.curve.range.last),
                edge.curve.range.first.max(edge.curve.range.last),
            );
            let step = (last - first) * 1.0e-5;
            // The sine between the curve and that direction.
            let off = |t: f64| {
                let a = curve.point((t - step).max(first));
                let b = curve.point((t + step).min(last));
                let d = [b[0] - a[0], b[1] - a[1]];
                let size = d[0].hypot(d[1]).max(f64::MIN_POSITIVE);
                match line {
                    Some(l) => (d[0] * l[1] - d[1] * l[0]) / size,
                    None => {
                        let p = curve.point(t);
                        let r = [p[0] - axis[0], p[1] - axis[1]];
                        let far = r[0].hypot(r[1]).max(f64::MIN_POSITIVE);
                        (d[0] * r[0] + d[1] * r[1]) / (size * far)
                    }
                }
            };
            let at = |k: u32| first + (last - first) * f64::from(k) / f64::from(SAMPLES);
            for k in 0..=SAMPLES {
                let t = at(k);
                let here = off(t);
                if here.abs() <= PARALLEL
                    && self.runs_along(curve.point(t), patch, depth, thickness)?
                {
                    return Ok(true);
                }
                if k == SAMPLES || (here > 0.0) == (off(at(k + 1)) > 0.0) {
                    continue;
                }
                let (mut a, mut b) = (t, at(k + 1));
                for _ in 0..50 {
                    let middle = (a + b) / 2.0;
                    if (off(middle) > 0.0) == (here > 0.0) {
                        a = middle;
                    } else {
                        b = middle;
                    }
                }
                if off(a).abs() <= PARALLEL
                    && self.runs_along(curve.point(a), patch, depth, thickness)?
                {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}

/// How far the chosen surface lies behind the front.
fn surface_depth(surface: SheetCutSurface, thickness: f64) -> f64 {
    match surface {
        SheetCutSurface::Front => 0.0,
        SheetCutSurface::Middle => thickness / 2.0,
        SheetCutSurface::Back => thickness,
    }
}

/// The charts of one half of the sheet: from its front to the middle of its
/// thickness, or (`behind`) from there to its back. The charts' coordinates
/// stay, so the neutral radius does too.
fn halved(charts: &[SheetPatch], thickness: f64, behind: bool) -> Vec<SheetPatch> {
    let half = thickness / 2.0;
    let mut charts = charts.to_vec();
    for patch in &mut charts {
        match &mut patch.embedding {
            SheetEmbedding::Plane {
                front_frame,
                front_to_back_sign,
            } if behind => {
                let n = front_frame.normal();
                front_frame.origin =
                    add_scaled(front_frame.origin, n, front_to_back_sign.sign() * half);
            }
            SheetEmbedding::Cylinder(c) if behind == c.inner_is_front => c.inside_radius += half,
            _ => {}
        }
    }
    charts
}

/// The sheet, or a half of it, whose front or back is the chosen surface.
struct Side<S> {
    charts: Vec<SheetPatch>,
    thickness: f64,
    back: bool,
    solids: Vec<S>,
}

fn side_of<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    state: &SheetState,
    thickness: f64,
    surface: SheetCutSurface,
    behind: bool,
) -> Result<Side<K::Shape>, String> {
    let (charts, thickness, back) = match surface {
        SheetCutSurface::Front => (state.charts.clone(), thickness, false),
        SheetCutSurface::Back => (state.charts.clone(), thickness, true),
        SheetCutSurface::Middle => (
            halved(&state.charts, thickness, behind),
            thickness / 2.0,
            !behind,
        ),
    };
    let geometry = ctx
        .kernel
        .sheet_shape(
            &SheetShapeSpec {
                thickness,
                patches: &charts,
                ports: &state.joins,
                tolerance: TOLERANCE,
            },
            &ctx.uid.to_string(),
        )
        .map_err(|e| name_walls(ctx, &e.to_string()))?;
    Ok(Side {
        solids: geometry.solids.into_iter().map(|s| s.shape).collect(),
        charts,
        thickness,
        back,
    })
}

/// What each chart of `side` loses on the chosen surface to `tool`.
fn lost_to<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    side: &Side<K::Shape>,
    tool: &K::Shape,
    slot: &mut u32,
) -> Result<Lost, Failure> {
    let targets: Vec<&K::Shape> = side.solids.iter().collect();
    let cut = kernel(ctx.kernel.boolean(BooleanOp::Cut, &targets, tool))?;
    if !cut.touched.iter().any(|t| *t) {
        return Ok(Vec::new());
    }
    let mut pieces = Vec::new();
    for piece in cut.pieces {
        let faces = kernel(ctx.kernel.face_geometries(&piece.shape))?;
        pieces.push((piece.shape, faces));
    }
    let mut lost = Vec::new();
    for patch in &side.charts {
        let mut left = Vec::new();
        for (shape, faces) in &pieces {
            match &patch.embedding {
                SheetEmbedding::Plane {
                    front_frame,
                    front_to_back_sign,
                } => {
                    let f = scale(front_frame.normal(), front_to_back_sign.sign());
                    let frame = if side.back {
                        back_frame(front_frame, f, side.thickness)
                    } else {
                        *front_frame
                    };
                    left.extend(front_outline(
                        ctx,
                        faces,
                        shape,
                        &frame,
                        f,
                        slot,
                        &mut Vec::new(),
                    )?);
                }
                SheetEmbedding::Cylinder(c) => left.extend(cylinder_footprint(
                    ctx,
                    shape,
                    c,
                    side.thickness,
                    side.back,
                    slot,
                )?),
                _ => return Err(NOT_FLAT.into()),
            }
        }
        let regions = if left.is_empty() {
            patch.regions.clone()
        } else {
            difference(ctx, patch.domain, patch.regions.clone(), &left, slot)?
        };
        if !regions.is_empty() {
            lost.push((patch.domain, regions));
        }
    }
    Ok(lost)
}

/// A point well inside a region: the middle of its longest chord near the
/// middle of its width.
fn inner_point(region: &MaterialRegion) -> Result<Option<[f64; 2]>, String> {
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    for edge in region.loops.iter().flat_map(|l| &l.edges) {
        let curve = edge.curve.support()?;
        let (first, last) = (edge.curve.range.first, edge.curve.range.last);
        for k in 0..=16 {
            let u = curve.point(first + (last - first) * f64::from(k) / 16.0)[0];
            low = low.min(u);
            high = high.max(u);
        }
    }
    for part in [0.5, 0.37, 0.71] {
        let u = low + (high - low) * part;
        let longest = chord(std::slice::from_ref(region), u)?
            .into_iter()
            .max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0])));
        if let Some(v) = longest {
            return Ok(Some([u, (v[0] + v[1]) / 2.0]));
        }
    }
    Ok(None)
}

/// The profile whose outline, seen along the sweep, holds the hit `region`
/// of `patch`.
fn profile_of(
    sweep: &Sweep,
    profiles: &[MaterialRegion],
    region: &MaterialRegion,
    patch: &SheetPatch,
    depth: f64,
    thickness: f64,
) -> Result<Option<usize>, String> {
    let Some(uv) = inner_point(region)? else {
        return Ok(None);
    };
    let p = sweep.seen(chart_point(&patch.embedding, uv, depth, thickness));
    for (k, profile) in profiles.iter().enumerate() {
        if chord(std::slice::from_ref(profile), p[0])?
            .iter()
            .any(|v| v[0] <= p[1] && p[1] <= v[1])
        {
            return Ok(Some(k));
        }
    }
    Ok(None)
}

/// How far `p` lies from a bounded curve.
fn off_curve(curve: &BoundedCurve2, p: [f64; 2]) -> Result<f64, String> {
    let support = curve.support()?;
    let (first, last) = (curve.range.first, curve.range.last);
    let step = (last - first) / f64::from(SAMPLES);
    let at = |t: f64| dist(support.point(t), p);
    let nearest = (0..=SAMPLES)
        .map(|k| first + step * f64::from(k))
        .min_by(|a, b| at(*a).total_cmp(&at(*b)))
        .unwrap_or(first);
    let inside = |t: f64| t.clamp(first.min(last), first.max(last));
    let (mut a, mut b) = (inside(nearest - step), inside(nearest + step));
    for _ in 0..60 {
        let (l, r) = (a + (b - a) / 3.0, b - (b - a) / 3.0);
        if at(l) < at(r) {
            b = r;
        } else {
            a = l;
        }
    }
    Ok(at((a + b) / 2.0))
}

/// The curves of a hit named by the sketch curves they are projected from,
/// each piece of one curve by its own number (`pieces` counts them), so
/// that the cut's walls keep their names through edits as those of a cut in
/// the material do. Curves of the chart's own boundary and of the sweep's
/// ends get generated ones.
#[allow(clippy::too_many_arguments)]
fn named_by_profile(
    feature: FeatureUid,
    sweep: &Sweep,
    profile: Option<&MaterialRegion>,
    pieces: &mut BTreeMap<String, u32>,
    mut region: MaterialRegion,
    patch: &SheetPatch,
    (depth, thickness): (f64, f64),
    slot: &mut u32,
) -> Result<MaterialRegion, String> {
    for edge in region.loops.iter_mut().flat_map(|l| &mut l.edges) {
        let range = edge.curve.range;
        let uv = edge.curve.point((range.first + range.last) / 2.0)?;
        let p = sweep.seen(chart_point(&patch.embedding, uv, depth, thickness));
        let mut source: Option<(f64, &SheetCurveId)> = None;
        for own in profile
            .into_iter()
            .flat_map(|r| &r.loops)
            .flat_map(|l| &l.edges)
        {
            let off = off_curve(&own.curve, p)?;
            if off <= ON_CURVE && source.is_none_or(|(least, _)| off < least) {
                source = Some((off, &own.piece.curve));
            }
        }
        edge.piece = match source {
            Some((_, curve)) => {
                let next = pieces.entry(curve.to_string()).or_default();
                *next += 1;
                CurvePieceRef {
                    curve: curve.clone(),
                    piece: *next - 1,
                }
            }
            None => {
                *slot += 1;
                CurvePieceRef {
                    curve: SheetCurveId::Generated {
                        feature,
                        slot: 1_000_000 + *slot,
                    },
                    piece: 0,
                }
            }
        };
    }
    Ok(region)
}

/// The folded bends the hits need open: those they lie in, and those whose
/// seam a hit of the panel beside it ends on.
fn bends_to_open(
    state: &SheetState,
    lost: &[(SheetDomainRef, Vec<MaterialRegion>)],
) -> Result<Vec<BendId>, String> {
    let folded = |domain: SheetDomainRef| match domain {
        SheetDomainRef::Bend(bend) => state
            .charts
            .iter()
            .any(|p| p.domain == domain && matches!(p.embedding, SheetEmbedding::Cylinder(_)))
            .then_some(bend),
        SheetDomainRef::Panel(_) => None,
    };
    let mut open: Vec<BendId> = lost.iter().filter_map(|(d, _)| folded(*d)).collect();
    for port in &state.joins {
        for (own, other) in [(&port.first, &port.second), (&port.second, &port.first)] {
            let Some(bend) = folded(other.boundary.domain).filter(|b| !open.contains(b)) else {
                continue;
            };
            let Some((_, regions)) = lost.iter().find(|(d, _)| *d == own.boundary.domain) else {
                continue;
            };
            let Some((a, b)) = port_ends(state, own) else {
                continue;
            };
            let length = dist(a, b);
            let on_seam = |p: [f64; 2]| dist(a, p) + dist(p, b) - length <= RECOGNITION;
            for edge in regions.iter().flat_map(|r| &r.loops).flat_map(|l| &l.edges) {
                let (p, q) = edge.curve.ends()?;
                if on_seam(p) || on_seam(q) {
                    open.push(bend);
                    break;
                }
            }
        }
    }
    Ok(open)
}

/// Sheet Cut's Type Projected (mitcad#6262; see the module notes).
pub(crate) fn projected_cut<K: Kernel>(
    d: &SheetCutDef<f64>,
    ctx: &mut EvalContext<'_, K>,
) -> Result<FeatureOutput<K::Shape>, String> {
    if lofted::is_lofted(ctx, d.body)
        || roll::is_rolled(ctx, d.body)
        || swept::is_swept(ctx, d.body)
    {
        return Err(NOT_FLAT.into());
    }
    let (state, rules) = read(ctx, d.body)?;
    if !state.charts.iter().all(|p| {
        matches!(
            (p.domain, &p.embedding),
            (_, SheetEmbedding::Plane { .. })
                | (SheetDomainRef::Bend(_), SheetEmbedding::Cylinder(_))
        )
    }) {
        return Err(NOT_FLAT.into());
    }
    let thickness = rules.thickness;
    let surface = d.surface.unwrap_or_default();
    let depth = surface_depth(surface, thickness);
    if let Some(SheetCutExtent::Distance { distance }) = &d.extent
        && (!distance.is_finite() || *distance <= TOLERANCE)
    {
        return Err("a projected sheet cut's distance must be positive".into());
    }
    let (frame, keyed) = straight_profiles(d, ctx)?;
    let direction = frame.normal().map(|v| if d.flip { -v } else { v });
    let current = ctx.body(d.body)?;
    let bounds = ctx
        .kernel
        .bounding_box(&current)
        .map_err(|e| e.to_string())?
        .ok_or("the sheet has no extent")?;
    let (start, end) =
        straight_range(d.extent.as_ref(), Some(&bounds), frame.origin, direction)?.ok_or(MISSES)?;
    let sweep = Sweep {
        frame,
        direction,
        start,
        end,
    };
    let profiles: Vec<MaterialRegion> = keyed
        .iter()
        .map(|(_, region)| MaterialRegion::from_legacy(region))
        .collect::<Result<_, _>>()?;
    for profile in &profiles {
        for patch in &state.charts {
            if sweep.grazes(profile, patch, depth, thickness)? {
                return Err(format!(
                    "an edge of the profile, projected along the sketch's normal, runs along the \
                     surface of {} instead of crossing it, so where it meets the surface is not \
                     defined: move that edge, or choose another surface in Projected Onto",
                    domain_label(patch.domain)
                ));
            }
        }
    }
    let worded = |failure: Failure| match failure {
        Failure::Unsupported => {
            "the geometry kernel cannot project profiles onto a sheet".to_string()
        }
        Failure::Reason(reason) => reason,
    };
    let sweep_of = |ctx: &EvalContext<'_, K>, regions: &[(RegionKey, SheetRegion)]| {
        straight_tool(
            ctx,
            &SheetOverlay {
                feature: ctx.uid,
                kind: SheetOverlayKind::Straight {
                    frame,
                    profiles: regions.to_vec(),
                    direction,
                    start,
                    end,
                },
                removed: 0.0,
            },
        )
    };
    // A sketch in the middle of a panel's thickness starts its sweep on that
    // panel's middle surface: the half behind it is asked too.
    let starts_on: Vec<SheetDomainRef> = state
        .charts
        .iter()
        .filter(|p| match &p.embedding {
            SheetEmbedding::Plane {
                front_frame,
                front_to_back_sign,
            } if surface == SheetCutSurface::Middle => {
                let f = scale(front_frame.normal(), front_to_back_sign.sign());
                dot(f, direction).abs() > 1.0 - 1e-9
                    && (dot(sub(frame.origin, front_frame.origin), f) - depth).abs() <= RECOGNITION
            }
            _ => false,
        })
        .map(|p| p.domain)
        .collect();
    let mut sides = vec![side_of(ctx, &state, thickness, surface, false)?];
    if !starts_on.is_empty() {
        sides.push(side_of(ctx, &state, thickness, surface, true)?);
    }
    let mut slot = 0;
    let hits = |ctx: &EvalContext<'_, K>,
                regions: &[(RegionKey, SheetRegion)],
                slot: &mut u32|
     -> Result<Lost, String> {
        let tool = sweep_of(ctx, regions)?;
        let mut lost = lost_to(ctx, &sides[0], &tool, slot).map_err(worded)?;
        if let Some(behind) = sides.get(1) {
            for (domain, regions) in lost_to(ctx, behind, &tool, slot).map_err(worded)? {
                if starts_on.contains(&domain) && !lost.iter().any(|(d, _)| *d == domain) {
                    lost.push((domain, regions));
                }
            }
        }
        Ok(lost)
    };
    let mut lost: Lost = Vec::new();
    let mut met = vec![false; profiles.len()];
    let mut pieces = BTreeMap::new();
    for (domain, regions) in hits(ctx, &keyed, &mut slot)? {
        let patch = state
            .charts
            .iter()
            .find(|p| p.domain == domain)
            .ok_or("a sheet's face lost its chart")?;
        let mut kept = Vec::new();
        for region in regions {
            let of = profile_of(&sweep, &profiles, &region, patch, depth, thickness)?;
            match of {
                Some(k) => met[k] = true,
                None if region_area(&region)? <= ROUNDING_AREA => continue,
                None => {}
            }
            kept.push(named_by_profile(
                ctx.uid,
                &sweep,
                of.map(|k| &profiles[k]),
                &mut pieces,
                region,
                patch,
                (depth, thickness),
                &mut slot,
            )?);
        }
        if !kept.is_empty() {
            lost.push((domain, kept));
        }
    }
    if lost.is_empty() {
        return Err(MISSES.into());
    }
    // Each profile meets the sheet. One whose hits run together with a
    // neighbour's is asked alone.
    for (k, met) in met.iter().enumerate() {
        if !met && hits(ctx, &keyed[k..=k], &mut slot)?.is_empty() {
            return Err(MISSES.into());
        }
    }
    let open = bends_to_open(&state, &lost)?;
    let next =
        cut_lost(ctx, state, thickness, &open, lost, "the cut", &mut slot).map_err(worded)?;
    publish_pieces(ctx, next, &rules, None)
}

#[cfg(test)]
#[path = "rederive_projected_tests.rs"]
mod tests;
