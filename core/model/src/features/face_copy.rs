// SPDX-License-Identifier: MIT
//! The optimized compute option of a pattern or mirror of features that
//! has fillets or chamfers among them: it copies the faces the features
//! made instead of working the fillets and chamfers out again on each
//! copy.
//!
//! What the features did to a body is what lies between the body before
//! the first of them and the body after the last ([`Kernel::feature_changes`]):
//! the material they added (a boss with the roundings at its foot and on
//! its top) and the material they removed (a pocket with its chamfer),
//! each a closed solid bounded by the faces the features made. The
//! pattern moves those solids to every element, as the placed copy of a
//! feature's tool is moved (`pattern.rs`), cuts the removed ones from the
//! body and joins the added ones to it, each in one operation: the copies
//! carry the roundings' faces, no rounding is evaluated at an element (a
//! rounding that OCCT fails on at the 146th of 1078 copies of a pin is not
//! tried again there).
//!
//! A copy of added material stands on the faces under its seam (the faces
//! of the solid that lay on the body): where those faces end (a groove
//! beside the boss, the edge of a plate) the material over the part of the
//! seam that nothing lies under is left out, and a copy with nothing under
//! its seam is left out whole ([`Kernel::supported_copies`]).
//!
//! A face the features made may lie partly in the material they added and
//! partly in the material they removed (a rounding at a wall's foot that
//! runs over a face of the body before them: outside that face it bounds
//! added material, inside it removed material), a piece of it in each
//! solid. The copies' cut and join bring the two pieces back as two faces
//! on copies of one surface, which the booleans leave apart where it is a
//! rounding's rational B-spline; they are joined into the one face the
//! features made once the copies are applied
//! ([`Kernel::join_copied_pieces`], mitcad#5153), only those pieces.
//!
//! The features are taken in runs: consecutive features of the timeline
//! that no other body-changing feature separates (the boss and its two
//! roundings), one pair of bodies, before the run and after it, for each
//! body the run changes. A run whose features do not stand at the same
//! places (patterns of patterns that copy only some of them), that makes
//! or removes bodies (its changes are not a change of a body) or that
//! changes a body that did not exist before it is not a change of bodies
//! this way: [`copy_faces`] returns false and the pattern repeats the
//! features as the other compute options do.
//!
//! The copies act on the bodies the features changed; copies that touch no
//! body are left out, as Adjust leaves them out.

use super::bodies::{BodySet, apply_tool, apply_tool_strays};
use super::dressup_copies::input_shape;
use super::pattern::{Element, Placed, placed_copy, reaching};
use super::{EvalContext, Operation};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{AddedMaterial, Kernel, KernelError};
use crate::recompute::{Change, FeatureResult};
use crate::transform::{Instance, Transform};
use std::time::Instant;

type Steps = Vec<(Transform, Instance)>;

/// A line of the trace ([`tracing`]) about the copied faces: the material
/// the features added and removed and what each step did to the body
/// (mitcad#4761: a pattern of a rounding whose copies were off). Its
/// arguments are worked out only when `on`.
macro_rules! trace {
    ($on:expr, $ctx:expr, $($arg:tt)*) => {
        if $on {
            eprintln!("face-copy: pattern {} {}", $ctx.uid, format_args!($($arg)*));
        }
    };
}

/// Copies the faces of the features at `places` to `elements`; false
/// (the bodies untouched) when the features are not a change of bodies
/// this way (see the module).
pub(super) fn copy_faces<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    set: &mut BodySet<K::Shape>,
    places: &[&Placed],
    elements: &[Element],
) -> Result<bool, String> {
    if elements.is_empty() {
        return Ok(false);
    }
    let history = ctx.env.history;
    // The features the places stand for, by their place in the timeline.
    let mut features: Vec<(usize, FeatureUid)> = Vec::new();
    for place in places {
        if features.iter().any(|(_, f)| *f == place.feature) {
            continue;
        }
        let Some(at) = history.iter().position(|r| r.uid == place.feature) else {
            return Ok(false);
        };
        // (The read, and the error of a feature that is suppressed or
        // failed.)
        ctx.feature_changed_bodies(place.feature)?;
        features.push((at, place.feature));
    }
    features.sort_unstable();
    let steps_of = |uid: FeatureUid| -> Vec<&Steps> {
        places
            .iter()
            .filter(|p| p.feature == uid)
            .map(|p| &p.steps)
            .collect()
    };

    // Runs of features with no body-changing feature of another kind
    // between them.
    let seeds: Vec<usize> = features.iter().map(|(at, _)| *at).collect();
    let mut runs: Vec<Vec<usize>> = Vec::new();
    for &at in &seeds {
        match runs.last_mut() {
            Some(run) if !separated(history, &seeds, run[run.len() - 1], at) => run.push(at),
            _ => runs.push(vec![at]),
        }
    }

    // What each run changed, before anything is applied.
    let mut changes = Vec::new();
    for run in &runs {
        let first_places = steps_of(history[run[0]].uid);
        if run
            .iter()
            .any(|at| steps_of(history[*at].uid) != first_places)
        {
            return Ok(false);
        }
        let mut bodies: Vec<BodyUid> = Vec::new();
        for at in run {
            let Some(output) = &history[*at].output else {
                return Ok(false);
            };
            for change in &output.changes {
                match change {
                    Change::Set(body, _) if !bodies.contains(body) => bodies.push(*body),
                    Change::Set(..) => {}
                    Change::Remove(_) => return Ok(false),
                }
            }
        }
        for body in bodies {
            let sets = |at: &&usize| history[**at].shape_set(body).is_some();
            let (Some(first), Some(last)) = (run.iter().find(sets), run.iter().rev().find(sets))
            else {
                return Ok(false);
            };
            let Some(before) = input_shape(ctx, history[*first].uid, body) else {
                return Ok(false);
            };
            let Some(after) = history[*last].shape_set(body) else {
                return Ok(false);
            };
            let started = Instant::now();
            let found = ctx
                .kernel
                .feature_changes(&before, after)
                .map_err(|e| e.to_string())?;
            changes.push((
                body,
                first_places.clone(),
                found,
                started.elapsed().as_secs_f64(),
            ));
        }
    }

    // The copies: the removed material cut from the body, then the added
    // material, the parts of it that stand on the body, joined to it.
    let mut reached = false;
    for (body, stepsets, found, found_in) in &changes {
        let traced = tracing();
        trace!(
            traced,
            ctx, "body {body}: the features' changes found in {found_in:.3} s",
        );
        trace!(
            traced,
            ctx,
            "body {body}: added {:?} mm3 (with a seam: {:?}), removed {:?} mm3, {} places x {} elements",
            volumes(ctx, found.added.iter().map(|a| &a.solid)),
            found
                .added
                .iter()
                .map(|a| a.seam.is_some())
                .collect::<Vec<_>>(),
            volumes(ctx, found.removed.iter()),
            stepsets.len(),
            elements.len()
        );
        let started = Instant::now();
        let removed = copies(ctx, &found.removed, stepsets, elements)?;
        let placed_in = started.elapsed().as_secs_f64();
        if traced {
            trace_copies(ctx, set.get(*body), &removed, stepsets, elements);
        }
        let all = removed.len();
        let started = Instant::now();
        let removed = reaching(ctx, set, &[*body], removed);
        let reached_in = started.elapsed().as_secs_f64();
        trace!(
            traced,
            ctx,
            "removed copies reaching the body: {} of {all}, {:?} mm3 (placed in {placed_in:.3} s, \
             found reaching in {reached_in:.3} s)",
            removed.len(),
            volumes(ctx, removed.iter())
        );
        // The copies applied, for the pieces of one face they split.
        let mut tools = Vec::new();
        let started = Instant::now();
        if let Some(tool) = united(ctx, removed)? {
            let united_in = started.elapsed().as_secs_f64();
            let before = traced.then(|| volumes(ctx, set.get(*body)));
            let started = Instant::now();
            reached |= apply_tool(ctx, set, Operation::Cut, &[*body], &tool)?;
            let cut_in = started.elapsed().as_secs_f64();
            trace!(
                traced,
                ctx,
                "cut of {:?} mm3: body {before:?} -> {:?} mm3 (the copies united in {united_in:.3} s, \
                 cut in {cut_in:.3} s)",
                volumes(ctx, std::iter::once(&tool)),
                volumes(ctx, set.get(*body))
            );
            tools.push(tool);
        }
        let mut stands = Vec::new();
        for added in &found.added {
            let placed = placed_added(ctx, set, *body, added, stepsets, elements)?;
            trace!(
                traced,
                ctx,
                "added {:?} mm3: {} of {} copies stand, {:?} mm3",
                volumes(ctx, std::iter::once(&added.solid)),
                placed.len(),
                stepsets.len() * elements.len(),
                volumes(ctx, placed.iter())
            );
            stands.extend(placed);
        }
        if let Some(tool) = united(ctx, stands)? {
            let before = traced.then(|| volumes(ctx, set.get(*body)));
            reached |= apply_tool_strays(ctx, set, Operation::Join, &[*body], &tool, false)?;
            trace!(
                traced,
                ctx,
                "join of {:?} mm3: body {before:?} -> {:?} mm3",
                volumes(ctx, std::iter::once(&tool)),
                volumes(ctx, set.get(*body))
            );
            tools.push(tool);
        }
        join_split_pieces(ctx, set, *body, &tools, traced)?;
    }
    if !reached {
        let name = ctx.feature_name(features[0].1);
        return Err(format!("no copy of the faces of {name} reaches a body"));
    }
    Ok(true)
}

/// The pieces of one face of the copies `tools` joined again in the body
/// they were applied to ([`Kernel::join_copied_pieces`], mitcad#5153): a
/// face the features made that lies partly in the material they added and
/// partly in the material they removed (a rounding at a wall's foot that
/// runs over a face of the body before them) is in a piece in each, and
/// the cut and the join bring it back as two faces where the features made
/// one. Nothing to do where the kernel cannot (the pieces stay).
fn join_split_pieces<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    set: &mut BodySet<K::Shape>,
    body: BodyUid,
    tools: &[K::Shape],
    traced: bool,
) -> Result<(), String> {
    let Some(shape) = set.get(body) else {
        return Ok(());
    };
    if tools.is_empty() {
        return Ok(());
    }
    let refs: Vec<&K::Shape> = tools.iter().collect();
    match ctx.kernel.join_copied_pieces(shape, &refs) {
        Ok(Some(joined)) => {
            let count = |s: &K::Shape| ctx.kernel.face_count(s).ok();
            trace!(
                traced,
                ctx,
                "pieces of one face of the copies joined: body {:?} -> {:?} faces",
                count(shape),
                count(&joined)
            );
            set.set(body, joined);
            Ok(())
        }
        Ok(None) | Err(KernelError::Unsupported(_)) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

/// Whether a feature that is none of the `seeds` and changes bodies lies
/// between the results at `from` and `to`.
pub(super) fn separated<S>(
    history: &[FeatureResult<S>],
    seeds: &[usize],
    from: usize,
    to: usize,
) -> bool {
    (from + 1..to).any(|at| {
        !seeds.contains(&at)
            && history[at]
                .output
                .as_ref()
                .is_some_and(|output| !output.changes.is_empty())
    })
}

/// The pieces at every place of the features and every element.
fn copies<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    pieces: &[K::Shape],
    stepsets: &[&Steps],
    elements: &[Element],
) -> Result<Vec<K::Shape>, String> {
    let mut out = Vec::with_capacity(pieces.len() * stepsets.len() * elements.len());
    for piece in pieces {
        for steps in stepsets {
            for element in elements {
                out.push(placed_copy(
                    ctx,
                    piece,
                    steps,
                    &element.transform,
                    instance(ctx, element),
                    false,
                )?);
            }
        }
    }
    Ok(out)
}

/// The parts of the copies of added material that stand on the body now.
fn placed_added<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    set: &BodySet<K::Shape>,
    body: BodyUid,
    added: &AddedMaterial<K::Shape>,
    stepsets: &[&Steps],
    elements: &[Element],
) -> Result<Vec<K::Shape>, String> {
    let mut copies: Vec<(K::Shape, Option<K::Shape>)> =
        Vec::with_capacity(stepsets.len() * elements.len());
    for steps in stepsets {
        for element in elements {
            let at = |shape: &K::Shape| {
                placed_copy(
                    ctx,
                    shape,
                    steps,
                    &element.transform,
                    instance(ctx, element),
                    false,
                )
            };
            let solid = at(&added.solid)?;
            let seam = added.seam.as_ref().map(at).transpose()?;
            copies.push((solid, seam));
        }
    }
    let shape = set
        .get(body)
        .ok_or_else(|| format!("body {body} does not exist at this point of the timeline"))?;
    let pairs: Vec<(&K::Shape, Option<&K::Shape>)> =
        copies.iter().map(|(s, m)| (s, m.as_ref())).collect();
    Ok(ctx
        .kernel
        .supported_copies(shape, &pairs)
        .map_err(|e| e.to_string())?
        .into_iter()
        .flatten()
        .collect())
}

/// The trace of each copy of removed material (mitcad#4844: a pattern
/// that removed 16.36 of the file's 46.44 mm³): where each element puts
/// the material, and how much of each copy lies inside the body before
/// the cut. A copy at an edge like the one the features rounded lies
/// wholly in the body; a copy partly outside it (placed off, or at a
/// place whose edge differs) removes only its part inside.
fn trace_copies<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    body: Option<&K::Shape>,
    removed: &[K::Shape],
    stepsets: &[&Steps],
    elements: &[Element],
) {
    for element in elements {
        trace!(
            true,
            ctx,
            "element {}: linear {:?}, translation {:?}",
            element.index,
            element.transform.linear,
            element.transform.translation
        );
    }
    let Some(body) = body else {
        trace!(true, ctx, "the body does not exist before the cut");
        return;
    };
    // (How much of each copy lies inside the body takes a boolean of the
    // copy and the whole body per copy: only under the booleans' trace, so
    // that the import's trace, which the designs test keeps, does not add
    // a boolean per copy to a pattern's time, mitcad#5000.)
    let measured = trace_on("MITCAD_BOOLEAN_TRACE");
    let inside = |shape: &K::Shape| -> Option<f64> {
        measured.then(|| {
            let mm3: f64 = ctx
                .kernel
                .boolean(crate::kernel::BooleanOp::Intersect, &[shape], body)
                .map_or(f64::NAN, |out| {
                    volumes(ctx, out.pieces.iter().map(|p| &p.shape))
                        .into_iter()
                        .sum()
                });
            (mm3 * 1e4).round() / 1e4
        })
    };
    let per_piece = stepsets.len() * elements.len();
    for (k, copy) in removed.iter().enumerate() {
        let (piece, rest) = (k / per_piece.max(1), k % per_piece.max(1));
        let (place, element) = (rest / elements.len(), rest % elements.len());
        trace!(
            true,
            ctx,
            "removed piece {piece} place {place} element {}: {:?} mm3, {:?} mm3 of it inside the body \
             (None: measured only under MITCAD_BOOLEAN_TRACE)",
            elements[element].index,
            volumes(ctx, std::iter::once(copy)),
            inside(copy)
        );
    }
}

/// Whether the copied faces are traced: with the import's trace
/// (`MITCAD_IMPORT_TRACE`) or the booleans' (`MITCAD_BOOLEAN_TRACE`).
fn tracing() -> bool {
    trace_on("MITCAD_IMPORT_TRACE") || trace_on("MITCAD_BOOLEAN_TRACE")
}

/// Whether the trace switch `key` is set (not empty, not 0).
fn trace_on(key: &str) -> bool {
    std::env::var_os(key).is_some_and(|v| !v.is_empty() && v != "0")
}

/// The volumes (mm³, to 1e-4) of shapes, for the trace; NaN where one
/// has none.
fn volumes<'s, K: Kernel>(
    ctx: &EvalContext<'_, K>,
    shapes: impl IntoIterator<Item = &'s K::Shape>,
) -> Vec<f64>
where
    K::Shape: 's,
{
    shapes
        .into_iter()
        .map(|shape| {
            ctx.kernel
                .mass_properties(shape)
                .map_or(f64::NAN, |m| (m.volume * 1e4).round() / 1e4)
        })
        .collect()
}

fn instance<K: Kernel>(ctx: &EvalContext<'_, K>, element: &Element) -> Instance {
    element.instance(ctx.uid)
}

/// The copies as one shape; None when there are none.
fn united<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    mut copies: Vec<K::Shape>,
) -> Result<Option<K::Shape>, String> {
    if copies.len() <= 1 {
        return Ok(copies.pop());
    }
    let refs: Vec<&K::Shape> = copies.iter().collect();
    ctx.kernel.unite(&refs).map(Some).map_err(|e| e.to_string())
}
