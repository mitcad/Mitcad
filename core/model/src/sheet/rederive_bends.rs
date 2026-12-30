// SPDX-License-Identifier: MIT
//! Ordinary cuts across bends (mitcad#1628).
//!
//! An ordinary feature (an extrusion, a hole) that only removes material and
//! whose removed region crosses one or more bends is applied to the sheet as
//! `sheet_cut` would apply it:
//!
//! - every chart's footprint is read from the result's faces on the chart's
//!   front surface: a panel's (or an open bend's) plane, a folded bend's
//!   cylinder (the faces' own parameter curves mapped into the bend's
//!   developed coordinates by the kernel, so nothing is sampled);
//! - the material each chart lost there, in its own coordinates, is mapped
//!   into the developed plane of a panel with the bends it touches opened,
//!   and removed from every chart developed into that plane in one trim
//!   whose seams are the registered ports; the bends are then folded again;
//! - in a bend the cut is then through the thickness, normal to the
//!   material, not along the feature's own walls: where the rebuilt sheet
//!   differs from the feature's result (only inside the bends it cut, and
//!   only where the feature cut through the material there), the body
//!   becomes the rebuilt sheet and the feature gets a warning.
//!
//! The walls the cut left are recorded for references by its own names
//! (mitcad#7766, `rederive_bend_walls.rs`).
//!
//! Anything else (material added, a cut in a bend that does not go through
//! the material, a panel's walls not normal to it) is refused with a reason,
//! and the sheet meaning is lost as before.
//!
//! A cut that chooses its walls (mitcad#3088, `sheet_walls`: an Extrude, a
//! Combine, a Hole or a Revolve cut, mitcad#3377): `square` also removes
//! what each flat face and each bend lost on its back surface (each
//! surface's loss must meet the other's: a through-cut; where one holds
//! the other, that one alone), and the rebuilt sheet is the body wherever it
//! differs from the feature's result, flat faces included, without a
//! warning; `cutter` keeps the feature's result and refuses any rebuild
//! that differs from it.

use std::collections::BTreeMap;

use super::super::folded::develop::{chart_coordinates, planar_map, reconfigure, region_area};
use super::super::folded::{cut::developed_cut, mapped_regions};
use super::*;
use crate::kernel::BooleanOp;

/// The sheet `state` of `before` with the cut of `shape` across its bends
/// applied, and the body's shape where it is not the feature's result; None
/// where the change touches no folded bend (the planar adapter decides).
pub(super) fn across_bends<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    state: SheetState,
    rules: &crate::features::sheet::SheetRulesDef<f64>,
    before: &K::Shape,
    shape: &K::Shape,
    walls: Option<SheetWalls>,
) -> Result<Option<Derived<K::Shape>>, Failure> {
    let thickness = rules.thickness;
    let mut slot = 2_000_000;
    // Walls square to the material (mitcad#3088): what each chart lost on
    // its back surface is removed too.
    let square = walls == Some(SheetWalls::Square);
    // The material each folded bend lost on its front surface (and, square,
    // on its back).
    let mut lost: Vec<(SheetDomainRef, Vec<MaterialRegion>)> = Vec::new();
    let mut lost_back: Vec<(SheetDomainRef, Vec<MaterialRegion>)> = Vec::new();
    for patch in &state.charts {
        let SheetEmbedding::Cylinder(c) = &patch.embedding else {
            continue;
        };
        let footprint = match cylinder_footprint(ctx, shape, c, thickness, false, &mut slot) {
            Ok(footprint) => footprint,
            Err(Failure::Unsupported) => return Ok(None),
            Err(other) => return Err(other),
        };
        let base = if state.overlays.is_empty() {
            patch.regions.clone()
        } else {
            cylinder_footprint(ctx, before, c, thickness, false, &mut slot)?
        };
        let regions = difference(ctx, patch.domain, base, &footprint, &mut slot)?;
        if !regions.is_empty() {
            lost.push((patch.domain, regions));
        }
        if square {
            let footprint = cylinder_footprint(ctx, shape, c, thickness, true, &mut slot)?;
            let base = if state.overlays.is_empty() {
                patch.regions.clone()
            } else {
                cylinder_footprint(ctx, before, c, thickness, true, &mut slot)?
            };
            let back = difference(ctx, patch.domain, base, &footprint, &mut slot)?;
            if !back.is_empty() {
                lost_back.push((patch.domain, back));
            }
        }
    }
    if lost.is_empty() && lost_back.is_empty() {
        return Ok(None);
    }
    let name = ctx.feature_name(ctx.uid);
    // It only removes material.
    let volume = |ctx: &EvalContext<'_, K>, s: &K::Shape| -> Result<f64, Failure> {
        Ok(kernel(ctx.kernel.mass_properties(s))?.volume)
    };
    let least = 1e-9 * volume(ctx, before)?.abs().max(1.0);
    let added = kernel(ctx.kernel.boolean(BooleanOp::Cut, &[shape], before))?;
    for piece in &added.pieces {
        if volume(ctx, &piece.shape)? > least {
            return Err("it adds material where it crosses a bend".into());
        }
    }
    // In a bend it cuts through the material: what it removed on the front
    // surface it also removed on the back.
    let mut touched: Vec<BendId> = Vec::new();
    for (d, _) in lost.iter().chain(&lost_back) {
        if let SheetDomainRef::Bend(b) = d
            && !touched.contains(b)
        {
            touched.push(*b);
        }
    }
    if square {
        // Square (mitcad#3088): each surface's loss meets the other's (a
        // through-cut), and what either lost goes, in a bend as on a flat
        // face (mitcad#3377): a cutter square to the face beside a bend
        // takes more of the bend's inner surface than of its outer one, and
        // the front's loss alone left a sliver of the back inside the
        // cutter. (Both surfaces' footprints are in the bend's developed
        // coordinates, the angle times the neutral radius, so one point of
        // the chart is one radial line through the thickness.)
        let mut squared = Vec::new();
        for bend in &touched {
            let domain = SheetDomainRef::Bend(*bend);
            let of = |list: &[(SheetDomainRef, Vec<MaterialRegion>)]| -> Vec<MaterialRegion> {
                list.iter()
                    .filter(|(d, _)| *d == domain)
                    .flat_map(|(_, r)| r.iter().cloned())
                    .collect()
            };
            let (front, back) = (of(lost.as_slice()), of(lost_back.as_slice()));
            super::through_both(ctx, domain, &front, &back, &mut slot)?;
            squared.push((
                domain,
                super::square_loss(ctx, domain, front, back, &mut slot)?,
            ));
        }
        // Only bends are in the lists so far.
        lost = squared;
        lost_back.clear();
    }
    for (domain, front) in lost.iter().filter(|_| !square) {
        let patch = state
            .charts
            .iter()
            .find(|p| p.domain == *domain)
            .ok_or("a bend lost its chart")?;
        let SheetEmbedding::Cylinder(c) = &patch.embedding else {
            continue;
        };
        let footprint = cylinder_footprint(ctx, shape, c, thickness, true, &mut slot)?;
        let base = if state.overlays.is_empty() {
            patch.regions.clone()
        } else {
            cylinder_footprint(ctx, before, c, thickness, true, &mut slot)?
        };
        let back = difference(ctx, *domain, base, &footprint, &mut slot)?;
        for region in front {
            let common = kernel(ctx.kernel.sheet_trim_domain(&SheetTrimSpec {
                operation: SheetTrimOperation::Intersection,
                domains: &[TrimDomain {
                    domain: *domain,
                    regions: vec![region.clone()],
                    to_operation: Isometry2::IDENTITY,
                }],
                tools: &back,
                seams: &[],
                tolerance: TOLERANCE,
            }))?;
            let mut area = 0.0;
            for r in settled_regions(ctx.uid, &mut slot, &common.domains[0].regions)? {
                area += region_area(&r)?;
            }
            if area <= MINIMUM_AREA {
                return Err(super::super::folded::name_walls(
                    ctx,
                    &format!(
                        "it does not cut through the material in {}",
                        super::super::folded::develop::domain_label(*domain)
                    ),
                )
                .into());
            }
        }
    }
    // The material the planar charts lost on their front surfaces.
    let faces = kernel(ctx.kernel.face_geometries(shape))?;
    let before_faces = if state.overlays.is_empty() {
        Vec::new()
    } else {
        kernel(ctx.kernel.face_geometries(before))?
    };
    for patch in &state.charts {
        let SheetEmbedding::Plane {
            front_frame,
            front_to_back_sign,
        } = &patch.embedding
        else {
            continue;
        };
        let f = front_frame.normal().map(|v| v * front_to_back_sign.sign());
        let footprint = front_outline(
            ctx,
            &faces,
            shape,
            front_frame,
            f,
            &mut slot,
            &mut Vec::new(),
        )?;
        let base = if state.overlays.is_empty() {
            patch.regions.clone()
        } else {
            front_outline(
                ctx,
                &before_faces,
                before,
                front_frame,
                f,
                &mut slot,
                &mut Vec::new(),
            )?
        };
        let mut regions = difference(ctx, patch.domain, base, &footprint, &mut slot)?;
        if square && state.overlays.is_empty() {
            // Square (mitcad#3088): what the back surface lost goes too.
            let back = super::back_frame(front_frame, f, thickness);
            let back_footprint =
                front_outline(ctx, &faces, shape, &back, f, &mut slot, &mut Vec::new())?;
            let back_regions = difference(
                ctx,
                patch.domain,
                patch.regions.clone(),
                &back_footprint,
                &mut slot,
            )?;
            super::through_both(ctx, patch.domain, &regions, &back_regions, &mut slot)?;
            regions = super::square_loss(ctx, patch.domain, regions, back_regions, &mut slot)?;
        }
        if !regions.is_empty() {
            lost.push((patch.domain, regions));
        }
    }
    // The touched bends as they are folded, where the rebuilt sheet may
    // differ from the result.
    let folded: Vec<SheetEmbedding> = state
        .charts
        .iter()
        .filter(|p| matches!(p.domain, SheetDomainRef::Bend(b) if touched.contains(&b)))
        .map(|p| p.embedding.clone())
        .collect();
    let mut state = cut_lost(
        ctx,
        state,
        thickness,
        &touched,
        lost,
        &format!("{name}'s cut"),
        &mut slot,
    )?;
    // The rebuilt sheet, and how it differs from the feature's result.
    let geometry = kernel(ctx.kernel.sheet_shape(
        &SheetShapeSpec {
            thickness,
            patches: &state.charts,
            ports: &state.joins,
            tolerance: TOLERANCE,
        },
        &ctx.uid.to_string(),
    ))?;
    let [solid] = geometry.solids.as_slice() else {
        return Err(format!(
            "its re-derived material makes {} solids",
            geometry.solids.len()
        )
        .into());
    };
    let rebuilt = super::super::folded::cut::with_overlays(ctx, &state, solid.shape.clone())?;
    let a = kernel(ctx.kernel.mass_properties(&rebuilt))?;
    let b = kernel(ctx.kernel.mass_properties(shape))?;
    let size = b.volume.abs().cbrt().max(1.0);
    let off = |x: f64, y: f64, scale: f64| (x - y).abs() > 1e-6 * scale.max(1.0);
    let same = !(off(a.volume, b.volume, b.volume.abs())
        || off(a.area, b.area, b.area.abs())
        || (0..3).any(|i| off(a.center[i], b.center[i], size)));
    super::bend_walls::keep_walls(ctx, shape, &mut state, thickness, same);
    let mut derived = Derived {
        state: finished(state, rules)?,
        shape: None,
        warning: None,
    };
    if same {
        return Ok(Some(derived));
    }
    match walls {
        // Square to the material everywhere (mitcad#3088): the rebuilt
        // sheet is the body, as the person chose (no warning); it only
        // removes material (checked above).
        Some(SheetWalls::Square) => {
            derived.shape = Some(rebuilt);
            return Ok(Some(derived));
        }
        // The cutter's own walls: kept, and no sheet where they are not
        // square to the material.
        Some(SheetWalls::Cutter) => return Err(super::CUTTER_WALLS.into()),
        None => {}
    }
    // Where they differ: only inside the bends it cut.
    for (from, less) in [(shape, &rebuilt), (&rebuilt, shape)] {
        let difference = kernel(ctx.kernel.boolean(BooleanOp::Cut, &[from], less))?;
        for piece in &difference.pieces {
            let mass = kernel(ctx.kernel.mass_properties(&piece.shape))?;
            if mass.volume <= least {
                continue;
            }
            let inside = folded.iter().any(|c| {
                chart_coordinates(c, mass.center, thickness)
                    .is_some_and(|(_, depth)| (-TOLERANCE..=thickness + TOLERANCE).contains(&depth))
            });
            if !inside {
                return Err(format!(
                    "the result is not the sheet's material changed through its thickness ({:.6} \
                     mm3 differ outside the bends it crosses): material added, a bend changed or \
                     walls not normal to the material",
                    mass.volume
                )
                .into());
            }
        }
    }
    derived.shape = Some(rebuilt);
    derived.warning = Some(format!(
        "{name} cuts across a bend: cut normal to the sheet there, as Sheet Cut does"
    ));
    Ok(Some(derived))
}

/// The material `lost` of each chart (regions in its own coordinates) cut
/// from the sheet through its thickness, the folded bends `touched` opened
/// for it and folded again. `what` names the cut in refusals.
pub(super) fn cut_lost<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    mut state: SheetState,
    thickness: f64,
    touched: &[BendId],
    lost: Vec<(SheetDomainRef, Vec<MaterialRegion>)>,
    what: &str,
    slot: &mut u32,
) -> Result<SheetState, Failure> {
    // Each group of charts that develops into one plane with the touched
    // bends open is cut in one operation, as `sheet_cut` cuts.
    let mut remaining = lost;
    while !remaining.is_empty() {
        let stationary = stationary_panel(&state, &remaining)
            .ok_or("the material it removed is on no panel's side of a bend")?;
        let open: Vec<BendId> = touched
            .iter()
            .copied()
            .filter(|b| state.bends.iter().any(|r| r.id == *b))
            .collect();
        let mut work = state.clone();
        let targets: BTreeMap<BendId, bool> = open.iter().map(|b| (*b, true)).collect();
        reconfigure(&mut work, thickness, stationary, &targets)?;
        let fixed = work
            .charts
            .iter()
            .find(|p| p.domain == SheetDomainRef::Panel(stationary))
            .ok_or("the stationary panel has no chart")?
            .embedding
            .clone();
        let mut tools = Vec::new();
        let mut rest = Vec::new();
        for (domain, regions) in remaining {
            let map = work
                .charts
                .iter()
                .find(|p| p.domain == domain)
                .and_then(|p| planar_map(&p.embedding, &fixed).ok());
            match map {
                Some(map) => tools.extend(mapped_regions(&regions, map)),
                None => rest.push((domain, regions)),
            }
        }
        if tools.is_empty() {
            return Err("the material it removed does not develop into one plane".into());
        }
        let tools = merged(ctx, SheetDomainRef::Panel(stationary), tools, slot)?;
        let outcome = developed_cut(ctx, &state, thickness, stationary, &open, &tools, what)?;
        state = outcome.state;
        remaining = rest;
    }
    Ok(state)
}

/// Material regions smaller than this (mm2) are rounding, not material.
const MINIMUM_AREA: f64 = 1e-9;

/// A panel to hold while the touched bends open: the first panel that lost
/// material, else a panel joined to the first bend that did.
fn stationary_panel(
    state: &SheetState,
    remaining: &[(SheetDomainRef, Vec<MaterialRegion>)],
) -> Option<PanelId> {
    if let Some(panel) = remaining.iter().find_map(|(d, _)| match d {
        SheetDomainRef::Panel(p) => Some(*p),
        SheetDomainRef::Bend(_) => None,
    }) {
        return Some(panel);
    }
    let (first, _) = remaining.first()?;
    state.joins.iter().find_map(|port| {
        for (own, other) in [(&port.first, &port.second), (&port.second, &port.first)] {
            if own.boundary.domain == *first
                && let SheetDomainRef::Panel(p) = other.boundary.domain
            {
                return Some(p);
            }
        }
        None
    })
}

/// The faces of `shape` on a folded bend's front (or back) cylinder, as
/// material regions in the bend's chart.
pub(super) fn cylinder_footprint<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    shape: &K::Shape,
    c: &CylinderEmbedding,
    thickness: f64,
    back: bool,
    slot: &mut u32,
) -> Result<Vec<MaterialRegion>, Failure> {
    let radius = c.inside_radius
        + if back == c.inner_is_front {
            thickness
        } else {
            0.0
        };
    let mut out = Vec::new();
    for face in kernel(
        ctx.kernel
            .sheet_cylinder_footprint(shape, c, radius, RECOGNITION),
    )? {
        let curves = face.into_iter().map(|e| e.geometry).collect();
        out.extend(regions(ctx.uid, slot, curves)?);
    }
    Ok(out)
}

/// `base` less `footprint` in one chart's coordinates, without slivers of
/// rounding.
pub(super) fn difference<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    domain: SheetDomainRef,
    base: Vec<MaterialRegion>,
    footprint: &[MaterialRegion],
    slot: &mut u32,
) -> Result<Vec<MaterialRegion>, Failure> {
    let result = kernel(ctx.kernel.sheet_trim_domain(&SheetTrimSpec {
        operation: SheetTrimOperation::Difference,
        domains: &[TrimDomain {
            domain,
            regions: base,
            to_operation: Isometry2::IDENTITY,
        }],
        tools: footprint,
        seams: &[],
        tolerance: TOLERANCE,
    }))?;
    let mut out = Vec::new();
    for domain in result.domains {
        for region in settled_regions(ctx.uid, slot, &domain.regions)? {
            if region_area(&region)? > MINIMUM_AREA {
                out.push(region);
            }
        }
    }
    Ok(out)
}

/// The lost regions of several charts as one set of tools: regions that
/// meet at a seam become one region crossing it, as a Sheet Cut profile
/// does.
pub(super) fn merged<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    domain: SheetDomainRef,
    tools: Vec<MaterialRegion>,
    slot: &mut u32,
) -> Result<Vec<MaterialRegion>, Failure> {
    let Some((first, others)) = tools.split_first() else {
        return Ok(tools);
    };
    if others.is_empty() {
        return Ok(tools);
    }
    let result = kernel(ctx.kernel.sheet_trim_domain(&SheetTrimSpec {
        operation: SheetTrimOperation::Union,
        domains: &[TrimDomain {
            domain,
            regions: vec![first.clone()],
            to_operation: Isometry2::IDENTITY,
        }],
        tools: others,
        seams: &[],
        tolerance: TOLERANCE,
    }))?;
    let mut out = Vec::new();
    for domain in result.domains {
        for r in &domain.regions {
            let mut loops = Vec::new();
            for l in &r.loops {
                let mut edges = Vec::new();
                for e in &l.edges {
                    let piece = e
                        .lineage
                        .iter()
                        .map(|s| match &s.source {
                            TrimSource::Domain { boundary } => boundary.piece.clone(),
                            TrimSource::Tool { piece } => piece.clone(),
                        })
                        .next()
                        .unwrap_or_else(|| {
                            *slot += 1;
                            CurvePieceRef {
                                curve: SheetCurveId::Generated {
                                    feature: ctx.uid,
                                    slot: *slot,
                                },
                                piece: 0,
                            }
                        });
                    edges.push(MaterialEdge {
                        piece,
                        curve: e.curve.clone(),
                    });
                }
                loops.push(MaterialLoop { edges });
            }
            let mut region = MaterialRegion { loops };
            super::super::folded::develop::orient(&mut region)?;
            out.push(region);
        }
    }
    Ok(out)
}

/// The holes and pockets inside the folded bends of a converted sheet
/// (mitcad#3886), cut through it: [`holes_in_bends`].
pub(crate) struct BendHoles {
    /// The sheet with each hole cut through the thickness, normal to the
    /// material.
    pub state: SheetState,
    /// Per bend the area (mm²) the holes take from its front and its back
    /// cylinder, as the body's faces there have them.
    pub areas: Vec<(BendId, [f64; 2])>,
    /// The material (mm³) the cuts through the thickness take: their
    /// developed areas through the bends' walls.
    pub volume: f64,
}

/// The loops of the faces of `shape` on the cylinder of `radius` about the
/// folded bend `patch` (its chart `c`) that lie inside the bend's material,
/// clear of its edges: the holes and pockets inside it (mitcad#3886), each
/// a region of its own in the bend's chart. Only those loops need to close:
/// a face's outline along the bend's edges (which may be stored as
/// approximated curves whose ends meet only within their tolerance) holds
/// no hole and is left out.
fn hole_loops<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    shape: &K::Shape,
    patch: &SheetPatch,
    c: &CylinderEmbedding,
    radius: f64,
    slot: &mut u32,
) -> Result<Vec<MaterialRegion>, Failure> {
    use crate::sketch::geometry::dist;
    let mut out = Vec::new();
    for face in kernel(
        ctx.kernel
            .sheet_cylinder_footprint(shape, c, radius, RECOGNITION),
    )? {
        let mut edges = Vec::new();
        for e in face {
            let bounded = BoundedCurve2::from_geometry(e.geometry.clone())?;
            let ends = bounded.ends()?;
            edges.push((e.geometry, bounded, ends));
        }
        // Chain the edges by their ends (closed curves are loops of their
        // own), as `regions` does; a chain that does not close is no hole.
        let mut used = vec![false; edges.len()];
        for first in 0..edges.len() {
            if used[first] {
                continue;
            }
            used[first] = true;
            let (start, mut end) = edges[first].2;
            let mut chain = vec![first];
            let mut closed = true;
            while dist(start, end) > RECOGNITION {
                let next = (0..edges.len()).find(|&k| {
                    !used[k]
                        && (dist(edges[k].2.0, end) <= RECOGNITION
                            || dist(edges[k].2.1, end) <= RECOGNITION)
                });
                let Some(k) = next else {
                    closed = false;
                    break;
                };
                used[k] = true;
                end = if dist(edges[k].2.0, end) <= RECOGNITION {
                    edges[k].2.1
                } else {
                    edges[k].2.0
                };
                chain.push(k);
            }
            if !closed {
                continue;
            }
            // Inside the bend's material and clear of its edges: every
            // point of the loop strictly within a chord of the chart.
            let mut inside = true;
            'points: for &k in &chain {
                let curve = &edges[k].1;
                let (t0, t1) = (curve.range.first, curve.range.last);
                for i in 0..=16 {
                    let p = curve.point(t0 + (t1 - t0) * f64::from(i) / 16.0)?;
                    let clear = super::super::folded::develop::chord(&patch.regions, p[0])?
                        .iter()
                        .any(|v| v[0] + TOLERANCE < p[1] && p[1] < v[1] - TOLERANCE);
                    if !clear {
                        inside = false;
                        break 'points;
                    }
                }
            }
            if !inside {
                continue;
            }
            let mut segments = Vec::new();
            for &k in &chain {
                segments.push(SheetSegment {
                    id: SheetCurveId::Generated {
                        feature: ctx.uid,
                        slot: *slot,
                    },
                    geometry: edges[k].0.clone(),
                });
                *slot += 1;
            }
            let mut region = MaterialRegion::from_legacy(&SheetRegion {
                loops: vec![SheetLoop { segments }],
            })?;
            super::super::folded::develop::orient(&mut region)?;
            out.push(region);
        }
    }
    Ok(out)
}

/// Holes and pockets inside a converted sheet's folded bends (mitcad#3886):
/// the closed loops of the faces of the body `shape` on each bend's front
/// and back cylinders that lie inside the bend (a hole drilled into the
/// bend, through it or blind; a loop that reaches the bend's edges is no
/// hole of it and stays out, [`hole_loops`]), in
/// the bend's developed coordinates (the angle times the neutral radius, so
/// one point of the chart is one radial line through the thickness), are
/// cut through the sheet as an ordinary cut across a bend is with its walls
/// square to the material (what either surface lost goes, through the whole
/// thickness), each bend opened beside a panel it joins. None where no bend
/// has a hole, or where the kernel cannot read the faces.
pub(crate) fn holes_in_bends<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    state: &SheetState,
    thickness: f64,
    shape: &K::Shape,
) -> Result<Option<BendHoles>, String> {
    let reason = |f: Failure| match f {
        Failure::Unsupported => "the geometry kernel cannot read the body's faces".to_string(),
        Failure::Reason(reason) => reason,
    };
    // Curves of their own, apart from the conversion's outlines and cuts.
    let mut slot = 3_000_000;
    let mut holed: Vec<(SheetDomainRef, Vec<MaterialRegion>)> = Vec::new();
    let mut areas = Vec::new();
    let mut volume = 0.0;
    for patch in &state.charts {
        let (SheetDomainRef::Bend(bend), SheetEmbedding::Cylinder(c)) =
            (patch.domain, &patch.embedding)
        else {
            continue;
        };
        let mut tools = Vec::new();
        let mut taken = [0.0; 2];
        for (k, back) in [false, true].into_iter().enumerate() {
            let radius = c.inside_radius
                + if back == c.inner_is_front {
                    thickness
                } else {
                    0.0
                };
            let holes = match hole_loops(ctx, shape, patch, c, radius, &mut slot) {
                Ok(holes) => holes,
                Err(Failure::Unsupported) => return Ok(None),
                Err(other) => return Err(reason(other)),
            };
            for tool in holes {
                let area = region_area(&tool)?;
                if area <= super::SQUARE_MINIMUM_AREA {
                    continue;
                }
                taken[k] += area * radius / c.neutral_radius;
                tools.push(tool);
            }
        }
        if tools.is_empty() {
            continue;
        }
        // A hole through the bend has a loop on each surface: one opening.
        let tools = merged(ctx, patch.domain, tools, &mut slot).map_err(reason)?;
        let mut developed = 0.0;
        for tool in &tools {
            developed += region_area(tool)?;
        }
        // The wall between the two cylinders over the developed area.
        volume += developed * thickness * (c.inside_radius + thickness / 2.0) / c.neutral_radius;
        areas.push((bend, taken));
        holed.push((patch.domain, tools));
    }
    if holed.is_empty() {
        return Ok(None);
    }
    let mut state = state.clone();
    for (domain, regions) in holed {
        let SheetDomainRef::Bend(bend) = domain else {
            continue;
        };
        let stationary = stationary_panel(&state, &[(domain, Vec::new())])
            .ok_or("a bend with a hole joins no panel")?;
        let mut work = state.clone();
        let targets: BTreeMap<BendId, bool> = [(bend, true)].into_iter().collect();
        reconfigure(&mut work, thickness, stationary, &targets)?;
        let embedding = |d: SheetDomainRef| {
            work.charts
                .iter()
                .find(|p| p.domain == d)
                .map(|p| p.embedding.clone())
        };
        let (Some(opened), Some(fixed)) = (
            embedding(domain),
            embedding(SheetDomainRef::Panel(stationary)),
        ) else {
            return Err("a bend with a hole has no chart".into());
        };
        let map = planar_map(&opened, &fixed)?;
        let tools = mapped_regions(&regions, map);
        let outcome = developed_cut(
            ctx,
            &state,
            thickness,
            stationary,
            &[bend],
            &tools,
            "the hole in a bend",
        )?;
        if !outcome.used_tools {
            return Err("a hole in a bend does not reach the bend's material".into());
        }
        state = outcome.state;
    }
    Ok(Some(BendHoles {
        state,
        areas,
        volume,
    }))
}
