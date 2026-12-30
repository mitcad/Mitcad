// SPDX-License-Identifier: MIT
//! The sheet-domain adapter of ordinary features (mitcad#242).
//!
//! An ordinary feature (an extrusion, a hole, a mirror or pattern, a
//! fillet, a library feature, an import's stored body) replaces a sheet
//! body's shape without sheet semantics. Where its result is still the
//! sheet's material changed through the thickness of planar charts (a cut,
//! a hole, a notch, a rounded or bevelled contour corner), the sheet's
//! domains are re-derived from the result, so later sheet features keep
//! working on it:
//!
//! - every planar chart's new material outline is read from the result's
//!   faces on the chart's front surface (exact edge curves mapped into the
//!   chart's coordinates);
//! - the material it lost is removed from the chart exactly as `sheet_cut`
//!   removes regions, in one trim per plane whose seams are the registered
//!   ports, so the curves it keeps keep their identities and the new ones
//!   are generated curves of the feature (`F<feature>/g<k>`);
//! - the material it added in a chart's plane (on the chart's front
//!   surface, through the thickness, walls normal to it: an Extrude Join of
//!   a sketch on a face of the sheet by the sheet's thickness into it, a
//!   joined copy of a face; only where the result's faces on the chart's
//!   back surface cover it too, so that a side of material added to
//!   another panel lying in the chart's front plane is not taken,
//!   mitcad#5114) is united with the panel it touches, and with
//!   other panels of that plane it then meets (mitcad#242, mitcad#2117); the
//!   curves of an Extrude's added material that lie on its profile's sketch
//!   curves keep those curves' identities, as a joined Face's do, so a
//!   Flange on its edge names a sketch curve (mitcad#3117);
//! - the re-derived sheet is rebuilt and must be the result: the same
//!   volume, area and centre of mass. Bends are not re-derived: a change
//!   of a bend, material added outside a panel's plane or thickness or
//!   touching no panel, a change of thickness or walls that are not normal
//!   to the material make the rebuild differ, and the sheet meaning is lost
//!   with that reason. An Extrude Join that loses it says so as a remark in
//!   words, which its preview shows before the user accepts it: the added
//!   material outside the thickness, thinner or thicker than the sheet,
//!   slanted, in no flat face's plane or touching none there
//!   (`rederive_words.rs`, mitcad#3117).
//!
//! A cut or a Split Body that leaves a body in pieces (mitcad#7363) gives
//! every piece the sheet re-derived from the body's before it, as the piece
//! that keeps the body's id: all the material outside the piece is what it
//! lost. A piece whose sheet cannot be re-derived is no longer a sheet, with
//! that reason, and the feature warns.
//!
//! An Extrude cut chooses the walls it leaves (mitcad#3088, its
//! `sheet_walls`), as a Combine cut (mitcad#3176), a Hole and a Revolve
//! cut do (mitcad#3377): `square` (the panel's default for a new cut) removes
//! what the cutter took on either surface of a chart through the whole
//! thickness, square to the material, and the body becomes the rebuilt
//! sheet; a cut that does not go through the material is refused, since
//! squaring it would cut through the sheet. `cutter` keeps the cut's own
//! walls, and where they are not square to the material the sheet meaning
//! is lost with a reason that says so (the Flat Pattern shows it).

use mitcad_vec3::sub;

use super::folded::{cut::developed_cut, develop::planar_map, mapped_regions, read, read_owned};
use super::*;
use crate::features::extrude::SheetWalls;
use crate::features::{BodyChange, EvalContext, FeatureOutput};
use crate::kernel::{Curve3, Kernel, KernelError};
use crate::profile::SegmentGeometry;
use mitcad_vec3::dot;

use mitcad_vec3::Vec3 as V3;

/// How close an edge's end must be to the next edge's start in a face's
/// loop, and a face to a chart's surface (mm).
const RECOGNITION: f64 = 1.0e-6;

pub(super) const NOT_DERIVED: &str = "ordinary modeling replaced this body and the sheet-domain adapter \
                           could not re-derive its material";

/// The adapter's start where the feature added material to the sheet
/// (mitcad#3407): Sheet Cut cannot do what it did, so the refusal points to
/// the sheet's own features that add material instead.
pub(super) const NOT_DERIVED_ADDED: &str = "ordinary modeling added material to this body and the \
                                            sheet-domain adapter could not re-derive its material";

/// The adapter's start where a history import's fallback put the body its
/// file stores in place of an item it could not rebuild (a base feature
/// that replaces bodies, mitcad#3407): the refusal says so, and that the
/// feature's import note gives the import's reason.
pub(super) const NOT_DERIVED_STORED: &str = "an import replaced this body with the body its file \
                                             stores and the sheet-domain adapter could not \
                                             re-derive its material";

/// The reason of [`NOT_DERIVED_STORED`] where the file's body adds
/// material that no flat face of the sheet holds (a new wall or bend, as
/// a flange of the file adds).
const STORED_ADDS: &str = "the file's body adds material outside the sheet's flat faces";

/// The reason of [`NOT_DERIVED_STORED`] where the re-derived sheet is not
/// the file's body, in words (the adapter's own reason gives volumes).
const STORED_DIFFERS: &str =
    "the file's body is not the sheet's material changed through its thickness";

/// The adapter's reason for added material in a panel's plane that touches
/// no panel there.
const TOUCHES_NO_PANEL: &str = "it added material that touches no panel in its plane";

/// The start of the adapter's reason when the re-derived sheet is not the
/// feature's result (`derive`).
const REBUILT_DIFFERS: &str = "the result is not the sheet's material changed through its \
                               thickness (the re-derived sheet";

// Why an Extrude's added material keeps a sheet from staying one, in words
// (mitcad#3117).
#[path = "rederive_words.rs"]
mod words;

// What a Join's material gives up to stay sheet metal: the reliefs it
// fills, and a corner gap from a wall it runs into (mitcad#5177).
#[path = "rederive_gaps.rs"]
mod gaps;

/// The walls a feature's cut leaves in a folded sheet (mitcad#3088): an
/// Extrude's `sheet_walls`, a Combine's (mitcad#3176), a Hole's and a
/// Revolve's (mitcad#3377); None for every other feature and for designs
/// saved before it.
fn sheet_walls(def: &crate::features::FeatureDef) -> Option<SheetWalls> {
    match def {
        crate::features::FeatureDef::Extrude(d) => d.sheet_walls,
        crate::features::FeatureDef::Combine(d) => d.sheet_walls,
        crate::features::FeatureDef::Hole(d) => d.sheet_walls,
        crate::features::FeatureDef::Revolve(d) => d.sheet_walls,
        _ => None,
    }
}

/// Whether the feature `def` removes material as a cut: an Extrude,
/// Revolve or Combine whose operation is Cut, or a Hole (mitcad#3729).
fn cuts_material(def: &crate::features::FeatureDef) -> bool {
    use crate::features::{CombineOperation, FeatureDef, Operation};
    match def {
        FeatureDef::Extrude(d) => d.operation == Operation::Cut,
        FeatureDef::Revolve(d) => d.operation == Operation::Cut,
        FeatureDef::Combine(d) => d.operation == CombineOperation::Cut,
        FeatureDef::Hole(_) => true,
        _ => false,
    }
}

/// The reason a cut saved before Sheet Walls (mitcad#3729, square in the
/// bends only, elsewhere the cutter's own walls) leaves no sheet where the
/// re-derived sheet is not its result: in words, with what keeps it sheet
/// metal, in place of the adapter's volumes.
const LEGACY_CUT_WALLS: &str = "the cut keeps the cutter's walls outside the bends, and they do \
                                not go through the sheet's thickness square to the material, so \
                                the sheet cannot be flattened; choose the Sheet Walls Square to \
                                Sheet to keep it sheet metal";

/// [`LEGACY_CUT_WALLS`] for the adapter's reason that the re-derived sheet
/// is not the result (a cut only removes material, so its walls are what
/// differ); any other reason as it is.
fn legacy_cut_reason(reason: String) -> String {
    if reason.starts_with(REBUILT_DIFFERS_START) {
        LEGACY_CUT_WALLS.to_owned()
    } else {
        reason
    }
}

/// The start the adapter's reasons share where the re-derived sheet is not
/// the feature's result, through the bends or without them.
const REBUILT_DIFFERS_START: &str =
    "the result is not the sheet's material changed through its thickness";

/// A target of a cut across components with square walls (mitcad#3176)
/// whose sheet an earlier change took away: the feature's warning.
pub(crate) const NOT_SHEET_ANY_MORE: &str = "a target the cut reaches is no longer sheet metal: an \
     earlier change, such as fusing its parts into one body, took away the sheet regions and \
     thickness its walls are made square to, so the tool's own walls are cut there";
/// The same on its row of the Affected components.
pub(crate) const NOT_SHEET_ANY_MORE_ROW: &str = "No longer sheet metal, so its walls cannot be \
     made square to the sheet: the tool's own walls are cut.";
/// A target that is no sheet metal (a solid part, a weld's bead, an
/// imported body without sheet regions), on its row.
pub(crate) const NO_SHEET_ROW: &str = "Not sheet metal: the tool's own walls are cut.";
/// A sheet target whose cut cannot be rebuilt square, on its row; the
/// warning says why.
pub(crate) const NOT_SQUARED_ROW: &str =
    "Its walls cannot be made square to the sheet: the tool's own walls are cut.";

/// Re-derives the sheet of every valid sheet body the feature `def`
/// replaced without a sheet change of its own (see the module
/// documentation). A cut across the components of an assembly
/// (mitcad#3176) re-derives the sheets it cuts in other components, each in
/// its own coordinates, and those of the pieces it machines at an
/// occurrence from the body it cut there; with square walls, the rows of
/// its Affected components say where the tool's own walls are cut instead.
pub(crate) fn adapt<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    def: &crate::features::FeatureDef,
    output: &mut FeatureOutput<K::Shape>,
) {
    let walls = sheet_walls(def);
    let scoped_square = def.active_cut_scope().is_some() && walls == Some(SheetWalls::Square);
    if scoped_square {
        unsheeted_targets(ctx);
    }
    // Each body the feature set and the body whose sheet it continues.
    let bodies: Vec<(BodyUid, BodyUid)> = output
        .changes
        .iter()
        .filter_map(|c| match c {
            BodyChange::Set(body, _) => Some(*body),
            BodyChange::Remove(_) => None,
        })
        .filter(|body| !output.sheets.contains_key(body))
        .filter_map(|body| sheet_source(ctx, def, output, body).map(|source| (body, source)))
        .collect();
    // Why each body lost its sheet, as the warnings say it.
    let mut said: Vec<(BodyUid, String)> = Vec::new();
    for (body, source) in bodies {
        let Some(shape) = output.changes.iter().find_map(|c| match c {
            BodyChange::Set(b, shape) if *b == body => Some(shape.clone()),
            _ => None,
        }) else {
            continue;
        };
        // A further piece of a body the cut split (mitcad#7363).
        let split = body != source && !output.machined.iter().any(|m| m.pieces.contains(&body));
        let warnings = ctx.warnings.len();
        let result = adapted(ctx, source, &shape, walls);
        ctx.warnings.truncate(warnings);
        match result {
            Ok(derived) => {
                output.sheets.insert(body, SheetChange::Set(derived.state));
                // A cut across a bend is the sheet's material: through the
                // thickness, normal to it (mitcad#1628).
                if let Some(rebuilt) = derived.shape {
                    for change in &mut output.changes {
                        if let BodyChange::Set(b, s) = change
                            && *b == body
                        {
                            *s = rebuilt.clone();
                        }
                    }
                }
                if let Some(warning) = derived.warning {
                    ctx.warn(warning);
                }
            }
            // Without the kernel's face queries the body stays an
            // ordinary solid, as before.
            Err(Failure::Unsupported) => {}
            Err(Failure::Reason(reason)) => {
                // A cut saved before Sheet Walls (mitcad#3729): the
                // adapter's reason in words, for its warning and the
                // Flat Pattern's.
                let legacy_cut = walls.is_none() && cuts_material(def);
                let reason = if legacy_cut {
                    legacy_cut_reason(reason)
                } else {
                    reason
                };
                let legacy_warning = (legacy_cut && !split).then(|| {
                    format!("the body is no longer sheet metal and has no Flat Pattern: {reason}")
                });
                // A cut that chose its walls (mitcad#3088) says in its
                // preview why the body is no longer sheet metal.
                match walls {
                    // A piece says so once for the reason its body gave.
                    _ if split => {
                        if !said.contains(&(source, reason.clone())) {
                            ctx.warn(format!(
                                "a piece of the split body is no longer sheet metal: {reason}; \
                                 later sheet metal features do not take that piece, so to keep \
                                 every piece sheet metal, use Sheet Cut instead"
                            ));
                        }
                    }
                    Some(SheetWalls::Square) => ctx.warn(format!(
                        "its walls cannot be made square to the sheet, so the body is no longer \
                         sheet metal: {reason}"
                    )),
                    Some(SheetWalls::Cutter) => ctx.warn(format!(
                        "the body is no longer sheet metal and has no Flat Pattern: {reason}"
                    )),
                    None => {}
                }
                if split || walls.is_some() || legacy_cut {
                    said.push((source, reason.clone()));
                }
                if scoped_square {
                    note_walls(ctx, source, NOT_SQUARED_ROW);
                }
                let change = if body != source {
                    // A machined piece (mitcad#3176) or a split's further
                    // piece (mitcad#7363) is no sheet, with the reason, as a
                    // copy is.
                    match ctx.env.sheets.get(&source) {
                        Some(state) => SheetChange::Set(super::invalid_copy(
                            &state.value,
                            body,
                            ctx.uid,
                            &format!("{NOT_DERIVED}: {reason}"),
                        )),
                        None => SheetChange::Invalidate(format!("{NOT_DERIVED}: {reason}")),
                    }
                } else {
                    match dressup_overlay(ctx, body, &shape) {
                        Ok(Some(state)) => SheetChange::Set(state),
                        _ => {
                            // What the person can do about it depends on
                            // what replaced the body (mitcad#3407): an
                            // import's stored body, added material (no
                            // Sheet Cut does that) or a change that only
                            // removed material.
                            let message = if replaces_bodies(def) {
                                let reason = stored_reason(ctx, body, &shape, reason);
                                format!("{NOT_DERIVED_STORED}: {reason}")
                            } else if joins_material(ctx) {
                                let reason = said_why(ctx, body, &shape, reason);
                                format!("{NOT_DERIVED_ADDED}: {reason}")
                            } else if adds_material(ctx, body, &shape) {
                                format!("{NOT_DERIVED_ADDED}: {reason}")
                            } else {
                                format!("{NOT_DERIVED}: {reason}")
                            };
                            SheetChange::Invalidate(message)
                        }
                    }
                };
                // A cut saved before Sheet Walls (mitcad#3729) says so too
                // where it leaves no valid sheet, as the chosen walls do;
                // other features keep their ways of saying it.
                let kept = matches!(&change, SheetChange::Set(state) if state.status() == "valid");
                if let Some(warning) = legacy_warning
                    && !kept
                {
                    ctx.warn(warning);
                }
                output.sheets.insert(body, change);
            }
        }
    }
}

/// Whether `body`'s sheet is valid at the feature's point of the timeline.
fn valid_sheet<K: Kernel>(ctx: &EvalContext<'_, K>, body: BodyUid) -> bool {
    ctx.env
        .sheets
        .get(&body)
        .is_some_and(|s| s.value.status() == "valid")
}

/// The body whose valid sheet the body `body` the feature set continues:
/// `body` itself, or for a piece an assembly cut machined at an occurrence
/// (mitcad#2131) the body it cut there (mitcad#3176), the definition's or
/// the one earlier piece it cut again, and for a further piece of a body the
/// feature split (mitcad#7363) that body. None: no valid sheet to continue
/// (several earlier pieces cut at once, a copy).
fn sheet_source<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    def: &crate::features::FeatureDef,
    output: &FeatureOutput<K::Shape>,
    body: BodyUid,
) -> Option<BodyUid> {
    if ctx.env.sheets.contains_key(&body) {
        return valid_sheet(ctx, body).then_some(body);
    }
    let Some(change) = output.machined.iter().find(|m| m.pieces.contains(&body)) else {
        return split_from(ctx, body)
            .filter(|source| splits_bodies(def) && valid_sheet(ctx, *source));
    };
    let earlier = ctx
        .env
        .machined
        .at(&change.occurrence.0)
        .and_then(|o| o.replaced.get(&change.replaces));
    let source = match earlier {
        None => change.replaces,
        Some(pieces) => {
            let cut: Vec<BodyUid> = pieces
                .iter()
                .copied()
                .filter(|piece| {
                    output
                        .changes
                        .iter()
                        .any(|c| matches!(c, BodyChange::Remove(gone) if gone == piece))
                })
                .collect();
            match cut.as_slice() {
                [one] => *one,
                _ => return None,
            }
        }
    };
    valid_sheet(ctx, source).then_some(source)
}

/// Whether every new body of the feature `def` that was made from another
/// one is a piece of it, where it lay (mitcad#7363): a cut's and a Split
/// Body's. (A pattern's or mirror's is a copy elsewhere.)
fn splits_bodies(def: &crate::features::FeatureDef) -> bool {
    cuts_material(def) || matches!(def, crate::features::FeatureDef::SplitBody(_))
}

/// The body there was before the feature that its new body `body` is a
/// piece of (mitcad#7363): a cut that splits a body more than once makes
/// pieces of its own pieces. None for a body that is no piece.
pub(super) fn split_from<K: Kernel>(ctx: &EvalContext<'_, K>, body: BodyUid) -> Option<BodyUid> {
    let made_from = &ctx.pieces.made_from;
    let mut source = *made_from.get(&body)?;
    // (Each step is an entry of its own.)
    for _ in 0..made_from.len() {
        match made_from.get(&source) {
            Some(earlier) => source = *earlier,
            None => break,
        }
    }
    Some(source)
}

/// A cut across components with square walls (mitcad#3176): the rows of
/// its Affected components whose bodies it cuts with the tool's own walls
/// say so before it is made, for a body that is no sheet metal (a solid, a
/// weld's bead, an imported body without sheet regions) and one whose sheet
/// an earlier change took away (a fused weldment), which the feature's
/// warning explains too.
fn unsheeted_targets<K: Kernel>(ctx: &mut EvalContext<'_, K>) {
    let Some(report) = ctx.cut_targets.as_mut() else {
        return;
    };
    let mut lost = false;
    for row in &mut report.rows {
        let mut note = None;
        for cut in row.bodies.iter().filter(|b| b.checked) {
            match ctx.env.sheets.get(&cut.body) {
                Some(state) if state.value.status() == "valid" => {}
                Some(_) => {
                    lost = true;
                    note = Some(NOT_SHEET_ANY_MORE_ROW);
                }
                None => {
                    note.get_or_insert(NO_SHEET_ROW);
                }
            }
        }
        if let Some(note) = note {
            row.walls = Some(note.to_owned());
        }
    }
    if lost {
        ctx.warn(NOT_SHEET_ANY_MORE);
    }
}

/// Says on the Affected components row that cut `body` (mitcad#3176) that
/// its walls are the tool's own, unless a row says why already.
fn note_walls<K: Kernel>(ctx: &mut EvalContext<'_, K>, body: BodyUid, note: &str) {
    let Some(report) = ctx.cut_targets.as_mut() else {
        return;
    };
    for row in &mut report.rows {
        if row.walls.is_none() && row.bodies.iter().any(|b| b.checked && b.body == body) {
            row.walls = Some(note.to_owned());
        }
    }
}

/// Whether the feature is an Extrude that joins material to bodies
/// (mitcad#3117).
fn joins_material<K: Kernel>(ctx: &EvalContext<'_, K>) -> bool {
    ctx.feature_entry(ctx.uid).is_ok_and(|entry| {
        matches!(
            &entry.def,
            crate::features::FeatureDef::Extrude(e)
                if e.operation == crate::features::Operation::Join
        )
    })
}

/// Whether the feature is an Extrude or a Revolve that joins material: a
/// solid of its own that it leaves beside the bodies is none of theirs.
pub(super) fn joins_profile<K: Kernel>(ctx: &EvalContext<'_, K>) -> bool {
    use crate::features::{FeatureDef, Operation};
    ctx.feature_entry(ctx.uid)
        .is_ok_and(|entry| match &entry.def {
            FeatureDef::Extrude(e) => e.operation == Operation::Join,
            FeatureDef::Revolve(r) => r.operation == Operation::Join,
            _ => false,
        })
}

/// Whether the feature is a base feature that replaces bodies: a history
/// import's fallback, the body its file stores in place of an item the
/// import could not rebuild (`BaseDef::replaces`, mitcad#3407).
fn replaces_bodies(def: &crate::features::FeatureDef) -> bool {
    matches!(def, crate::features::FeatureDef::Base(b) if !b.replaces.is_empty())
}

/// Whether the feature's result `shape` has material that `body` did not
/// have before it (mitcad#3407), as the cut across bends checks it: a
/// piece of the result less the body before it.
fn adds_material<K: Kernel>(ctx: &mut EvalContext<'_, K>, body: BodyUid, shape: &K::Shape) -> bool {
    let Ok(before) = ctx.body(body) else {
        return false;
    };
    let volume = |s: &K::Shape| ctx.kernel.mass_properties(s).ok().map(|m| m.volume);
    let Some(v0) = volume(&before) else {
        return false;
    };
    let least = 1e-9 * v0.abs().max(1.0);
    ctx.kernel
        .boolean(crate::kernel::BooleanOp::Cut, &[shape], &before)
        .is_ok_and(|added| {
            added
                .pieces
                .iter()
                .any(|p| volume(&p.shape).is_some_and(|v| v > least))
        })
}

/// Why the body an import's fallback took from its file (mitcad#3407)
/// keeps the sheet `body` from being re-derived, in words: material it
/// adds outside the sheet's flat faces (a flange's new wall and bend; the
/// Extrude Join's words of [`words::Misfit`], thinner, slanted and the
/// rest, would describe a wall and bend wrongly: its faces parallel to a
/// panel lie at any height, its bend's axis along the panel), added
/// material in a panel's plane that touches no panel, a result that is not
/// the sheet changed through its thickness, else the adapter's own
/// `reason`.
fn stored_reason<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: BodyUid,
    shape: &K::Shape,
    reason: String,
) -> String {
    use words::Misfit;
    let misfit = match (read(ctx, body), ctx.body(body)) {
        (Ok((state, rules)), Ok(before)) => {
            words::added_material(ctx, &state, rules.thickness, &before, shape, &reason)
                .map(|found| found.misfit)
        }
        _ => None,
    };
    match misfit {
        Some(Misfit::TouchesNoPanel) => Misfit::TouchesNoPanel.reason().to_owned(),
        Some(_) => STORED_ADDS.to_owned(),
        None if reason.starts_with(
            "the result is not the sheet's material changed through its thickness",
        ) =>
        {
            STORED_DIFFERS.to_owned()
        }
        None => reason,
    }
}

/// An Extrude Join the adapter could not take into the sheet `body`
/// (mitcad#3117): its remark says in words that the body stops being sheet
/// metal, why, and what keeps material sheet (Face, Extend, a Join through
/// the thickness), which its preview shows before the user accepts it. The
/// reason the sheet keeps: the added material's misfit where it is known
/// and the adapter's own reason is that the rebuilt sheet differs or that
/// the material touches no panel, else the adapter's `reason` (a cut
/// across a bend's, mitcad#1628).
fn said_why<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: BodyUid,
    shape: &K::Shape,
    reason: String,
) -> String {
    let found = match (read(ctx, body), ctx.body(body)) {
        (Ok((state, rules)), Ok(before)) => {
            words::added_material(ctx, &state, rules.thickness, &before, shape, &reason)
        }
        _ => None,
    };
    ctx.remark(
        found
            .as_ref()
            .map_or_else(|| words::UNREAD.to_owned(), words::Found::remark),
        Vec::new(),
    );
    let generic = reason.starts_with(REBUILT_DIFFERS) || reason == TOUCHES_NO_PANEL;
    match found {
        Some(found) if generic => found.reason(),
        _ => reason,
    }
}

/// An ordinary fillet or chamfer whose result the domains cannot hold (a
/// countersink at a hole's edge, a rounded surface edge) is kept as an
/// overlay of the sheet (mitcad#242): the material it changed is made
/// again on every rebuilt solid, and the developed form is refused. None
/// for other features.
fn dressup_overlay<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: BodyUid,
    shape: &K::Shape,
) -> Result<Option<SheetState>, String> {
    let def = ctx.feature_entry(ctx.uid)?.def.clone();
    if !matches!(
        def,
        crate::features::FeatureDef::Fillet(_) | crate::features::FeatureDef::Chamfer(_)
    ) {
        return Ok(None);
    }
    let (mut state, rules) = read(ctx, body)?;
    let before = ctx.body(body)?;
    let volume = |shape: &K::Shape| -> Result<f64, String> {
        Ok(ctx
            .kernel
            .mass_properties(shape)
            .map_err(|e| e.to_string())?
            .volume)
    };
    // The domains and earlier overlays must give the body it changed.
    let geometry = ctx
        .kernel
        .sheet_shape(
            &SheetShapeSpec {
                thickness: rules.thickness,
                patches: &state.charts,
                ports: &state.joins,
                tolerance: TOLERANCE,
            },
            &ctx.uid.to_string(),
        )
        .map_err(|e| super::folded::name_walls(ctx, &e.to_string()))?;
    let [solid] = geometry.solids.as_slice() else {
        return Ok(None);
    };
    let rebuilt = super::folded::cut::with_overlays(ctx, &state, solid.shape.clone())?;
    let (v0, v1) = (volume(&before)?, volume(&rebuilt)?);
    if (v0 - v1).abs() > 1e-6 * v0.abs().max(1.0) {
        return Ok(None);
    }
    state.overlays.push(SheetOverlay {
        feature: ctx.uid,
        kind: SheetOverlayKind::Change {
            placement: crate::transform::Transform::IDENTITY,
            source: None,
        },
        removed: v0 - volume(shape)?,
    });
    state.shape_generation.clear();
    Ok(Some(state))
}

enum Failure {
    Unsupported,
    Reason(String),
}

impl From<String> for Failure {
    fn from(reason: String) -> Self {
        Failure::Reason(reason)
    }
}

impl From<&str> for Failure {
    fn from(reason: &str) -> Self {
        Failure::Reason(reason.into())
    }
}

/// A sheet with a curved panel (mitcad#2435) is not re-derived: its chart
/// is the face's development, which an ordinary feature's faces do not
/// give back.
fn curved_refusal(state: &SheetState) -> Result<(), Failure> {
    // A Lofted Flange's chart (mitcad#2512) is re-derived by its own module
    // (holes and cuts, mitcad#2560), not as planar charts are.
    if super::folded::lofted::lofted_panel(state).is_some() {
        return Err(Failure::Reason(
            "a lofted flange's sheet follows holes and cuts made by ordinary features, not \
             other changes"
                .into(),
        ));
    }
    match super::folded::curved::curved_panel(state) {
        Some(_) => Err(Failure::Reason(
            "a cylindrical or conical sheet's development does not follow ordinary features: \
             make its holes and cuts before converting the face"
                .into(),
        )),
        None => Ok(()),
    }
}

fn kernel<T>(result: Result<T, KernelError>) -> Result<T, Failure> {
    result.map_err(|e| match e {
        KernelError::Unsupported(_) => Failure::Unsupported,
        other => Failure::Reason(other.to_string()),
    })
}

fn rederive<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: BodyUid,
    shape: &K::Shape,
) -> Result<SheetState, Failure> {
    let (state, rules) = read(ctx, body)?;
    let before = ctx.body(body)?;
    derive(ctx, state, &rules, &before, shape)
}

#[path = "rederive_bends.rs"]
mod bends;

// The walls such a cut leaves, by its own names (mitcad#7766).
#[path = "rederive_bend_walls.rs"]
pub(in crate::sheet) mod bend_walls;

// Holes and pockets inside a converted sheet's bends (mitcad#3886).
pub(super) use bends::{BendHoles, holes_in_bends};

// Sheet Cut projected along the sketch's normal (mitcad#6262).
#[path = "rederive_projected.rs"]
mod projected;
pub(crate) use projected::projected_cut;

/// A sheet re-derived for an ordinary feature: its state, the body's shape
/// where it is not the feature's result (a cut across a bend, made normal
/// to the material), and the warning that says so.
pub(super) struct Derived<S> {
    state: SheetState,
    shape: Option<S>,
    warning: Option<String>,
}

/// The shape of `body` before the feature, read where it is: in the
/// feature's own component, or in another one for a cut across the
/// components of an assembly (mitcad#3176), a piece an earlier assembly cut
/// machined among them.
fn before_of<K: Kernel>(ctx: &mut EvalContext<'_, K>, body: BodyUid) -> Result<K::Shape, String> {
    match ctx.env.owners.get(&body).copied() {
        Some(owner) if owner != ctx.component() => ctx.body_in(owner, body),
        _ => ctx.body(body),
    }
}

/// The sheet of `body` re-derived from the feature's result `shape`: a cut
/// across bends as Sheet Cut makes it (mitcad#1628), otherwise a change of
/// planar charts. `body` may be of another component than the feature's
/// (a cut across the components of an assembly, mitcad#3176): its sheet and
/// `shape` are in that component's coordinates.
fn adapted<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: BodyUid,
    shape: &K::Shape,
    walls: Option<SheetWalls>,
) -> Result<Derived<K::Shape>, Failure> {
    // A Lofted Flange's sheet follows holes and cuts through its thickness
    // (mitcad#2560); sheet features refuse it, so it is read here. So does
    // the sheet of a Contour Roll of its own (mitcad#5356), and of one
    // joined to a sheet's edge, its roll's chart and the sheet's flat panels
    // together (mitcad#5792).
    if let Ok(state) = ctx.require_sheet(body)
        && (super::folded::lofted::lofted_panel(&state).is_some()
            || super::folded::roll::rolled_panel(&state).is_some()
            // And one with a formed Swept Flange (mitcad#6670).
            || super::folded::swept::swept_chart(&state).is_some())
    {
        use super::folded::lofted::Refused;
        let thickness = ctx.sheet_rules(state.rules)?.value.thickness;
        let before = before_of(ctx, body)?;
        let state = super::folded::lofted::rederived(ctx, state, thickness, &before, shape)
            .map_err(|r| match r {
                Refused::Unsupported => Failure::Unsupported,
                Refused::Because(reason) => Failure::Reason(reason),
            })?;
        return Ok(Derived {
            state,
            shape: None,
            warning: None,
        });
    }
    let (state, rules) = read_owned(ctx, body)?;
    let before = before_of(ctx, body)?;
    curved_refusal(&state)?;
    if let Some(derived) = bends::across_bends(ctx, state.clone(), &rules, &before, shape, walls)? {
        return Ok(derived);
    }
    let (state, rebuilt) = derive_walls(ctx, state, &rules, &before, shape, walls)?;
    Ok(Derived {
        state,
        shape: rebuilt,
        warning: None,
    })
}

/// The sheet of `body` re-derived from `shape`, as [`adapt`] would, for a
/// sheet a copy of a pattern joined without carrying it (mitcad#1462);
/// None where the adapter cannot.
pub(super) fn rederive_joined<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: BodyUid,
    shape: &K::Shape,
) -> Option<SheetState> {
    let warnings = ctx.warnings.len();
    let result = rederive(ctx, body, shape).ok();
    ctx.warnings.truncate(warnings);
    result
}

/// The sheet `state` of `before` re-derived from `shape`, a change of its
/// material (the straight sheet cut's first choice, mitcad#242).
pub(crate) fn rederive_from<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    state: SheetState,
    rules: &crate::features::sheet::SheetRulesDef<f64>,
    before: &K::Shape,
    shape: &K::Shape,
) -> Result<SheetState, String> {
    derive(ctx, state, rules, before, shape).map_err(|f| match f {
        Failure::Unsupported => "the geometry kernel cannot read the result's faces".into(),
        Failure::Reason(reason) => reason,
    })
}

/// The sheet `state` of `before` re-derived from `shape` as the adapter
/// re-derives an ordinary feature's result (mitcad#4914): a change that
/// removes material from folded bends across them, as Sheet Cut cuts
/// (mitcad#1628), otherwise a change of planar charts. The copies of a
/// pattern or mirror of a developed cut across bends take this. Returns the
/// state and the body's shape where it is not `shape` (a cut made normal to
/// the material in a bend, which then warns as the adapter does).
pub(crate) fn rederive_change<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    state: SheetState,
    rules: &crate::features::sheet::SheetRulesDef<f64>,
    before: &K::Shape,
    shape: &K::Shape,
) -> Result<(SheetState, Option<K::Shape>), String> {
    let derived = derive_change(ctx, state, rules, before, shape).map_err(|f| match f {
        Failure::Unsupported => String::from("the geometry kernel cannot read the result's faces"),
        Failure::Reason(reason) => reason,
    })?;
    if let Some(warning) = derived.warning {
        ctx.warn(warning);
    }
    Ok((derived.state, derived.shape))
}

fn derive_change<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    state: SheetState,
    rules: &crate::features::sheet::SheetRulesDef<f64>,
    before: &K::Shape,
    shape: &K::Shape,
) -> Result<Derived<K::Shape>, Failure> {
    curved_refusal(&state)?;
    if let Some(derived) = bends::across_bends(ctx, state.clone(), rules, before, shape, None)? {
        return Ok(derived);
    }
    let (state, rebuilt) = derive_walls(ctx, state, rules, before, shape, None)?;
    Ok(Derived {
        state,
        shape: rebuilt,
        warning: None,
    })
}

fn derive<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    state: SheetState,
    rules: &crate::features::sheet::SheetRulesDef<f64>,
    before: &K::Shape,
    shape: &K::Shape,
) -> Result<SheetState, Failure> {
    match derive_walls(ctx, state, rules, before, shape, None)? {
        (state, None) => Ok(state),
        // A sheet whose body is not `shape` (a Join's material ripped from
        // a wall or cut at a relief, mitcad#5177) cannot be paired with it.
        (_, Some(_)) => Err(Failure::Reason(
            "the added material would have to give up material to stay sheet metal".into(),
        )),
    }
}

/// The front of `front` moved a thickness along `f` (the direction from the
/// front surface to the back): the plane of a chart's back surface, in the
/// same chart coordinates.
fn back_frame(
    front: &crate::profile::SketchFrame,
    f: V3,
    thickness: f64,
) -> crate::profile::SketchFrame {
    crate::profile::SketchFrame {
        origin: mitcad_vec3::add(front.origin, mitcad_vec3::scale(f, thickness)),
        ..*front
    }
}

/// A cut rebuilt square to the material (mitcad#3088) must go through it:
/// each region one surface of `domain` lost must overlap a region the
/// other surface lost (a pocket or a cut into one surface only is no
/// through-cut, and squaring it would cut through the sheet).
fn through_both<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    domain: SheetDomainRef,
    front: &[MaterialRegion],
    back: &[MaterialRegion],
    slot: &mut u32,
) -> Result<(), Failure> {
    for (lost, other) in [(front, back), (back, front)] {
        for region in lost {
            if super::folded::develop::region_area(region)? <= SQUARE_MINIMUM_AREA {
                continue;
            }
            let common = kernel(ctx.kernel.sheet_trim_domain(&SheetTrimSpec {
                operation: SheetTrimOperation::Intersection,
                domains: &[TrimDomain {
                    domain,
                    regions: vec![region.clone()],
                    to_operation: Isometry2::IDENTITY,
                }],
                tools: other,
                seams: &[],
                tolerance: TOLERANCE,
            }))?;
            let mut area = 0.0;
            for domain in &common.domains {
                for r in settled_regions(ctx.uid, slot, &domain.regions)? {
                    area += super::folded::develop::region_area(&r)?;
                }
            }
            if area <= SQUARE_MINIMUM_AREA {
                return Err(super::folded::name_walls(
                    ctx,
                    &format!(
                        "it does not cut through the material in {}, so its walls cannot be made \
                         square to the sheet",
                        super::folded::develop::domain_label(domain)
                    ),
                )
                .into());
            }
        }
    }
    Ok(())
}

/// What a cut made square (mitcad#3088) takes from one chart: what its
/// front or its back surface lost. Where one surface's loss holds the
/// other's (a through-cut whose walls only lean, the usual case), that loss
/// alone, so that each opening is one region: the other's edges lying on
/// its sides would split the chart's new walls into pieces of two tools,
/// whose history the Flat Pattern's outline cannot tell apart. Otherwise
/// both, overlapping.
fn square_loss<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    domain: SheetDomainRef,
    front: Vec<MaterialRegion>,
    back: Vec<MaterialRegion>,
    slot: &mut u32,
) -> Result<Vec<MaterialRegion>, Failure> {
    // The area of `a` outside `b`.
    let outside =
        |a: &[MaterialRegion], b: &[MaterialRegion], slot: &mut u32| -> Result<f64, Failure> {
            let mut area = 0.0;
            if b.is_empty() {
                for r in a {
                    area += super::folded::develop::region_area(r)?;
                }
                return Ok(area);
            }
            if a.is_empty() {
                return Ok(0.0);
            }
            let rest = kernel(ctx.kernel.sheet_trim_domain(&SheetTrimSpec {
                operation: SheetTrimOperation::Difference,
                domains: &[TrimDomain {
                    domain,
                    regions: a.to_vec(),
                    to_operation: Isometry2::IDENTITY,
                }],
                tools: b,
                seams: &[],
                tolerance: TOLERANCE,
            }))?;
            for d in &rest.domains {
                for r in settled_regions(ctx.uid, slot, &d.regions)? {
                    area += super::folded::develop::region_area(&r)?;
                }
            }
            Ok(area)
        };
    if outside(&back, &front, slot)? <= SQUARE_MINIMUM_AREA {
        return Ok(front);
    }
    if outside(&front, &back, slot)? <= SQUARE_MINIMUM_AREA {
        return Ok(back);
    }
    let mut both = front;
    both.extend(back);
    Ok(both)
}

/// Lost material smaller than this (mm2, a square of the 0.01 mm geometric
/// tolerance) is rounding of the cutter's edges, not a cut of its own.
const SQUARE_MINIMUM_AREA: f64 = 1e-4;

/// The regions of material a feature added on a chart's front surface
/// (`added`, chart coordinates of `domain`) that the result's faces on the
/// chart's back surface (`back`) cover too, so that the material goes
/// through the thickness there (mitcad#5114). A region they do not cover at
/// all is a side of material that lies elsewhere and only touches this
/// plane (a Join in a flange wall's plane drawn up to a slanted wall's
/// outside surface: its side there lies in that wall's front plane), and
/// is left to the other charts; a region covered in part stays, for the
/// rebuild to measure.
fn through_thickness<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    domain: SheetDomainRef,
    added: &[MaterialRegion],
    back: &[MaterialRegion],
    slot: &mut u32,
) -> Result<Vec<MaterialRegion>, Failure> {
    let mut kept = Vec::new();
    for region in added {
        let area = super::folded::develop::region_area(region)?;
        let mut outside = 0.0;
        if back.is_empty() {
            outside = area;
        } else {
            let rest = kernel(ctx.kernel.sheet_trim_domain(&SheetTrimSpec {
                operation: SheetTrimOperation::Difference,
                domains: &[TrimDomain {
                    domain,
                    regions: vec![region.clone()],
                    to_operation: Isometry2::IDENTITY,
                }],
                tools: back,
                seams: &[],
                tolerance: TOLERANCE,
            }))?;
            for d in &rest.domains {
                for r in settled_regions(ctx.uid, slot, &d.regions)? {
                    outside += super::folded::develop::region_area(&r)?;
                }
            }
        }
        // (A sliver is left as it was: too small to tell.)
        if area <= SQUARE_MINIMUM_AREA || area - outside > SQUARE_MINIMUM_AREA {
            kept.push(region.clone());
        }
    }
    Ok(kept)
}

/// The refusal of a cut that keeps its cutter's walls (mitcad#3088,
/// [`SheetWalls::Cutter`]) where they are not square to the material.
const CUTTER_WALLS: &str = "the cut keeps the cutter's walls, which are not square to the \
                            material, so the sheet cannot be flattened; choose the Sheet Walls \
                            Square to Sheet to keep it sheet metal";

/// [`derive`] with the walls a cut leaves (mitcad#3088): `Square` removes
/// what either surface of a planar chart lost through the whole thickness
/// and returns the rebuilt solid where it differs from `shape`; `Cutter`
/// and None keep `shape`, refusing a rebuild that differs from it.
fn derive_walls<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    mut state: SheetState,
    rules: &crate::features::sheet::SheetRulesDef<f64>,
    before: &K::Shape,
    shape: &K::Shape,
    walls: Option<SheetWalls>,
) -> Result<(SheetState, Option<K::Shape>), Failure> {
    curved_refusal(&state)?;
    let square = walls == Some(SheetWalls::Square);
    let thickness = rules.thickness;
    let faces = kernel(ctx.kernel.face_geometries(shape))?;
    // Planar charts grouped by plane and material direction: one trim each.
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (i, patch) in state.charts.iter().enumerate() {
        if !matches!(patch.embedding, SheetEmbedding::Plane { .. }) {
            continue;
        }
        match groups
            .iter_mut()
            .find(|g| planar_map(&patch.embedding, &state.charts[g[0]].embedding).is_ok())
        {
            Some(group) => group.push(i),
            None => groups.push(vec![i]),
        }
    }
    let mut slot = 0;
    // The edges the outline's curves were read from, for the walls they
    // are the cut's (mitcad#7447).
    let mut made: Vec<(u32, Curve3)> = Vec::new();
    // What an Extrude Join's material gives up to stay sheet (mitcad#5177):
    // the regions cut from it, each with its plane's chart.
    let join = !square && joins_material(ctx);
    let mut tool_slot = gaps::FIRST_SLOT;
    let mut given_up: Vec<SheetPatch> = Vec::new();
    let (mut ripped, mut relieved) = (false, false);
    for group in groups {
        // A panel of the plane holds it (a developed bend alone is not
        // re-derived).
        let Some(&lead) = group
            .iter()
            .find(|&&i| matches!(state.charts[i].domain, SheetDomainRef::Panel(_)))
        else {
            continue;
        };
        let stationary = state.charts[lead].clone();
        let SheetEmbedding::Plane {
            front_frame,
            front_to_back_sign,
        } = stationary.embedding
        else {
            continue;
        };
        let SheetDomainRef::Panel(panel) = stationary.domain else {
            continue;
        };
        let f = front_frame.normal().map(|v| v * front_to_back_sign.sign());
        // The new outline: the result's faces on the front surface.
        let outline = front_outline(ctx, &faces, shape, &front_frame, f, &mut slot, &mut made)?;
        // The material each chart of the plane lost: against its domains,
        // or, where straight cuts the domains do not hold are on the sheet,
        // against the input's own front outline (so that only this
        // feature's change is taken).
        let mut removed = Vec::new();
        if !state.overlays.is_empty() {
            let before_faces = kernel(ctx.kernel.face_geometries(before))?;
            let old = front_outline(
                ctx,
                &before_faces,
                before,
                &front_frame,
                f,
                &mut slot,
                &mut Vec::new(),
            )?;
            let result = kernel(ctx.kernel.sheet_trim_domain(&SheetTrimSpec {
                operation: SheetTrimOperation::Difference,
                domains: &[TrimDomain {
                    domain: stationary.domain,
                    regions: old,
                    to_operation: Isometry2::IDENTITY,
                }],
                tools: &outline,
                seams: &[],
                tolerance: TOLERANCE,
            }))?;
            for domain in result.domains {
                removed.extend(settled_regions(ctx.uid, &mut slot, &domain.regions)?);
            }
        }
        // Walls square to the material (mitcad#3088): what the back surface
        // lost goes too, so nothing of the sheet stays inside the cutter.
        let back_outline = if square && state.overlays.is_empty() {
            let back = back_frame(&front_frame, f, thickness);
            Some(front_outline(
                ctx, &faces, shape, &back, f, &mut slot, &mut made,
            )?)
        } else {
            None
        };
        for &i in group.iter().filter(|_| state.overlays.is_empty()) {
            let patch = &state.charts[i];
            let map = planar_map(&patch.embedding, &stationary.embedding)?;
            let lost_on = |tools: &[MaterialRegion],
                           slot: &mut u32|
             -> Result<Vec<MaterialRegion>, Failure> {
                let result = kernel(ctx.kernel.sheet_trim_domain(&SheetTrimSpec {
                    operation: SheetTrimOperation::Difference,
                    domains: &[TrimDomain {
                        domain: patch.domain,
                        regions: patch.regions.clone(),
                        to_operation: map,
                    }],
                    tools,
                    seams: &[],
                    tolerance: TOLERANCE,
                }))?;
                let mut lost = Vec::new();
                for domain in result.domains {
                    lost.extend(settled_regions(ctx.uid, slot, &domain.regions)?);
                }
                Ok(lost)
            };
            let lost = lost_on(&outline, &mut slot)?;
            match &back_outline {
                Some(back_outline) => {
                    let lost_back = lost_on(back_outline, &mut slot)?;
                    through_both(ctx, patch.domain, &lost, &lost_back, &mut slot)?;
                    let taken = square_loss(ctx, patch.domain, lost, lost_back, &mut slot)?;
                    removed.extend(mapped_regions(&taken, map));
                }
                None => removed.extend(mapped_regions(&lost, map)),
            }
        }
        if !removed.is_empty() {
            let outcome = developed_cut(
                ctx,
                &state,
                thickness,
                panel,
                &[],
                &removed,
                "the ordinary feature's change",
            )?;
            state = outcome.state;
        }
        // The material it added in the plane: united with the chart it
        // touches (a joined face, the copy of one, mitcad#242). A cut made
        // square (mitcad#3088) adds nothing: only a cut chooses its walls,
        // and the front outline past what the back lost is taken away on
        // purpose, not material to unite again.
        let mut added = Vec::new();
        if !square {
            let mut existing = Vec::new();
            for patch in state.charts.iter() {
                if let Ok(map) = planar_map(&patch.embedding, &stationary.embedding) {
                    existing.extend(mapped_regions(&patch.regions, map));
                }
            }
            let result = kernel(ctx.kernel.sheet_trim_domain(&SheetTrimSpec {
                operation: SheetTrimOperation::Difference,
                domains: &[TrimDomain {
                    domain: stationary.domain,
                    regions: outline.clone(),
                    to_operation: Isometry2::IDENTITY,
                }],
                tools: &existing,
                seams: &[],
                tolerance: TOLERANCE,
            }))?;
            for domain in result.domains {
                added.extend(added_regions(ctx.uid, &mut slot, &domain.regions)?);
            }
        }
        // Only material through the thickness is the chart's (mitcad#5114):
        // a side of material added to another panel may lie in this
        // chart's front plane (a Join drawn up to a slanted wall's outside
        // surface) without being material of this plane.
        if !added.is_empty() {
            let back = back_frame(&front_frame, f, thickness);
            // (Where the back cannot be read, the material is taken as
            // before, for the rebuild to measure. Its curves only measure,
            // so they take no numbers from the generated curves that stay.)
            let mut scratch = slot;
            if let Ok(back_outline) =
                front_outline(ctx, &faces, shape, &back, f, &mut scratch, &mut Vec::new())
                && let Ok(kept) =
                    through_thickness(ctx, stationary.domain, &added, &back_outline, &mut scratch)
            {
                added = kept;
            }
        }
        // An Extrude Join's material gives up the reliefs it fills and a
        // corner gap from a wall it runs into (mitcad#5177).
        let given = if join && !added.is_empty() {
            gaps::give_up(
                ctx,
                &state,
                rules,
                &stationary,
                &mut added,
                &mut slot,
                &mut tool_slot,
            )
        } else {
            gaps::GivenUp::default()
        };
        relieved |= given.relieved;
        ripped |= !given.rips.is_empty();
        for tool in &given.tools {
            given_up.push(SheetPatch {
                domain: stationary.domain,
                regions: vec![tool.clone()],
                embedding: stationary.embedding.clone(),
            });
        }
        let renamed = if added.is_empty() {
            Vec::new()
        } else {
            sketch_identities(ctx, &state, &front_frame, &mut added)
        };
        for region in added {
            let mut joined = None;
            for patch in &state.charts {
                let Ok(map) = planar_map(&patch.embedding, &stationary.embedding) else {
                    continue;
                };
                let SheetDomainRef::Panel(_) = patch.domain else {
                    continue;
                };
                let tool = mapped_regions(
                    std::slice::from_ref(&region),
                    super::folded::develop::inverse(map),
                );
                let mut trial = state.clone();
                let before = patch.regions.len();
                super::folded::trim_with_lineage(
                    ctx,
                    &mut trial,
                    &[patch.domain],
                    SheetTrimOperation::Union,
                    &tool,
                    &[Isometry2::IDENTITY],
                    Some(patch.domain),
                )?;
                let after = trial
                    .charts
                    .iter()
                    .find(|p| p.domain == patch.domain)
                    .map_or(usize::MAX, |p| p.regions.len());
                if after <= before {
                    joined = Some((trial, patch.domain));
                    break;
                }
            }
            let (trial, primary) = joined.ok_or(TOUCHES_NO_PANEL)?;
            // Other panels of the plane it now meets (material bridging the
            // walls of flanges side by side, mitcad#2117): one material.
            state = merge_coplanar(ctx, trial, primary)?;
        }
        keep_old_names(&mut state, &renamed);
        // Each rip is a corner gap of the sheet (mitcad#2098) between the
        // face that now holds the material beside it and the wall.
        // (Where none of the material is kept, it rests on no face.)
        for rip in &given.rips {
            let Some(holder) = state.charts.iter().find_map(|patch| {
                let SheetDomainRef::Panel(id) = patch.domain else {
                    return None;
                };
                let map = planar_map(&patch.embedding, &stationary.embedding).ok()?;
                let at = super::folded::develop::inverse(map).point(rip.beside);
                patch
                    .regions
                    .iter()
                    .any(|r| super::flat::contains(r, at))
                    .then_some(id)
            }) else {
                continue;
            };
            state
                .gaps
                .retain(|g| !(g.panels.contains(&holder) && g.panels.contains(&rip.wall)));
            state.gaps.push(SheetGap {
                panels: [holder, rip.wall],
                line: rip.line,
                width: thickness,
            });
        }
    }
    keep_cut_walls(ctx, shape, &mut state, &made);
    // The re-derived sheet must be the result.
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
    let rebuilt_shape = super::folded::cut::with_overlays(ctx, &state, solid.shape.clone())?;
    let rebuilt = kernel(ctx.kernel.mass_properties(&rebuilt_shape))?;
    // Where a Join's material gave up material (mitcad#5177), the sheet must
    // be its result less that.
    let given_target = if given_up.is_empty() {
        None
    } else {
        Some(gaps::expected(ctx, thickness, before, shape, &given_up)?)
    };
    let actual = kernel(
        ctx.kernel
            .mass_properties(given_target.as_ref().unwrap_or(shape)),
    )?;
    let size = actual.volume.abs().cbrt().max(1.0);
    let off = |a: f64, b: f64, scale: f64| (a - b).abs() > 1e-6 * scale.max(1.0);
    if off(rebuilt.volume, actual.volume, actual.volume.abs())
        || off(rebuilt.area, actual.area, actual.area.abs())
        || (0..3).any(|i| off(rebuilt.center[i], actual.center[i], size))
    {
        match walls {
            // The cut made square to the material: the rebuilt sheet is the
            // body (only a cut chooses its walls, so nothing was added).
            Some(SheetWalls::Square) => {
                return Ok((finished(state, rules)?, Some(rebuilt_shape)));
            }
            Some(SheetWalls::Cutter) => return Err(CUTTER_WALLS.into()),
            None => {}
        }
        return Err(format!(
            "the result is not the sheet's material changed through its thickness (the \
             re-derived sheet has volume {:.6} and area {:.6}, the result {:.6} and {:.6}): \
             material added, a bend changed or walls not normal to the material",
            rebuilt.volume, rebuilt.area, actual.volume, actual.area
        )
        .into());
    }
    if given_target.is_some() {
        // The body is the re-derived sheet: the Join's material less what
        // it gave up, which its panel says (mitcad#5177).
        if ripped {
            ctx.remark(gaps::RIPPED, Vec::new());
        }
        if relieved {
            ctx.remark(gaps::RELIEVED, Vec::new());
        }
        return Ok((finished(state, rules)?, Some(rebuilt_shape)));
    }
    Ok((finished(state, rules)?, None))
}

/// The re-derived `state` with its panels projected again from its charts,
/// ready to pair with a new shape.
fn finished(
    mut state: SheetState,
    rules: &crate::features::sheet::SheetRulesDef<f64>,
) -> Result<SheetState, Failure> {
    state.panels = Vec::new();
    for patch in &state.charts {
        let SheetDomainRef::Panel(id) = patch.domain else {
            continue;
        };
        let SheetEmbedding::Plane {
            front_frame,
            front_to_back_sign,
        } = &patch.embedding
        else {
            continue;
        };
        let mut frame = *front_frame;
        if rules.reference_side == SheetReferenceSide::Back {
            let n = frame.normal();
            for (i, n) in n.iter().enumerate() {
                frame.origin[i] += rules.thickness * front_to_back_sign.sign() * n;
            }
        }
        for region in &patch.regions {
            let loops = region
                .loops
                .iter()
                .map(|l| {
                    Ok(SheetLoop {
                        segments: l
                            .edges
                            .iter()
                            .map(|e| {
                                Ok(SheetSegment {
                                    id: e.piece.curve.clone(),
                                    geometry: e.curve.geometry_piece()?,
                                })
                            })
                            .collect::<Result<_, String>>()?,
                    })
                })
                .collect::<Result<_, String>>()?;
            state.panels.push(SheetPlanarPatch {
                id,
                frame,
                region: SheetRegion { loops },
            });
        }
    }
    state.shape_generation.clear();
    Ok(state)
}

/// The material regions of a shape's faces on the front plane of a chart
/// (`front` its frame, `f` its front-to-back direction), in the chart's
/// coordinates; each face's loops on their own (faces of one plane may
/// share edges). `made` gets each generated curve's number with the edge it
/// was read from.
fn front_outline<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    faces: &[(Vec<String>, crate::datum::SurfaceGeometry)],
    shape: &K::Shape,
    front: &crate::profile::SketchFrame,
    f: V3,
    slot: &mut u32,
    made: &mut Vec<(u32, Curve3)>,
) -> Result<Vec<MaterialRegion>, Failure> {
    let mut outline = Vec::new();
    for (names, surface) in faces {
        let crate::datum::SurfaceGeometry::Plane { origin, normal } = surface else {
            continue;
        };
        if dot(*normal, f).abs() < 1.0 - 1e-9
            || dot(sub(*origin, front.origin), f).abs() > RECOGNITION
        {
            continue;
        }
        let Some(name) = names.first() else {
            continue;
        };
        // A thickness wall of another domain lying in this plane (the end
        // faces of a box's side flanges in the plane of its end wall's
        // surface, mitcad#280) is no material of the plane's surface.
        if matches!(
            super::pick::parse_face(name),
            Some(super::pick::PickedFace::Wall(..))
        ) {
            continue;
        }
        let name: crate::topo::TopoName = name.parse().map_err(|_| {
            crate::notice::FeatureError::new("a face of the result has no usable name")
                .with_detail(format!("the result's face {name} has no usable name"))
                .text()
        })?;
        let edges = kernel(ctx.kernel.curves_of(shape, &name))?;
        let mut curves = Vec::new();
        for curve in &edges {
            curves.push(planar_curve(curve, front)?);
        }
        let mut numbers = Vec::new();
        outline.extend(numbered_regions(ctx.uid, slot, curves, &mut numbers)?);
        made.extend(
            numbers
                .into_iter()
                .map(|(number, edge)| (number, edges[edge].clone())),
        );
    }
    Ok(outline)
}

/// The face of `edge` beside a front or back of the sheet; None for an edge
/// between two such surfaces or on none.
fn beside_surface(edge: &crate::topo::EdgeName) -> Option<&crate::topo::FaceName> {
    use super::pick::{PickedFace, parse_face};
    let is_surface = |face: &crate::topo::FaceName| {
        matches!(parse_face(&face.to_string()), Some(PickedFace::Surface(_)))
    };
    let [a, b] = edge.faces();
    match (is_surface(a), is_surface(b)) {
        (true, false) => Some(b),
        (false, true) => Some(a),
        _ => None,
    }
}

/// Whether `face` is a wall the sheet itself names by a curve.
fn is_sheet_wall(face: &crate::topo::FaceName) -> bool {
    matches!(
        super::pick::parse_face(&face.to_string()),
        Some(super::pick::PickedFace::Wall(..))
    )
}

/// Records in the re-derived `state` which wall of the feature's result
/// `shape` each curve the feature gave the sheet was read from
/// (mitcad#7447): the other face of the edge on the sheet's surface, `made`
/// each curve's number with that edge. A sheet feature that builds the
/// sheet again names the wall by the curve, and references find it by
/// either name (`features/cut_walls.rs`). Nothing where the kernel does not
/// list its edges: the names are then found as before. (A cut across a
/// bend: [`bend_walls`].)
fn keep_cut_walls<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    shape: &K::Shape,
    state: &mut SheetState,
    made: &[(u32, Curve3)],
) {
    use crate::topo::TopoName;
    let mut curves: Vec<(SheetDomainRef, u32)> = state
        .charts
        .iter()
        .flat_map(|patch| {
            patch
                .regions
                .iter()
                .flat_map(|r| &r.loops)
                .flat_map(|l| &l.edges)
                .filter_map(|edge| match edge.piece.curve {
                    SheetCurveId::Generated { feature, slot } if feature == ctx.uid => {
                        Some((patch.domain, slot))
                    }
                    _ => None,
                })
        })
        .collect();
    curves.sort_unstable();
    curves.dedup();
    if curves.is_empty() {
        return;
    }
    let Ok(edges) = ctx.kernel.named_edge_curves(shape) else {
        return;
    };
    // The edges by where their curves lie: a perforated sheet has thousands.
    let place = |curve: &Curve3| -> [u64; 3] {
        let point = match curve {
            Curve3::Point(p) => *p,
            Curve3::Line { start, .. } => *start,
            Curve3::Conic { center, .. } | Curve3::Helix { center, .. } => *center,
            Curve3::BSpline { poles, .. } => poles.first().copied().unwrap_or_default(),
        };
        point.map(f64::to_bits)
    };
    let mut at: std::collections::BTreeMap<[u64; 3], Vec<usize>> =
        std::collections::BTreeMap::new();
    for (i, (_, curve)) in edges.iter().enumerate() {
        at.entry(place(curve)).or_default().push(i);
    }
    let read: std::collections::BTreeMap<u32, &Curve3> =
        made.iter().map(|(slot, curve)| (*slot, curve)).collect();
    for (domain, slot) in curves {
        let Some(curve) = read.get(&slot).copied() else {
            continue;
        };
        let mut walls = at
            .get(&place(curve))
            .into_iter()
            .flatten()
            .filter(|&&i| edges[i].1 == *curve)
            .filter_map(|&i| match &edges[i].0 {
                TopoName::Edge(edge) => beside_surface(edge),
                _ => None,
            });
        // One edge, or none is told.
        if let (Some(wall), None) = (walls.next(), walls.next())
            && !is_sheet_wall(wall)
        {
            state.cut_walls.push(CutWall {
                domain,
                curve: SheetCurveId::Generated {
                    feature: ctx.uid,
                    slot,
                },
                face: wall.clone(),
                copy: None,
                of: None,
            });
        }
    }
}

/// A model-space edge on a chart's plane in the chart's coordinates.
pub(crate) fn planar_curve(
    curve: &Curve3,
    frame: &crate::profile::SketchFrame,
) -> Result<SegmentGeometry, String> {
    let at = |p: V3| {
        let d = sub(p, frame.origin);
        [dot(d, frame.x_axis), dot(d, frame.y_axis)]
    };
    let vector = |v: V3| [dot(v, frame.x_axis), dot(v, frame.y_axis)];
    Ok(match curve {
        Curve3::Point(_) => return Err("a face's boundary has a degenerate edge".into()),
        Curve3::Helix { .. } => return Err("a face's boundary has a helical edge".into()),
        Curve3::Line { start, end } => SegmentGeometry::Line {
            start: at(*start),
            end: at(*end),
        },
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            start,
            end,
            closed,
        } => {
            let u = vector(*x_axis);
            let rotation = u[1].atan2(u[0]);
            // A conic seen from the other side runs the other way.
            let same = dot(*normal, frame.normal()) > 0.0;
            let (a, b) = if same {
                (*start, *end)
            } else {
                (-*end, -*start)
            };
            let c = at(*center);
            if (major - minor).abs() <= RECOGNITION {
                if *closed {
                    SegmentGeometry::Circle {
                        center: c,
                        radius: *major,
                        start: 0.0,
                    }
                } else {
                    SegmentGeometry::Arc {
                        center: c,
                        radius: *major,
                        start_angle: rotation + a,
                        end_angle: rotation + b,
                    }
                }
            } else if *closed {
                SegmentGeometry::Ellipse {
                    center: c,
                    major_radius: *major,
                    minor_radius: *minor,
                    rotation,
                }
            } else {
                // From parameters a whole number of turns on, from 0
                // (mitcad#3088, as `mapped_regions` keeps them).
                let turns = (a / std::f64::consts::TAU).floor() * std::f64::consts::TAU;
                SegmentGeometry::EllipseArc {
                    center: c,
                    major_radius: *major,
                    minor_radius: *minor,
                    rotation,
                    start_angle: a - turns,
                    end_angle: b - turns,
                }
            }
        }
        Curve3::BSpline {
            degree,
            poles,
            weights,
            knots,
        } => {
            let mut distinct: Vec<f64> = Vec::new();
            let mut multiplicities: Vec<u32> = Vec::new();
            for k in knots {
                match distinct.last() {
                    Some(last) if (k - last).abs() <= 1e-12 => {
                        *multiplicities.last_mut().expect("paired") += 1;
                    }
                    _ => {
                        distinct.push(*k);
                        multiplicities.push(1);
                    }
                }
            }
            let spline = SegmentGeometry::BSpline {
                degree: *degree,
                poles: poles.iter().map(|p| at(*p)).collect(),
                weights: weights.clone(),
                knots: distinct,
                multiplicities,
                periodic: false,
            };
            // The sheet construction gives its straight and circular walls
            // spline edges: they are lines and arcs again in the chart.
            exact_form(spline)?
        }
    })
}

/// A spline that is a straight segment or a circular arc (within 1e-9 mm
/// at every sample) as that line or arc; otherwise the spline.
fn exact_form(spline: SegmentGeometry) -> Result<SegmentGeometry, String> {
    let curve = BoundedCurve2::from_geometry(spline.clone())?;
    let samples: Vec<[f64; 2]> = (0..=32)
        .map(|k| {
            curve.point(
                curve.range.first + (curve.range.last - curve.range.first) * f64::from(k) / 32.0,
            )
        })
        .collect::<Result<_, _>>()?;
    let (a, b) = (samples[0], samples[32]);
    let d = crate::sketch::geometry::dist(a, b);
    let off_line =
        |p: [f64; 2]| ((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])).abs() / d;
    if d > RECOGNITION && samples.iter().all(|p| off_line(*p) <= 1e-9) {
        return Ok(SegmentGeometry::Line { start: a, end: b });
    }
    // The circle through the ends and the middle.
    let m = samples[16];
    let (ax, ay, bx, by, cx, cy) = (a[0], a[1], m[0], m[1], b[0], b[1]);
    let det = 2.0 * (ax * (by - cy) + bx * (cy - ay) + cx * (ay - by));
    if det.abs() > 1e-12 {
        let sq = |x: f64, y: f64| x * x + y * y;
        let center = [
            (sq(ax, ay) * (by - cy) + sq(bx, by) * (cy - ay) + sq(cx, cy) * (ay - by)) / det,
            (sq(ax, ay) * (cx - bx) + sq(bx, by) * (ax - cx) + sq(cx, cy) * (bx - ax)) / det,
        ];
        let radius = crate::sketch::geometry::dist(center, a);
        if samples
            .iter()
            .all(|p| (crate::sketch::geometry::dist(center, *p) - radius).abs() <= 1e-9)
        {
            let angle = |p: [f64; 2]| (p[1] - center[1]).atan2(p[0] - center[0]);
            // Counter-clockwise from start to end through the middle.
            let ccw = (m[0] - a[0]) * (b[1] - a[1]) - (m[1] - a[1]) * (b[0] - a[0]) > 0.0;
            let (s, e) = if ccw { (a, b) } else { (b, a) };
            let start_angle = angle(s);
            let mut end_angle = angle(e);
            while end_angle <= start_angle {
                end_angle += std::f64::consts::TAU;
            }
            return Ok(SegmentGeometry::Arc {
                center,
                radius,
                start_angle,
                end_angle,
            });
        }
    }
    Ok(spline)
}

/// The material regions bounded by a plane's face edges: the edges chained
/// into closed loops, each loop an exterior or a hole by how many others
/// contain it. Every edge gets a generated identity of the feature.
#[doc(hidden)]
pub fn regions(
    feature: FeatureUid,
    slot: &mut u32,
    curves: Vec<SegmentGeometry>,
) -> Result<Vec<MaterialRegion>, String> {
    numbered_regions(feature, slot, curves, &mut Vec::new())
}

/// [`regions`], which also gives in `numbers` the number of each edge's
/// generated curve with the edge's index in `curves` (mitcad#7447).
fn numbered_regions(
    feature: FeatureUid,
    slot: &mut u32,
    curves: Vec<SegmentGeometry>,
    numbers: &mut Vec<(u32, usize)>,
) -> Result<Vec<MaterialRegion>, String> {
    let mut edges = Vec::new();
    for geometry in curves {
        let bounded = BoundedCurve2::from_geometry(geometry.clone())?;
        let ends = bounded.ends()?;
        edges.push((geometry, ends));
    }
    // Chain the edges by their ends (closed curves are loops of their own).
    let mut used = vec![false; edges.len()];
    let mut loops: Vec<Vec<SegmentGeometry>> = Vec::new();
    // The index in `curves` of each loop's edges.
    let mut sources: Vec<Vec<usize>> = Vec::new();
    for first in 0..edges.len() {
        if used[first] {
            continue;
        }
        used[first] = true;
        let (start, mut end) = edges[first].1;
        let mut chain = vec![edges[first].0.clone()];
        let mut source = vec![first];
        // An edge no longer than the chaining tolerance (a joint bridging
        // a cut's end a few nanometres off the chart's boundary, mitcad#5373)
        // is taken first where it touches the chain's end, also where the
        // chain closes without it: left out, it would be a loop of no area.
        let short =
            |k: usize| crate::sketch::geometry::dist(edges[k].1.0, edges[k].1.1) <= RECOGNITION;
        loop {
            let closed = crate::sketch::geometry::dist(start, end) <= RECOGNITION;
            let touching: Vec<usize> = (0..edges.len())
                .filter(|&k| {
                    !used[k]
                        && (crate::sketch::geometry::dist(edges[k].1.0, end) <= RECOGNITION
                            || crate::sketch::geometry::dist(edges[k].1.1, end) <= RECOGNITION)
                })
                .collect();
            let next = touching
                .iter()
                .copied()
                .find(|&k| short(k))
                .or_else(|| touching.first().copied().filter(|_| !closed));
            let Some(k) = next else {
                if closed {
                    break;
                }
                return Err("a face's boundary on the sheet's surface is not closed".into());
            };
            used[k] = true;
            end = if crate::sketch::geometry::dist(edges[k].1.0, end) <= RECOGNITION {
                edges[k].1.1
            } else {
                edges[k].1.0
            };
            chain.push(edges[k].0.clone());
            source.push(k);
        }
        loops.push(chain);
        sources.push(source);
    }
    // Nesting: a loop inside an even number of others is an exterior.
    // (Each edge sampled in the direction the chain runs it.)
    let polygon = |l: &[SegmentGeometry]| -> Result<Vec<[f64; 2]>, String> {
        let mut points: Vec<[f64; 2]> = Vec::new();
        let mut end: Option<[f64; 2]> = None;
        for g in l {
            let c = BoundedCurve2::from_geometry(g.clone())?;
            let mut samples = (0..=16)
                .map(|k| {
                    c.point(c.range.first + (c.range.last - c.range.first) * f64::from(k) / 16.0)
                })
                .collect::<Result<Vec<_>, String>>()?;
            if let Some(last) = end
                && crate::sketch::geometry::dist(last, samples[0])
                    > crate::sketch::geometry::dist(last, samples[16])
            {
                samples.reverse();
            }
            end = Some(samples[16]);
            points.extend(&samples[..16]);
        }
        Ok(points)
    };
    let polygons: Vec<Vec<[f64; 2]>> =
        loops.iter().map(|l| polygon(l)).collect::<Result<_, _>>()?;
    let inside = |p: [f64; 2], poly: &[[f64; 2]]| {
        let mut odd = false;
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            if (a[1] > p[1]) != (b[1] > p[1]) {
                let x = a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
                if p[0] < x {
                    odd = !odd;
                }
            }
        }
        odd
    };
    // A point of a loop that lies on no other loop's boundary: the middle
    // of its first edge.
    let probe = |l: &[SegmentGeometry]| -> Result<[f64; 2], String> {
        let c = BoundedCurve2::from_geometry(l[0].clone())?;
        c.point((c.range.first + c.range.last) / 2.0)
    };
    let containers: Vec<Vec<usize>> = (0..loops.len())
        .map(|i| {
            let p = probe(&loops[i])?;
            Ok((0..loops.len())
                .filter(|&j| j != i && inside(p, &polygons[j]))
                .collect())
        })
        .collect::<Result<_, String>>()?;
    let mut out = Vec::new();
    for (i, l) in loops.iter().enumerate() {
        if containers[i].len() % 2 == 1 {
            continue;
        }
        let depth = containers[i].len();
        let mut region = vec![(l.clone(), &sources[i])];
        for (j, hole) in loops.iter().enumerate() {
            if containers[j].len() == depth + 1 && containers[j].contains(&i) {
                region.push((hole.clone(), &sources[j]));
            }
        }
        let mut sheet_loops = Vec::new();
        for (l, source) in region {
            let mut segments = Vec::new();
            for (geometry, edge) in l.into_iter().zip(source) {
                numbers.push((*slot, *edge));
                segments.push(SheetSegment {
                    id: SheetCurveId::Generated {
                        feature,
                        slot: *slot,
                    },
                    geometry,
                });
                *slot += 1;
            }
            sheet_loops.push(SheetLoop { segments });
        }
        out.push(MaterialRegion::from_legacy(&SheetRegion {
            loops: sheet_loops,
        })?);
    }
    Ok(out)
}

/// A trim's result regions as tool regions: edges from the tools keep the
/// tools' identities; those from the chart get generated ones (they lie on
/// the chart's boundary and go with the removed material).
/// The regions of the result's outline that no chart holds, as tool
/// regions: their edges keep the outline's identities (generated curves of
/// the feature); those along a chart get new generated ones (they become
/// interior to the union).
fn added_regions(
    feature: FeatureUid,
    slot: &mut u32,
    regions: &[TrimRegion],
) -> Result<Vec<MaterialRegion>, String> {
    let mut out = Vec::new();
    for r in regions {
        let mut loops = Vec::new();
        for l in &r.loops {
            let mut edges = Vec::new();
            for e in &l.edges {
                let piece = e
                    .lineage
                    .iter()
                    .find_map(|s| match &s.source {
                        TrimSource::Domain { boundary } => Some(boundary.piece.clone()),
                        TrimSource::Tool { .. } => None,
                    })
                    .unwrap_or_else(|| {
                        *slot += 1;
                        CurvePieceRef {
                            curve: SheetCurveId::Generated {
                                feature,
                                slot: 1_000_000 + *slot,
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
        super::folded::develop::orient(&mut region)?;
        out.push(region);
    }
    Ok(out)
}

/// Other panels of `primary`'s plane that it now meets over a boundary, a
/// seam joining neither to it (material an ordinary feature added between
/// two walls, mitcad#2117: a Join bridging the gaps between the walls of
/// flanges side by side), are one material with it: each is united into
/// `primary` (its curves keep their identities and lineage), its chart
/// removed, and its seams, bends, open bends and gaps refer to `primary`.
fn merge_coplanar<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    mut state: SheetState,
    primary: SheetDomainRef,
) -> Result<SheetState, Failure> {
    loop {
        let Some(target) = state.charts.iter().find(|p| p.domain == primary) else {
            return Ok(state);
        };
        let embedding = target.embedding.clone();
        let count = target.regions.len();
        let joined = |a: SheetDomainRef, b: SheetDomainRef| {
            state.joins.iter().any(|p| {
                let (x, y) = (p.first.boundary.domain, p.second.boundary.domain);
                (x == a && y == b) || (x == b && y == a)
            })
        };
        let mut merged = None;
        for other in &state.charts {
            if other.domain == primary
                || !matches!(other.domain, SheetDomainRef::Panel(_))
                || joined(primary, other.domain)
            {
                continue;
            }
            let Ok(map) = planar_map(&other.embedding, &embedding) else {
                continue;
            };
            let tool = mapped_regions(&other.regions, map);
            let mut trial = state.clone();
            super::folded::copy_lineage(&mut trial.lineage, other.domain, primary, &other.regions);
            super::folded::remap_lineage(&mut trial.lineage, primary, &other.regions, map);
            super::folded::trim_with_lineage(
                ctx,
                &mut trial,
                &[primary],
                SheetTrimOperation::Union,
                &tool,
                &[Isometry2::IDENTITY],
                Some(primary),
            )?;
            let after = trial
                .charts
                .iter()
                .find(|p| p.domain == primary)
                .map_or(usize::MAX, |p| p.regions.len());
            if after < count + other.regions.len() {
                merged = Some((trial, other.domain, map));
                break;
            }
        }
        let Some((mut trial, gone, map)) = merged else {
            return Ok(state);
        };
        trial.charts.retain(|p| p.domain != gone);
        rebind_merged(&state, &mut trial, gone, primary, map)?;
        state = trial;
    }
}

/// [`merge_coplanar`] for a sheet feature that adds material to `primary`
/// in its plane (Extend, mitcad#3117).
pub(super) fn merge_coplanar_panels<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    state: SheetState,
    primary: SheetDomainRef,
) -> Result<SheetState, String> {
    merge_coplanar(ctx, state, primary).map_err(|f| match f {
        Failure::Unsupported => "the geometry kernel cannot unite the sheet's faces".into(),
        Failure::Reason(reason) => reason,
    })
}

/// The edges of material an Extrude joined in a chart's plane (`added`,
/// chart coordinates of `frame`) that lie on a curve of its profiles take
/// that sketch curve's identity, as the curves of a Face joined in the
/// plane do (mitcad#3117): a Flange on the added material's edge names the
/// sketch curve, which a recompute or an edit of the sketch keeps, not a
/// curve numbered by the order of the result's faces. A sketch curve
/// already on the sheet gets pieces after its own. Other features' added
/// material, and edges on no profile curve, keep their generated
/// identities. Returns each new identity with the generated one it
/// replaced ([`keep_old_names`]).
fn sketch_identities<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    state: &SheetState,
    frame: &crate::profile::SketchFrame,
    added: &mut [MaterialRegion],
) -> Vec<(CurvePieceRef, CurvePieceRef)> {
    let mut renamed = Vec::new();
    let Ok(entry) = ctx.feature_entry(ctx.uid) else {
        return renamed;
    };
    let crate::features::FeatureDef::Extrude(extrude) = &entry.def else {
        return renamed;
    };
    if extrude.profiles.is_empty() {
        return renamed;
    }
    let warnings = ctx.warnings.len();
    let found = crate::features::sheet::sheet_profile_regions(
        ctx,
        &extrude.profiles,
        crate::features::sheet::SplitProfile::Pieces,
    );
    ctx.warnings.truncate(warnings);
    let Ok((sketch, found)) = found else {
        return renamed;
    };
    let s = sketch.frame;
    if dot(s.normal(), frame.normal()).abs() < 1.0 - 1e-9 {
        return renamed;
    }
    let sketch_uid = extrude.profiles[0].sketch;
    let o = sub(s.origin, frame.origin);
    let to_chart = Isometry2 {
        origin: [dot(o, frame.x_axis), dot(o, frame.y_axis)],
        x_axis: [dot(s.x_axis, frame.x_axis), dot(s.x_axis, frame.y_axis)],
        y_axis: [dot(s.y_axis, frame.x_axis), dot(s.y_axis, frame.y_axis)],
    };
    // The profiles' lines, arcs and circles in the chart.
    enum Mapped {
        Line([f64; 2], [f64; 2]),
        Round([f64; 2], f64),
    }
    let mut curves = Vec::new();
    for (_, region) in &found {
        for segment in region.loops.iter().flat_map(|l| &l.segments) {
            let mapped = match segment.geometry {
                SegmentGeometry::Line { start, end } => {
                    Mapped::Line(to_chart.point(start), to_chart.point(end))
                }
                SegmentGeometry::Arc { center, radius, .. }
                | SegmentGeometry::Circle { center, radius, .. } => {
                    Mapped::Round(to_chart.point(center), radius)
                }
                _ => continue,
            };
            curves.push((segment.key.clone(), mapped));
        }
    }
    const NEAR: f64 = 1e-6;
    let on = |edge: &MaterialEdge, curve: &Mapped| -> bool {
        use crate::sketch::geometry as g2;
        match (&edge.curve.geometry, curve) {
            (SegmentGeometry::Line { .. }, Mapped::Line(a, b)) => {
                let length = g2::dist(*a, *b);
                if length <= NEAR {
                    return false;
                }
                let along = g2::unit(g2::sub(*b, *a));
                edge.curve.ends().is_ok_and(|(p, q)| {
                    [p, q].iter().all(|x| {
                        let d = g2::sub(*x, *a);
                        let t = g2::dot(d, along);
                        g2::cross(along, d).abs() <= NEAR && (-NEAR..=length + NEAR).contains(&t)
                    })
                })
            }
            (
                SegmentGeometry::Arc { center, radius, .. }
                | SegmentGeometry::Circle { center, radius, .. },
                Mapped::Round(c, r),
            ) => g2::dist(*center, *c) <= NEAR && (radius - r).abs() <= NEAR,
            _ => false,
        }
    };
    // The next free piece of each sketch curve on the sheet.
    let mut next: Vec<(SheetCurveId, u32)> = Vec::new();
    let mut take = |curve: &SheetCurveId, at_least: u32| -> u32 {
        match next.iter_mut().find(|(c, _)| c == curve) {
            Some((_, n)) => {
                *n = (*n).max(at_least);
                *n
            }
            None => {
                next.push((curve.clone(), at_least));
                at_least
            }
        }
    };
    for edge in state
        .charts
        .iter()
        .flat_map(|p| &p.regions)
        .flat_map(|r| &r.loops)
        .flat_map(|l| &l.edges)
    {
        if let SheetCurveId::Sketch { sketch, .. } = &edge.piece.curve
            && *sketch == sketch_uid
        {
            take(&edge.piece.curve, edge.piece.piece + 1);
        }
    }
    for edge in added
        .iter_mut()
        .flat_map(|r| &mut r.loops)
        .flat_map(|l| &mut l.edges)
    {
        // Only the outline's own curves: those along a chart become
        // interior to the union.
        let SheetCurveId::Generated { feature, slot } = edge.piece.curve else {
            continue;
        };
        if feature != ctx.uid || slot >= 1_000_000 {
            continue;
        }
        let found: &MaterialEdge = edge;
        let Some(key) = curves
            .iter()
            .find(|(_, curve)| on(found, curve))
            .map(|(key, _)| key.clone())
        else {
            continue;
        };
        let curve = SheetCurveId::Sketch {
            sketch: sketch_uid,
            segment: key,
        };
        let piece = take(&curve, 0);
        take(&curve, piece + 1);
        let new = CurvePieceRef { curve, piece };
        renamed.push((new.clone(), std::mem::replace(&mut edge.piece, new)));
    }
    renamed
}

/// The generated identities [`sketch_identities`] replaced stay aliases of
/// the edges that now carry the sketch curves' (`renamed`: new, old), so a
/// reference a design saved with the generated identity (a Flange on
/// material an Extrude joined, before mitcad#3117) still finds its edge.
fn keep_old_names(state: &mut SheetState, renamed: &[(CurvePieceRef, CurvePieceRef)]) {
    if renamed.is_empty() {
        return;
    }
    let mut records = Vec::new();
    for patch in &state.charts {
        for edge in patch
            .regions
            .iter()
            .flat_map(|r| &r.loops)
            .flat_map(|l| &l.edges)
        {
            for (new, old) in renamed.iter().filter(|(new, _)| *new == edge.piece) {
                records.push(CurveLineage {
                    boundary: BoundaryPieceRef {
                        domain: patch.domain,
                        piece: new.clone(),
                    },
                    curve_generation: CurveLineage::generation(&edge.curve),
                    aliases: vec![new.clone(), old.clone()],
                    sources: Vec::new(),
                });
            }
        }
    }
    state.lineage.extend(records);
}

/// The references to the panel `gone`, united into `primary` (`map`: from
/// `gone`'s chart to `primary`'s), bound to the same boundaries in
/// `primary`'s chart, found by where they lie ([`merge_coplanar`]).
fn rebind_merged(
    before: &SheetState,
    after: &mut SheetState,
    gone: SheetDomainRef,
    primary: SheetDomainRef,
    map: Isometry2,
) -> Result<(), String> {
    let old_edges: Vec<MaterialEdge> = before
        .charts
        .iter()
        .filter(|p| p.domain == gone)
        .flat_map(|p| &p.regions)
        .flat_map(|r| &r.loops)
        .flat_map(|l| &l.edges)
        .cloned()
        .collect();
    let new_edges: Vec<MaterialEdge> = after
        .charts
        .iter()
        .filter(|p| p.domain == primary)
        .flat_map(|p| &p.regions)
        .flat_map(|r| &r.loops)
        .flat_map(|l| &l.edges)
        .cloned()
        .collect();
    // The new edge holding the points `p`, `q` (primary's chart), with
    // their parameters on it.
    let found = |p: [f64; 2], q: [f64; 2]| -> Option<(MaterialEdge, f64, f64)> {
        new_edges.iter().find_map(|edge| {
            let SegmentGeometry::Line { start, end } = edge.curve.geometry else {
                return None;
            };
            let d = crate::sketch::geometry::sub(end, start);
            let len = crate::sketch::geometry::dot(d, d);
            if len <= 0.0 {
                return None;
            }
            let at = |x: [f64; 2]| {
                crate::sketch::geometry::dot(crate::sketch::geometry::sub(x, start), d) / len
            };
            let (lo, hi) = (
                edge.curve.range.first.min(edge.curve.range.last),
                edge.curve.range.first.max(edge.curve.range.last),
            );
            let on = |t: f64, x: [f64; 2]| {
                t >= lo - 1e-9
                    && t <= hi + 1e-9
                    && edge
                        .curve
                        .point(t)
                        .is_ok_and(|y| crate::sketch::geometry::dist(x, y) <= 1e3 * TOLERANCE)
            };
            let (t0, t1) = (at(p), at(q));
            (on(t0, p) && on(t1, q)).then(|| (edge.clone(), t0, t1))
        })
    };
    // The old edge of a piece over a span, its points there in primary's
    // chart.
    let old_points =
        |piece: &CurvePieceRef, span: Option<ParamSpan>| -> Option<([f64; 2], [f64; 2])> {
            let edge = old_edges.iter().find(|e| {
                &e.piece == piece
                    && span.is_none_or(|s| {
                        let (lo, hi) = (
                            e.curve.range.first.min(e.curve.range.last),
                            e.curve.range.first.max(e.curve.range.last),
                        );
                        s.first.min(s.last) >= lo - 1e-9 && s.first.max(s.last) <= hi + 1e-9
                    })
            })?;
            let span = span.unwrap_or(edge.curve.range);
            Some((
                map.point(edge.curve.point(span.first).ok()?),
                map.point(edge.curve.point(span.last).ok()?),
            ))
        };
    let lost = |what: &str| format!("the united panel lost the boundary of {what}");
    for port in &mut after.joins {
        for side in [&mut port.first, &mut port.second] {
            if side.boundary.domain != gone {
                continue;
            }
            let (p, q) =
                old_points(&side.boundary.piece, Some(side.span)).ok_or_else(|| lost("a seam"))?;
            let (edge, t0, t1) = found(p, q).ok_or_else(|| lost("a seam"))?;
            let a0 = side.axial.offset + side.axial.scale * side.span.first;
            let a1 = side.axial.offset + side.axial.scale * side.span.last;
            if (t1 - t0).abs() <= 1e-12 {
                return Err(lost("a seam"));
            }
            let scale = (a1 - a0) / (t1 - t0);
            *side = ShapePortSide {
                boundary: BoundaryPieceRef {
                    domain: primary,
                    piece: edge.piece.clone(),
                },
                span: ParamSpan {
                    first: t0,
                    last: t1,
                },
                axial: AxialMap {
                    offset: a0 - scale * t0,
                    scale,
                },
            };
        }
    }
    for bend in &mut after.bends {
        for side in [&mut bend.stationary, &mut bend.moving] {
            if side.domain != gone {
                continue;
            }
            let (p, q) = old_points(&side.piece, None).ok_or_else(|| lost("a bend"))?;
            let (edge, _, _) = found(p, q).ok_or_else(|| lost("a bend"))?;
            *side = BoundaryPieceRef {
                domain: primary,
                piece: edge.piece.clone(),
            };
        }
    }
    let (SheetDomainRef::Panel(gone_panel), SheetDomainRef::Panel(kept)) = (gone, primary) else {
        return Ok(());
    };
    for opened in &mut after.opened {
        if opened.stationary == Some(gone_panel) {
            opened.stationary = Some(kept);
        }
    }
    // A curved panel laid flat (mitcad#3393) united with material added in
    // its plane keeps its record under the panel that holds it.
    if after.opened_panels.iter().any(|o| o.panel == kept) {
        after.opened_panels.retain(|o| o.panel != gone_panel);
    } else {
        for opened in &mut after.opened_panels {
            if opened.panel == gone_panel {
                opened.panel = kept;
            }
        }
    }
    for gap in &mut after.gaps {
        for panel in &mut gap.panels {
            if *panel == gone_panel {
                *panel = kept;
            }
        }
    }
    Ok(())
}

fn settled_regions(
    feature: FeatureUid,
    slot: &mut u32,
    regions: &[TrimRegion],
) -> Result<Vec<MaterialRegion>, String> {
    let mut out = Vec::new();
    for r in regions {
        let mut loops = Vec::new();
        for l in &r.loops {
            let mut edges = Vec::new();
            for e in &l.edges {
                let piece = e
                    .lineage
                    .iter()
                    .find_map(|s| match &s.source {
                        TrimSource::Tool { piece } => Some(piece.clone()),
                        TrimSource::Domain { .. } => None,
                    })
                    .unwrap_or_else(|| {
                        *slot += 1;
                        CurvePieceRef {
                            curve: SheetCurveId::Generated {
                                feature,
                                slot: 1_000_000 + *slot,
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
        super::folded::develop::orient(&mut region)?;
        out.push(region);
    }
    Ok(out)
}

#[cfg(test)]
#[path = "rederive_tests.rs"]
mod tests;
