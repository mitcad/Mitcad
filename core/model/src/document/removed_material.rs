// SPDX-License-Identifier: MIT
//! The material a previewed cut removes (mitcad#6251): of each body it
//! changes, the body before the feature minus what the feature left of it.
//! A display marks this, and only this, as removed: the feature's tool also
//! passes through bodies the cut leaves alone (left out of its Affected
//! components, its bodies or its objects to cut).
//!
//! Worked out for a preview only and only when asked
//! ([`Document::preview_removed_material`], the `preview` request's
//! `removed_material`), never kept in the result cache. With
//! `MITCAD_LOG_TIMING` its time is a line of its own with its parts
//! ([`Times`], mitcad#6499).

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::time::{Duration, Instant};

use super::{Document, ModelError};
use crate::assembly_cut::MACHINED_HOLDER;
use crate::exchange::BodyKind;
use crate::features::{FeatureDef, OccurrencePath, Operation};
use crate::ids::{BodyUid, ComponentUid};
use crate::kernel::{BooleanOp, Kernel, KernelError};
use crate::recompute::{Change, Output, Recomputed};

/// How far apart the faces of a body and of what a cut left of it may lie
/// and still count as the same, mm ([`Kernel::removed_material`]): the cut
/// keeps them where they were, so only numerical noise lies between them.
const SLACK: f64 = 1.0e-4;

/// The removed material of a previewed feature.
#[derive(Debug, Clone)]
pub struct RemovedMaterial<S> {
    /// One entry for each body that lost material, by the body's uid.
    pub bodies: Vec<RemovedFrom<S>>,
    /// Bodies the feature changed whose removed material the kernel could
    /// not work out.
    pub unknown: Vec<BodyUid>,
}

impl<S> Default for RemovedMaterial<S> {
    fn default() -> Self {
        Self {
            bodies: Vec::new(),
            unknown: Vec::new(),
        }
    }
}

/// What one body lost.
#[derive(Debug, Clone)]
pub struct RemovedFrom<S> {
    /// The body that is cut (of a machined occurrence, mitcad#2131, the
    /// definition body its pieces stand for).
    pub body: BodyUid,
    /// The bodies whose occurrences the material belongs to: what the
    /// feature left of the body, or the body as it was when nothing is
    /// left.
    pub shown: Vec<BodyUid>,
    /// The one occurrence it was machined in (mitcad#2131); None when every
    /// occurrence of the body lost the material.
    pub occurrence: Option<OccurrencePath>,
    /// The material, in the coordinates of the body's component.
    pub shape: S,
    /// Its volume (mm³), for a surface body its area (mm²); None when the
    /// kernel does not measure.
    pub amount: Option<f64>,
}

/// A body the feature changed: the shapes it had and those left of it, by
/// the uids that show them.
struct Changed<S> {
    body: BodyUid,
    occurrence: Option<OccurrencePath>,
    before: Vec<(BodyUid, S)>,
    after: Vec<(BodyUid, S)>,
    /// The tool that was cut from it, in the body's coordinates, where the
    /// feature is known to have cut it with just that ([`cutter`]).
    tool: Option<S>,
}

/// The previewed feature's changes with its name, for the timing line.
struct PreviewedChanges<S> {
    name: String,
    bodies: Vec<Changed<S>>,
}

/// One way to work out the removed material: its time, the bodies it was
/// tried on and those it gave the material of.
#[derive(Default)]
struct Way {
    time: Duration,
    tried: usize,
    gave: usize,
}

/// Where the time of the removed material goes (mitcad#6499), over the
/// bodies of one preview.
#[derive(Default)]
struct Times {
    /// Measuring the bodies before, after and what was removed.
    amounts: Duration,
    /// The body's share of the cut's tool.
    share: Way,
    /// The kernel's [`Kernel::removed_material`].
    near: Way,
    /// The cut of the whole bodies.
    whole: Way,
}

impl Times {
    /// The line on standard error with `MITCAD_LOG_TIMING`, written at once
    /// as the features' evaluation times are (mitcad#2673). A way tried on
    /// no body was not needed. (A log, no message to translate.)
    fn log(&self, name: &str, bodies: usize, all: Duration) {
        if !crate::recompute::log_timing() {
            return;
        }
        let ms = |time: Duration| time.as_secs_f64() * 1e3;
        macro_rules! stderr_line {
            ($($arg:tt)*) => {{
                let mut text = format!($($arg)*);
                text.push('\n');
                let _ = std::io::stderr().lock().write_all(text.as_bytes());
            }};
        }
        stderr_line!(
            "Timing removed material: {:.2} ms, {name}, {bodies} bodies: amounts {:.2} ms, \
             share of the tool {:.2} ms (gave {} of {}), around the changed faces {:.2} ms \
             (gave {} of {}), cut of the whole bodies {:.2} ms (gave {} of {})",
            ms(all),
            ms(self.amounts),
            ms(self.share.time),
            self.share.gave,
            self.share.tried,
            ms(self.near.time),
            self.near.gave,
            self.near.tried,
            ms(self.whole.time),
            self.whole.gave,
            self.whole.tried,
        );
    }
}

impl Way {
    /// Runs `work` on one more body, timed.
    fn tried<T>(&mut self, work: impl FnOnce() -> T) -> T {
        self.tried += 1;
        let start = Instant::now();
        let done = work();
        self.time += start.elapsed();
        done
    }
}

/// The removed material could not be worked out: a kernel error, or one
/// that does not add up. The body is reported as unknown, without a reason:
/// the preview itself is fine.
struct NotWorkedOut;

impl From<KernelError> for NotWorkedOut {
    fn from(_: KernelError) -> Self {
        Self
    }
}

impl<K: Kernel> Document<K> {
    /// Works out what the previewed feature removes, of each body it
    /// changes, in every occurrence it may change; None without a preview
    /// or when the feature failed. The preview stays as it is; a
    /// cancellation drops it, as one of the preview itself does.
    pub fn preview_removed_material(
        &mut self,
    ) -> Result<Option<&RemovedMaterial<K::Shape>>, ModelError> {
        let start = Instant::now();
        let Some(changed) = self.previewed_changes()? else {
            return Ok(None);
        };
        let mut times = Times::default();
        let bodies = changed.bodies.len();
        let mut removed = RemovedMaterial::default();
        for change in changed.bodies {
            // Inside the monitor's scope, as an evaluation (mitcad#8156): a
            // Boolean or a measurement here that does not end is given up on
            // a cancel. Outside it nothing told the kernel of the cancel,
            // and a Hole's preview held the model for good.
            let mut work = || lost(&self.kernel, &change, &mut times);
            let found = match self.monitor() {
                Some(monitor) => self.kernel.interruptible(monitor, work),
                None => work(),
            };
            match found {
                Ok(Some(from)) => removed.bodies.push(from),
                Ok(None) => {}
                Err(NotWorkedOut) => removed.unknown.push(change.body),
            }
            if self.monitor().is_some_and(|m| m.is_cancelled()) {
                self.clear_preview();
                return Err(ModelError::Cancelled);
            }
        }
        times.log(&changed.name, bodies, start.elapsed());
        let Some(preview) = &mut self.preview else {
            return Ok(None);
        };
        preview.removed = Some(removed);
        Ok(preview.removed.as_ref())
    }

    /// The shape of entry `index` of what [`Self::preview_removed_material`]
    /// found.
    pub fn preview_removed_shape(&self, index: usize) -> Option<&K::Shape> {
        let removed = self.preview.as_ref()?.removed.as_ref()?;
        removed.bodies.get(index).map(|from| &from.shape)
    }

    /// The bodies the previewed feature changed, against the design just
    /// before it.
    fn previewed_changes(&mut self) -> Result<Option<PreviewedChanges<K::Shape>>, ModelError> {
        let Some(preview) = &self.preview else {
            return Ok(None);
        };
        let uid = preview.uid;
        let Some(output) = preview
            .result
            .result(uid)
            .filter(|r| r.status.is_ok())
            .and_then(|r| r.output.clone())
        else {
            return Ok(None);
        };
        let Some(entry) = preview.state.entry(uid) else {
            return Ok(None);
        };
        let name = entry.name.clone();
        // A Combine takes its tools away: they are the cutter, not what is
        // cut.
        let consumed: BTreeSet<BodyUid> = match &entry.def {
            FeatureDef::Combine(combine) => combine.tool_bodies().collect(),
            _ => BTreeSet::new(),
        };
        let cutter = cutter(&entry.def, entry.component, &output);
        let Some(position) = preview.state.features.iter().position(|f| f.uid == uid) else {
            return Ok(None);
        };
        // The marker stands just before the feature while it is added or
        // edited in an editor; a preview from elsewhere may stand later.
        if self.state.marker == position {
            let bodies = changes(&output, &self.result, &consumed, cutter.as_ref());
            return Ok(Some(PreviewedChanges { name, bodies }));
        }
        let mut state = preview.state.clone();
        state.marker = position;
        let before = self.compute(&state)?;
        let bodies = changes(&output, &before, &consumed, cutter.as_ref());
        Ok(Some(PreviewedChanges { name, bodies }))
    }
}

/// What a feature cut the bodies of its own component with.
struct Cutter<S> {
    component: ComponentUid,
    tool: S,
}

/// The tool of an Extrude or Revolve that cuts, or of a Hole: it takes just
/// that, as it is, from the bodies of its own component (`apply_operation`
/// and `CutScope::apply`, whose own component is cut in the feature's
/// coordinates). None for the other features and for a hole whose thread
/// takes material too (`HoleDef::evaluate`: modelled, tapering or with an
/// undercut); a Combine's tools are bodies.
fn cutter<S: Clone>(
    def: &FeatureDef,
    component: ComponentUid,
    output: &Output<S>,
) -> Option<Cutter<S>> {
    let cuts = match def {
        FeatureDef::Extrude(extrude) => extrude.operation == Operation::Cut && !extrude.surface,
        FeatureDef::Revolve(revolve) => revolve.operation == Operation::Cut && !revolve.surface,
        FeatureDef::Hole(hole) => !hole
            .thread
            .as_ref()
            .is_some_and(|t| t.modeled || t.tapers() || t.undercut.is_some()),
        _ => false,
    };
    let own_frame = def
        .active_cut_scope()
        .is_none_or(|scope| scope.context.component == component);
    let tool = output.tool.as_ref().filter(|_| cuts && own_frame)?.clone();
    Some(Cutter { component, tool })
}

/// What `output` did to the bodies of `before`, by the body changed;
/// `cutter` is the tool it cut its own component's bodies with, if known.
fn changes<S: Clone>(
    output: &Output<S>,
    before: &Recomputed<S>,
    consumed: &BTreeSet<BodyUid>,
    cutter: Option<&Cutter<S>>,
) -> Vec<Changed<S>> {
    let was = |uid: &BodyUid| before.bodies.get(uid).map(|b| (*uid, b.value.clone()));
    let mut out = Vec::new();
    // The occurrences it machined in this assembly only (mitcad#2131):
    // each its own pieces, those an earlier cut left there included. An
    // earlier piece it did not reach is on both sides, and is no change.
    let mut pieces: BTreeSet<BodyUid> = BTreeSet::new();
    for change in &output.machined {
        let earlier = before
            .machined
            .at(&change.occurrence.0)
            .and_then(|m| m.replaced.get(&change.replaces))
            .cloned()
            .unwrap_or_else(|| vec![change.replaces]);
        pieces.extend(change.pieces.iter().chain(&earlier));
        out.push(Changed {
            body: change.replaces,
            occurrence: Some(change.occurrence.clone()),
            before: earlier
                .iter()
                .filter(|uid| !change.pieces.contains(uid))
                .filter_map(was)
                .collect(),
            after: change
                .pieces
                .iter()
                .filter(|uid| !earlier.contains(uid))
                .filter_map(|uid| output_shape(output, *uid).map(|shape| (*uid, shape)))
                .collect(),
            tool: None,
        });
    }
    // The other bodies, each with the pieces the feature made of it.
    let mut bodies: BTreeMap<BodyUid, Vec<(BodyUid, S)>> = BTreeMap::new();
    for change in output.changes.iter() {
        match change {
            Change::Set(uid, shape) => {
                let from = if before.bodies.contains_key(uid) {
                    Some(*uid)
                } else {
                    output.made_from.get(uid).copied()
                };
                let machined =
                    pieces.contains(uid) || output.owners.get(uid) == Some(&MACHINED_HOLDER);
                if let Some(from) = from.filter(|_| !machined) {
                    bodies
                        .entry(from)
                        .or_default()
                        .push((*uid, shape.value.clone()));
                }
            }
            Change::Remove(uid) => {
                if !pieces.contains(uid) && !consumed.contains(uid) {
                    bodies.entry(*uid).or_default();
                }
            }
        }
    }
    for (body, after) in bodies {
        if let Some(shape) = was(&body) {
            // Another component's body is cut where its occurrence is, and
            // sheet metal may be left with walls square to the sheet
            // (`sheet::adapt`): not with the tool as it is.
            let tool = cutter.filter(|cutter| {
                after.iter().all(|(uid, _)| {
                    !output.sheets.contains_key(uid)
                        && output
                            .owners
                            .get(uid)
                            .is_none_or(|owner| *owner == cutter.component)
                })
            });
            out.push(Changed {
                body,
                occurrence: None,
                before: vec![shape],
                after,
                tool: tool.map(|cutter| cutter.tool.clone()),
            });
        }
    }
    out
}

/// The shape the feature gave the body.
fn output_shape<S: Clone>(output: &Output<S>, body: BodyUid) -> Option<S> {
    output.changes.iter().find_map(|change| match change {
        Change::Set(uid, shape) if *uid == body => Some(shape.value.clone()),
        _ => None,
    })
}

/// What a changed body lost: None when it lost nothing.
fn lost<K: Kernel>(
    kernel: &K,
    change: &Changed<K::Shape>,
    times: &mut Times,
) -> Result<Option<RemovedFrom<K::Shape>>, NotWorkedOut> {
    let before: Vec<K::Shape> = change.before.iter().map(|(_, s)| s.clone()).collect();
    let after: Vec<K::Shape> = change.after.iter().map(|(_, s)| s.clone()).collect();
    let pieces = minus(kernel, &before, &after, change.tool.as_ref(), times)?;
    let shape = match pieces.as_slice() {
        [] => return Ok(None),
        [one] => one.clone(),
        several => kernel.compound(several)?,
    };
    let shown = if change.after.is_empty() {
        &change.before
    } else {
        &change.after
    };
    Ok(Some(RemovedFrom {
        body: change.body,
        shown: shown.iter().map(|(uid, _)| *uid).collect(),
        occurrence: change.occurrence.clone(),
        amount: times.amount(kernel, &pieces),
        shape,
    }))
}

/// The material of `before` that `after` lacks, as pieces.
///
/// Where the bodies were cut with `tool` as it is, it is what they share
/// with the tool (mitcad#6499): only the faces near the tool meet it, where
/// the body before and after the cut share all their other faces, which a
/// boolean of the two intersects pair by pair (a rebate all round the
/// opening of a frame with 772 outline walls, whose changed faces' boxes
/// hold most of the body). Otherwise it is worked out around the faces
/// where the two differ
/// ([`Kernel::removed_material`]), and with the whole bodies' cut where the
/// kernel has no such operation or its result does not add up. Each computes
/// the same material from the same bodies; the amounts before, after and
/// removed tell whether it is right, and one that is not is an error.
fn minus<K: Kernel>(
    kernel: &K,
    before: &[K::Shape],
    after: &[K::Shape],
    tool: Option<&K::Shape>,
    times: &mut Times,
) -> Result<Vec<K::Shape>, NotWorkedOut> {
    // Nothing is left: it is the bodies as they were.
    if after.is_empty() {
        return Ok(before.to_vec());
    }
    let had = times.amount(kernel, before);
    let gone = had
        .zip(times.amount(kernel, after))
        .map(|(had, has)| had - has);
    // The rounding of the amounts: of a small cut's own, and of the body's.
    let rounding = had.zip(gone).map_or(0.0, |(had, gone)| {
        (1.0e-5 * gone.abs()).max(1.0e-7 * had.abs()).max(1.0e-9)
    });
    // (Only where the amounts can tell.)
    if let Some((tool, gone)) = tool.zip(gone) {
        let shared = times.share.tried(|| shared(kernel, before, tool));
        if let Ok(pieces) = shared
            && let Some(removed) = times.amount(kernel, &pieces)
            && (removed - gone).abs() <= rounding
        {
            times.share.gave += 1;
            return Ok(pieces);
        }
    }
    let near = times.near.tried(|| {
        each_without(before, after, |body, left| {
            kernel.removed_material(body, left, SLACK)
        })
    });
    if let Ok(pieces) = near {
        let right = match (gone, times.amount(kernel, &pieces)) {
            (Some(gone), Some(removed)) => (removed - gone).abs() <= rounding,
            _ => true,
        };
        if right {
            times.near.gave += 1;
            return Ok(pieces);
        }
    }
    let pieces = times.whole.tried(|| {
        each_without(before, after, |body, left| {
            let cut = kernel.boolean(BooleanOp::Cut, &[body], left)?;
            Ok(if cut.touched.first() == Some(&true) {
                cut.pieces.into_iter().map(|p| p.shape).collect()
            } else {
                vec![body.clone()]
            })
        })
    })?;
    match (gone, times.amount(kernel, &pieces)) {
        // (A feature that also adds material removes more than the amounts
        // differ by.)
        (Some(gone), Some(removed)) if removed < gone - rounding => Err(NotWorkedOut),
        _ => {
            times.whole.gave += 1;
            Ok(pieces)
        }
    }
}

/// What the bodies share with the tool; a body it does not reach shares
/// nothing.
fn shared<K: Kernel>(
    kernel: &K,
    bodies: &[K::Shape],
    tool: &K::Shape,
) -> Result<Vec<K::Shape>, KernelError> {
    let mut pieces = Vec::new();
    for body in bodies {
        let common = kernel.boolean(BooleanOp::Intersect, &[body], tool)?;
        pieces.extend(common.pieces.into_iter().map(|piece| piece.shape));
    }
    Ok(pieces)
}

/// Each of `before` without each of `after`, by `cut`.
fn each_without<S: Clone>(
    before: &[S],
    after: &[S],
    cut: impl Fn(&S, &S) -> Result<Vec<S>, KernelError>,
) -> Result<Vec<S>, KernelError> {
    let mut pieces = before.to_vec();
    for left in after {
        let mut next = Vec::with_capacity(pieces.len());
        for piece in &pieces {
            next.extend(cut(piece, left)?);
        }
        pieces = next;
    }
    Ok(pieces)
}

impl Times {
    /// [`amount`], timed.
    fn amount<K: Kernel>(&mut self, kernel: &K, shapes: &[K::Shape]) -> Option<f64> {
        let start = Instant::now();
        let measured = amount(kernel, shapes);
        self.amounts += start.elapsed();
        measured
    }
}

/// The volume of the shapes together, of surface bodies their area; None
/// when the kernel does not measure one of them.
fn amount<K: Kernel>(kernel: &K, shapes: &[K::Shape]) -> Option<f64> {
    shapes
        .iter()
        .map(|shape| {
            let measured = kernel.mass_properties(shape).ok()?;
            Some(match kernel.body_kind(shape) {
                Ok(BodyKind::Sheet) => measured.area,
                _ => measured.volume,
            })
        })
        .sum()
}
