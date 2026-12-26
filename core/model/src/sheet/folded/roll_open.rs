// SPDX-License-Identifier: MIT
//! Unfold and Refold of chosen arcs of a Contour Roll (mitcad#5722).
//!
//! A roll's arcs are no bends of its sheet: its one chart is the rolled
//! blank ([`RolledEmbedding`]), whose section arcs and path arcs (about an
//! axis: its turn) are numbered as the Flat Pattern numbers the roll's
//! bends ([`RolledEmbedding::arcs`], ids `{feature: <roll>, slot: k}`). An
//! Unfold with Bends of the roll records the chosen slots in the chart
//! ([`RolledEmbedding::opened`]) and in the sheet's opened bends (by the
//! Unfold, the roll's panel fixed), and the body is built again from the
//! chart as it lies ([`super::roll::rolled_body`]): the roll's start stays
//! where it is, and what lies past an opened arc moves rigidly with it.
//! With a point of the fixed face (`stationary_at`, mitcad#6200) the region
//! of the roll that holds the point stays instead ([`held`]) and the rest,
//! the roll's start too, moves with the opened arcs.
//! The chart's material does not change, so the Flat Pattern stays the
//! same. A Refold of that Unfold rolls the chosen arcs (none chosen: all
//! it opened and still holds open) back the same way; with no arc left
//! open, the body is the roll's own again.
//!
//! The section revolved or swept again carries no cut: the cuts of a roll
//! whose blank was cut (mitcad#5356) are carried onto the new body from
//! the roll as it lay, and for a Refold from the roll as it was before the
//! Unfold ([`super::roll_cuts`], mitcad#5728).

use super::roll_cuts::{Lying, carried, frame_motion};
use super::*;
use crate::features::sheet_unfold::{SheetRefoldDef, SheetUnfoldDef};

/// The roll's panel and its rolled chart.
fn roll_chart(state: &SheetState) -> Result<(PanelId, RolledEmbedding), String> {
    let panel = super::roll::rolled_panel(state).ok_or("the sheet is not a contour roll's")?;
    let domain = SheetDomainRef::Panel(panel);
    match state.charts.iter().find(|p| p.domain == domain) {
        Some(SheetPatch {
            embedding: SheetEmbedding::Rolled(r),
            ..
        }) => Ok((panel, r.clone())),
        _ => Err("the sheet is not a contour roll's".into()),
    }
}

/// The roll `new`, which has other arcs open than the roll `now` it is made
/// from, moved so that the region of the blank that holds the chart point
/// `at` (a piece of the section along a run of the path) lies where `now`
/// has it (mitcad#6200); without a point the roll's start stays, as `new`
/// lays it. The region is held where it starts: one that keeps its shape
/// stays whole; an arc opened or rolled back itself, and a region whose
/// radius the arcs change, stays along the line it starts from, wherever
/// on it the point lies.
pub(super) fn held(
    now: &RolledEmbedding,
    new: RolledEmbedding,
    at: Option<[f64; 2]>,
) -> Result<RolledEmbedding, String> {
    let Some(at) = at else {
        return Ok(new);
    };
    let motion = new
        .region_start(at)
        .and_then(|start| frame_motion(&new, now, start))
        .ok_or("the sheet is not a contour roll's")?;
    Ok(if motion.is_identity() {
        new
    } else {
        new.transformed(&motion)
    })
}

/// The roll `new` at the very place of `before`, the roll before the Unfold
/// a Refold closes, when it lies there but for the rounding of moving it
/// there and back (mitcad#6200): with the same arcs open it is then the
/// same roll, bit for bit.
fn settled(new: RolledEmbedding, before: &RolledEmbedding) -> RolledEmbedding {
    const SAME: f64 = 1e-9;
    let size = 1.0 + before.centre.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
    let near = |a: [f64; 3], b: [f64; 3], size: f64| mitcad_vec3::distance(a, b) <= SAME * size;
    let there = new.opened == before.opened
        && near(new.centre, before.centre, size)
        && near(new.axis, before.axis, 1.0)
        && near(new.radial_start, before.radial_start, 1.0)
        && near(new.angular_direction, before.angular_direction, 1.0);
    if !there {
        return new;
    }
    RolledEmbedding {
        centre: before.centre,
        axis: before.axis,
        radial_start: before.radial_start,
        angular_direction: before.angular_direction,
        ..new
    }
}

/// A roll as it was: its chart, the chart's material and its body.
type Before<S> = (RolledEmbedding, Vec<MaterialRegion>, S);

/// The sheet of `body` as the last feature before `before` that set it
/// left it, if one did; the read covers that feature's result.
pub(super) fn sheet_before<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    before: FeatureUid,
    body: BodyUid,
) -> Option<SheetState> {
    let history = ctx.env.history;
    let at = history.iter().position(|r| r.uid == before)?;
    let result = history[..at].iter().rev().find(|r| {
        r.status.is_ok()
            && r.output
                .as_ref()
                .is_some_and(|o| matches!(o.sheets.get(&body), Some(SheetChange::Set(_))))
    })?;
    let output = result.output.as_ref()?;
    ctx.reads.push(crate::recompute::Read::Output(
        result.uid,
        Some(output.version),
    ));
    match output.sheets.get(&body)? {
        SheetChange::Set(state) => Some(state.clone()),
        _ => None,
    }
}

/// The roll's panel `panel` of `body` as it was just before the Unfold
/// `unfold` (mitcad#5728): its chart, material and body; none where that
/// is not there any more.
fn before_unfold<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    unfold: FeatureUid,
    body: BodyUid,
    panel: PanelId,
) -> Option<Before<K::Shape>> {
    let state = sheet_before(ctx, unfold, body)?;
    let domain = SheetDomainRef::Panel(panel);
    let patch = state.charts.iter().find(|p| p.domain == domain)?;
    let SheetEmbedding::Rolled(r) = &patch.embedding else {
        return None;
    };
    let shape = ctx.body_before(unfold, body)?;
    Some((r.clone(), patch.regions.clone(), shape))
}

/// The sheet of `body` with the roll's chart `r` laid as `new` and its
/// body as that lies, the cuts of the chart's material carried onto it
/// (mitcad#5728; for a Refold also from the roll `earlier` as it was
/// before the Unfold).
#[allow(clippy::too_many_arguments)]
fn rolled<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    mut state: SheetState,
    rules: &SheetRulesDef<f64>,
    body: BodyUid,
    panel: PanelId,
    r: &RolledEmbedding,
    new: RolledEmbedding,
    earlier: Option<Before<K::Shape>>,
) -> Result<FeatureOutput<K::Shape>, String> {
    let domain = SheetDomainRef::Panel(panel);
    let regions = state
        .charts
        .iter()
        .find(|p| p.domain == domain)
        .ok_or("the sheet is not a contour roll's")?
        .regions
        .clone();
    let current = ctx.body(body)?;
    let now = Lying {
        chart: r,
        regions: &regions,
        body: &current,
    };
    let before = earlier.as_ref().map(|(chart, regions, body)| Lying {
        chart,
        regions,
        body,
    });
    let shape = carried(
        ctx.kernel,
        ctx.uid,
        panel.feature,
        rules.thickness,
        &regions,
        &now,
        before.as_ref(),
        &new,
    )?;
    let patch = state
        .charts
        .iter_mut()
        .find(|p| p.domain == domain)
        .ok_or("the sheet is not a contour roll's")?;
    patch.embedding = SheetEmbedding::Rolled(new);
    let mut output = FeatureOutput::default();
    super::finish(&mut output, state, rules, shape)?;
    Ok(output)
}

/// The Unfold `d` of chosen arcs of a Contour Roll of its own (`state`, as
/// [`super::read_rolled`] reads it): each of `d.bends` an arc of the roll
/// not open yet, laid straight at its developed length, the region of
/// `d.stationary_at` (none: the roll's start) in place.
pub(crate) fn open<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    mut state: SheetState,
    rules: &SheetRulesDef<f64>,
    d: &SheetUnfoldDef,
) -> Result<FeatureOutput<K::Shape>, String> {
    let (panel, r) = roll_chart(&state)?;
    if d.stationary != panel {
        return Err(
            "the fixed face is not a face of the contour roll whose arcs are opened".into(),
        );
    }
    let count = r.arcs().len();
    let mut opened = r.opened.clone();
    let mut chosen: Vec<BendId> = Vec::new();
    for bend in &d.bends {
        if bend.feature != panel.feature || bend.slot as usize >= count {
            return Err(
                "a chosen bend is not an arc of this contour roll: pick a face of an arc of its \
                 section, or a face where the roll turns"
                    .into(),
            );
        }
        if chosen.contains(bend) {
            continue;
        }
        if opened.contains(&bend.slot) {
            return Err(
                "an arc of the contour roll chosen is open already: leave it out, or refold it \
                 first"
                    .into(),
            );
        }
        opened.push(bend.slot);
        chosen.push(*bend);
    }
    opened.sort_unstable();
    state.opened.extend(chosen.iter().map(|bend| OpenedBend {
        bend: *bend,
        by: ctx.uid,
        stationary: Some(panel),
        stationary_at: d.stationary_at,
    }));
    let new = RolledEmbedding {
        opened,
        ..r.clone()
    };
    let new = held(&r, new, d.stationary_at)?;
    rolled(ctx, state, rules, d.body, panel, &r, new, None)
}

/// The Refold `d` of arcs of a Contour Roll of its own (`state`, as
/// [`super::read_rolled`] reads it) that the Unfold `d.unfold` opened: the
/// chosen ones (none: all it holds open) rolled again, the region the
/// Unfold held in place.
pub(crate) fn roll_back<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    mut state: SheetState,
    rules: &SheetRulesDef<f64>,
    d: &SheetRefoldDef,
) -> Result<FeatureOutput<K::Shape>, String> {
    let (panel, r) = roll_chart(&state)?;
    let owned: Vec<BendId> = state
        .opened
        .iter()
        .filter(|o| o.by == d.unfold && o.bend.feature == panel.feature)
        .map(|o| o.bend)
        .collect();
    if owned.is_empty() {
        return Err(
            "the Unfold holds no arc of this contour roll open: there is nothing to roll back"
                .into(),
        );
    }
    let bends: Vec<BendId> = if d.bends.is_empty() {
        owned
    } else {
        for bend in &d.bends {
            if owned.contains(bend) {
                continue;
            }
            return Err(if state.opened.iter().any(|o| o.bend == *bend) {
                "an arc chosen was opened by another Unfold: Refold rolls back only the arcs its \
                 Unfold opened"
            } else {
                "an arc chosen is not open: Refold rolls back only the arcs its Unfold opened"
            }
            .into());
        }
        d.bends.clone()
    };
    let opened: Vec<u32> = r
        .opened
        .iter()
        .copied()
        .filter(|slot| !bends.iter().any(|b| b.slot == *slot))
        .collect();
    let at = state
        .opened
        .iter()
        .find(|o| bends.contains(&o.bend))
        .and_then(|o| o.stationary_at);
    state.opened.retain(|o| !bends.contains(&o.bend));
    // The cuts of arcs rolled back come from the roll as it was before the
    // Unfold (mitcad#5728).
    let earlier = before_unfold(ctx, d.unfold, d.body, panel);
    let new = RolledEmbedding {
        opened,
        ..r.clone()
    };
    let mut new = held(&r, new, at)?;
    if let Some((before, _, _)) = &earlier {
        new = settled(new, before);
    }
    rolled(ctx, state, rules, d.body, panel, &r, new, earlier)
}
