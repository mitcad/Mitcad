// SPDX-License-Identifier: MIT
//! Extend (mitcad#3117, GitHub #1057): a straight free edge of a flat panel
//! moved outward in the panel's plane. The strip between the edge and its
//! new place is united with the panel's chart through the sheet's
//! thickness, as a Face joined in the panel's plane is (`join.rs`); a panel
//! of the same plane the strip now meets becomes one material with it (the
//! adapter's `merge_coplanar`, mitcad#2117). The strip's curves are
//! generated curves of the feature: `/0` along the old edge (inside the
//! united panel), `/1` the side at the edge's start, `/2` the new edge, `/3`
//! the side at its end. A curved edge, an edge joined to a bend, a panel
//! that is not flat and a strip that runs into other material of the sheet
//! are refused in words.

use super::*;
use crate::features::SheetExtendDef;
use crate::kernel::KernelError;
use crate::sketch::geometry as g2;

pub(crate) fn extend<K: Kernel>(
    d: &SheetExtendDef<f64>,
    ctx: &mut EvalContext<'_, K>,
) -> Result<FeatureOutput<K::Shape>, String> {
    let (mut state, rules) = read(ctx, d.body)?;
    let panel = d.boundary.panel;
    let domain = SheetDomainRef::Panel(panel);
    let patch = chart(&state, panel)?.clone();
    if plane(&patch).is_err() {
        return Err("only an edge of a flat face of the sheet can be extended".into());
    }
    let edge = boundary(&state, &d.boundary)?.clone();
    if !matches!(edge.curve.geometry, SegmentGeometry::Line { .. }) {
        return Err("only a straight edge can be extended, and this edge is curved".into());
    }
    let joined = state.joins.iter().any(|p| {
        [&p.first, &p.second]
            .iter()
            .any(|s| s.boundary.domain == domain && s.boundary.piece == edge.piece)
    });
    if joined {
        return Err(
            "this edge is where a bend starts; only a free edge of a flat face can be extended"
                .into(),
        );
    }
    let (a, b) = line(&edge)?;
    // Outward: right of the edge's direction (the material is on the left
    // of every loop, `develop::orient`).
    let along = g2::unit(g2::sub(b, a));
    let out = g2::scale([along[1], -along[0]], d.distance);
    let (a2, b2) = (g2::add(a, out), g2::add(b, out));
    // Counter-clockwise: back along the edge, out at its start, along the
    // new edge and back in at its end.
    let mut strip = region(
        ctx.uid,
        0,
        vec![
            SegmentGeometry::Line { start: b, end: a },
            SegmentGeometry::Line { start: a, end: a2 },
            SegmentGeometry::Line { start: a2, end: b2 },
            SegmentGeometry::Line { start: b2, end: b },
        ],
    )?;
    super::develop::orient(&mut strip)?;
    overlap(ctx, d, &rules, &patch, &strip, g2::dist(a, b))?;
    let count = patch.regions.len();
    trim_with_lineage(
        ctx,
        &mut state,
        &[domain],
        SheetTrimOperation::Union,
        &[strip],
        &[Isometry2::IDENTITY],
        Some(domain),
    )?;
    if chart(&state, panel)?.regions.len() > count {
        return Err("the extended strip does not join the face's material".into());
    }
    let state = crate::sheet::rederive::merge_coplanar_panels(ctx, state, domain)?;
    publish(ctx, state, &rules, None)
}

/// Refuses a strip that runs into the sheet's material (its own panel's
/// across a notch or a hole, a wall or a bend in its way): the strip alone,
/// built as the sheet builds its panels, must not overlap the body. Without
/// the kernel's interference query the check is left out.
fn overlap<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    d: &SheetExtendDef<f64>,
    rules: &crate::features::sheet::SheetRulesDef<f64>,
    patch: &SheetPatch,
    strip: &MaterialRegion,
    length: f64,
) -> Result<(), String> {
    let volume = length * d.distance * rules.thickness;
    if runs_into(ctx, d.body, rules, patch, strip, volume)? {
        return Err(
            "the extended edge would run into other material of the sheet; extend it by less, \
             or pick another edge"
                .into(),
        );
    }
    Ok(())
}

/// Whether the region `strip` of `patch`'s chart, built alone as the sheet
/// builds its panels, overlaps the body `body` by more than a millionth of
/// `volume` (the strip's; touching along an edge is no overlap). Without
/// the kernel's interference query, no (also for a double bend's Extend,
/// mitcad#3266).
pub(super) fn runs_into<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: crate::ids::BodyUid,
    rules: &crate::features::sheet::SheetRulesDef<f64>,
    patch: &SheetPatch,
    strip: &MaterialRegion,
    volume: f64,
) -> Result<bool, String> {
    let before = ctx.body(body)?;
    let alone = SheetPatch {
        domain: patch.domain,
        regions: vec![strip.clone()],
        embedding: patch.embedding.clone(),
    };
    let geometry = ctx
        .kernel
        .sheet_shape(
            &SheetShapeSpec {
                thickness: rules.thickness,
                patches: std::slice::from_ref(&alone),
                ports: &[],
                tolerance: TOLERANCE,
            },
            &ctx.uid.to_string(),
        )
        .map_err(|e| e.to_string())?;
    let [solid] = geometry.solids.as_slice() else {
        return Err("the extended strip makes no single piece of material".into());
    };
    // Touching along the edge is no overlap; a millionth of the strip's
    // volume is the kernel's noise.
    match ctx
        .kernel
        .interferences(&[&before, &solid.shape], 1e-6 * volume)
    {
        Ok(found) => Ok(!found.is_empty()),
        Err(KernelError::Unsupported(_)) => Ok(false),
        Err(e) => Err(e.to_string()),
    }
}
