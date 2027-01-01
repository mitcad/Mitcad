// SPDX-License-Identifier: MIT
//! The operation an Extrude preview suggests (mitcad#289, mitcad#575):
//! Join when its tool touches or overlaps a visible body of the feature's
//! component, Cut when it goes into one, New Body when it touches none.
//! A tool goes into a body when it starts inside it (mitcad#4284): the
//! material just beyond the start of a side of the extrusion lies inside
//! the body, however far the tool goes on through and out of it. The app
//! asks for it with the preview (`auto_operation`, reference/solid-features.md,
//! "Extrude's automatic operation") and keeps the user's own choice.

use std::sync::{Mutex, PoisonError};

use super::{Document, ModelError, PreviewReport};
use crate::features::extrude::Operation;
use crate::features::{Extent, ExtrudeDef, FeatureDef, Side, ValueInput};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{BoundingBox, Kernel, KernelError, ToolContact};
#[allow(unused_imports)]
use crate::ops::*;
use crate::recompute::Recomputed;

/// Boxes this far apart still meet (mm): Join's contact distance with
/// room for rounding.
const BOX_SLACK: f64 = 1.0e-5;

/// How deep the start of an extrusion is sampled (mm, mitcad#4284): the
/// extrusion this long from where a side begins is the material that
/// tells whether it goes into a body. For a straight extrusion, the middle of
/// this slice sits one contact tolerance (1e-6 mm) from its start. Sampling
/// further away can cross a thin body or a gap at the start.
const START_DEPTH: f64 = 2.0e-6;

/// The operation an extrusion's tool suggests, and the bodies it works
/// on: those it goes into for Cut, those it touches for Join, none for New
/// Body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoOperation {
    pub operation: Operation,
    pub objects: Vec<BodyUid>,
}

impl AutoOperation {
    fn new_body() -> Self {
        Self {
            operation: Operation::NewBody,
            objects: Vec::new(),
        }
    }
}

/// What a preview's tool may join or cut: the bodies, and the version of
/// each one's result.
pub(crate) struct Candidates<S> {
    bodies: Vec<(BodyUid, S)>,
    versions: Vec<(BodyUid, u128)>,
}

/// The operation suggested last (mitcad#6402), of the document it was
/// suggested in: taking the suggestion previews the same extrusion with
/// that operation, and its tool would be tried against the same bodies
/// again. Kept with no shape, by the versions of what it was found from,
/// and given only where all of them are the same: the extrusion as a new
/// body (its definition, the values it read and the profiles' sketches)
/// and the bodies it was tried against, in their order.
#[derive(Default)]
struct LastOperation(Mutex<Option<FoundOperation>>);

struct FoundOperation {
    tool: u128,
    bodies: Vec<(BodyUid, u128)>,
    choice: AutoOperation,
}

impl LastOperation {
    fn found(&self, tool: u128, bodies: &[(BodyUid, u128)]) -> Option<AutoOperation> {
        let last = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        last.as_ref()
            .filter(|last| last.tool == tool && last.bodies == bodies)
            .map(|last| last.choice.clone())
    }

    fn keep(&self, tool: u128, bodies: Vec<(BodyUid, u128)>, choice: AutoOperation) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(FoundOperation {
            tool,
            bodies,
            choice,
        });
    }
}

/// The extrusion as a new body, whatever it works on: its tool.
fn plain(extrude: &ExtrudeDef<ValueInput>) -> ExtrudeDef<ValueInput> {
    let mut plain = extrude.clone();
    plain.operation = Operation::NewBody;
    plain.participants.clear();
    plain.cut_scope = None;
    // Only a cut chooses the walls it leaves in sheet metal: a new body
    // that kept the choice would be refused (mitcad#7363).
    plain.sheet_walls = None;
    plain
}

/// The document's methods of this file, an extension trait: the commands live above the model.
pub trait AutoOperationCommands<K: Kernel> {
    /// Previews an added feature as [`Document::preview_add`] does and,
    /// for an extrusion, chooses its operation from where its tool lies:
    /// the extrusion as a new body is evaluated first (the tool does not
    /// depend on the operation, and a Cut that reaches nothing fails
    /// without one), then `def` as it is, whose report is returned. None
    /// for other features and for an extrusion that makes no tool.
    fn preview_add_auto(
        &mut self,
        def: &FeatureDef<ValueInput>,
        name: Option<&str>,
    ) -> Result<(PreviewReport, Option<AutoOperation>), ModelError>;

    /// Previews an edit as [`Document::preview_edit`] does, adding the
    /// extrusion's suggested operation. Its candidates are computed strictly
    /// before the edited feature, independently of the current marker: the
    /// feature's own result and later bodies can never become its targets.
    /// Both the candidate state and the tool-only edit are temporary; the
    /// returned report and retained preview still belong to `def` as given.
    fn preview_edit_auto(
        &mut self,
        uid: FeatureUid,
        def: &FeatureDef<ValueInput>,
    ) -> Result<(PreviewReport, Option<AutoOperation>), ModelError>;

    /// As [`Self::preview_edit_auto`], with the occurrence-placing features
    /// after the edited one computed up to `through`
    /// ([`Document::preview_edit_through`], mitcad#1860).
    fn preview_edit_auto_through(
        &mut self,
        uid: FeatureUid,
        def: &FeatureDef<ValueInput>,
        through: Option<usize>,
    ) -> Result<(PreviewReport, Option<AutoOperation>), ModelError>;
}

impl<K: Kernel> AutoOperationCommands<K> for Document<K> {
    fn preview_add_auto(
        &mut self,
        def: &FeatureDef<ValueInput>,
        name: Option<&str>,
    ) -> Result<(PreviewReport, Option<AutoOperation>), ModelError> {
        let FeatureDef::Extrude(extrude) = def else {
            return Ok((self.preview_add(def, name)?, None));
        };
        let plain = plain(extrude);
        let plain_def = FeatureDef::Extrude(plain.clone());
        let report = self.preview_add(&plain_def, name)?;
        let bodies = self.auto_operation_candidates(report.uid, &self.result);
        let choice = match self.tool_operation(report.uid, &plain, bodies) {
            Ok(choice) => choice,
            Err(error) => {
                self.clear_preview();
                return Err(error);
            }
        };
        if plain_def == *def {
            return Ok((report, choice));
        }
        Ok((self.preview_add(def, name)?, choice))
    }

    fn preview_edit_auto(
        &mut self,
        uid: FeatureUid,
        def: &FeatureDef<ValueInput>,
    ) -> Result<(PreviewReport, Option<AutoOperation>), ModelError> {
        self.preview_edit_auto_through(uid, def, None)
    }

    fn preview_edit_auto_through(
        &mut self,
        uid: FeatureUid,
        def: &FeatureDef<ValueInput>,
        through: Option<usize>,
    ) -> Result<(PreviewReport, Option<AutoOperation>), ModelError> {
        let FeatureDef::Extrude(extrude) = def else {
            return Ok((self.preview_edit_through(uid, def, through)?, None));
        };
        let mut before = self.state.clone();
        before.marker = before.require(uid)?;
        let before = match self.compute(&before) {
            Ok(result) => result,
            Err(error) => {
                self.clear_preview();
                return Err(error);
            }
        };
        let plain = plain(extrude);
        let plain_def = FeatureDef::Extrude(plain.clone());
        let report = self.preview_edit_through(uid, &plain_def, through)?;
        let bodies = self.auto_operation_candidates(uid, &before);
        let choice = self.tool_operation(uid, &plain, bodies);
        // Contact queries run after recompute too. A cancellation during
        // that query must not leave a successful tool-only preview behind.
        let choice = match choice {
            Ok(_) if self.monitor().is_some_and(|monitor| monitor.is_cancelled()) => {
                Err(ModelError::Cancelled)
            }
            choice => choice,
        };
        let choice = match choice {
            Ok(choice) => choice,
            Err(error) => {
                self.clear_preview();
                return Err(error);
            }
        };
        if plain_def == *def {
            return Ok((report, choice));
        }
        match self.preview_edit_through(uid, def, through) {
            Ok(report) => Ok((report, choice)),
            Err(error) => {
                // Definition validation can fail before preview_state is
                // entered; the speculative New Body is never the preview
                // of a rejected edit.
                self.clear_preview();
                Err(error)
            }
        }
    }
}

/// This crate's own part of the methods above.
pub(crate) trait AutoOperationOps<K: Kernel> {
    /// The visible bodies of the previewed feature's component in the
    /// supplied timeline state: what its tool may join or cut.
    fn auto_operation_candidates(
        &self,
        uid: FeatureUid,
        result: &Recomputed<K::Shape>,
    ) -> Option<Candidates<K::Shape>>;

    /// The operation the previewed extrusion's tool suggests against
    /// `bodies`: Cut for those it starts inside, else Join for those it
    /// touches, else New Body. Only a cancellation and a contact test that
    /// ran out of memory are errors ([`told`]); a kernel that cannot tell
    /// suggests nothing (the default stays). The same tool
    /// against the same bodies as the last time is not tried again
    /// ([`LastOperation`]).
    fn tool_operation(
        &mut self,
        uid: FeatureUid,
        plain: &ExtrudeDef<ValueInput>,
        bodies: Option<Candidates<K::Shape>>,
    ) -> Result<Option<AutoOperation>, ModelError>;

    /// The operation `tool` suggests against `bodies`, found by the kernel's
    /// contact tests; for [`Self::tool_operation`].
    fn tried_operation(
        &mut self,
        uid: FeatureUid,
        plain: &ExtrudeDef<ValueInput>,
        tool: &K::Shape,
        bodies: &[(BodyUid, K::Shape)],
    ) -> Result<Option<AutoOperation>, ModelError>;

    /// The bodies of `touched` the extrusion starts inside (mitcad#4284):
    /// for each side, the extrusion [`START_DEPTH`] long from where that
    /// side begins ([`start_probes`]), the first of its tries that lies in
    /// the tool, has the inside of a solid in the body. Each start is
    /// evaluated in the preview's state, as the feature, with no
    /// operation.
    fn started_inside(
        &mut self,
        uid: FeatureUid,
        plain: &ExtrudeDef<ValueInput>,
        tool: &K::Shape,
        touched: &[(BodyUid, K::Shape)],
    ) -> Result<Vec<BodyUid>, ModelError>;

    /// The tool of `probe` evaluated in place of the previewed feature
    /// `uid`, in the preview's state up to it; None where it makes none. One
    /// that ran out of memory is an error (W-1034).
    fn probe_tool(
        &mut self,
        uid: FeatureUid,
        probe: ExtrudeDef<ValueInput>,
    ) -> Result<Option<K::Shape>, ModelError>;
}

impl<K: Kernel> AutoOperationOps<K> for Document<K> {
    fn auto_operation_candidates(
        &self,
        uid: FeatureUid,
        result: &Recomputed<K::Shape>,
    ) -> Option<Candidates<K::Shape>> {
        let component = self.preview.as_ref()?.state.entry(uid)?.component;
        let mut candidates = Candidates {
            bodies: Vec::new(),
            versions: Vec::new(),
        };
        for (body, shape) in result.bodies.iter() {
            let visible = self
                .state
                .body_attributes
                .get(body)
                .is_none_or(|a| a.visible);
            if visible && result.owners.get(body) == Some(&component) {
                candidates.bodies.push((*body, shape.value.clone()));
                candidates.versions.push((*body, shape.version));
            }
        }
        Some(candidates)
    }

    fn tool_operation(
        &mut self,
        uid: FeatureUid,
        plain: &ExtrudeDef<ValueInput>,
        bodies: Option<Candidates<K::Shape>>,
    ) -> Result<Option<AutoOperation>, ModelError> {
        let (Some(candidates), Some(tool)) = (bodies, self.preview_tool().cloned()) else {
            return Ok(None);
        };
        let version = self
            .preview
            .as_ref()
            .and_then(|preview| preview.result.result(uid))
            .and_then(|result| result.output.as_ref())
            .map(|output| output.version);
        let last = self.side_cache::<LastOperation>();
        if let Some(version) = version
            && let Some(choice) = last.found(version, &candidates.versions)
        {
            return Ok(Some(choice));
        }
        let choice = self.tried_operation(uid, plain, &tool, &candidates.bodies)?;
        // A contact test cut short tells nothing of the bodies it left out.
        let cancelled = self.monitor().is_some_and(|monitor| monitor.is_cancelled());
        if let (Some(version), Some(choice), false) = (version, &choice, cancelled) {
            last.keep(version, candidates.versions, choice.clone());
        }
        Ok(choice)
    }

    fn tried_operation(
        &mut self,
        uid: FeatureUid,
        plain: &ExtrudeDef<ValueInput>,
        tool: &K::Shape,
        bodies: &[(BodyUid, K::Shape)],
    ) -> Result<Option<AutoOperation>, ModelError> {
        let Some(touched) = told(touched_bodies(&self.kernel, tool, bodies))? else {
            return Ok(None);
        };
        if touched.is_empty() {
            return Ok(Some(AutoOperation::new_body()));
        }
        let inside = self.started_inside(uid, plain, tool, &touched)?;
        Ok(Some(if inside.is_empty() {
            AutoOperation {
                operation: Operation::Join,
                objects: touched.iter().map(|(body, _)| *body).collect(),
            }
        } else {
            AutoOperation {
                operation: Operation::Cut,
                objects: inside,
            }
        }))
    }

    fn started_inside(
        &mut self,
        uid: FeatureUid,
        plain: &ExtrudeDef<ValueInput>,
        tool: &K::Shape,
        touched: &[(BodyUid, K::Shape)],
    ) -> Result<Vec<BodyUid>, ModelError> {
        let mut inside = vec![false; touched.len()];
        let shapes: Vec<&K::Shape> = touched.iter().map(|(_, shape)| shape).collect();
        let Some(preview) = &self.preview else {
            return Ok(Vec::new());
        };
        let Some(FeatureDef::Extrude(resolved)) = preview.state.entry(uid).map(|entry| &entry.def)
        else {
            return Ok(Vec::new());
        };
        // Parameters and expressions have already been evaluated in this preview.
        // In particular a signed end can move the start across the sketch plane.
        let lengths = match &resolved.extent {
            Extent::Distance { distance, .. } | Extent::Symmetric { distance, .. } => {
                [Some(distance), None]
            }
            _ => resolved.two_side_distances(),
        }
        .map(|parameter| parameter.and_then(|id| preview.state.parameters.value(*id)));
        for tries in start_probes(plain, lengths) {
            for probe in tries {
                let Some(start) = self.probe_tool(uid, probe)? else {
                    continue;
                };
                // A start outside the tool is of a side that runs the
                // other way (one up to an object) or is
                // shorter than the probe.
                let in_tool = told(self.kernel.tool_contacts(&start, &[tool]))?;
                if !matches!(in_tool.as_deref(), Some([ToolContact::Inside])) {
                    continue;
                }
                if let Some(contacts) = told(self.kernel.tool_contacts(&start, &shapes))? {
                    for (flag, contact) in inside.iter_mut().zip(contacts) {
                        *flag |= contact == ToolContact::Inside;
                    }
                }
                break;
            }
        }
        Ok(touched
            .iter()
            .zip(inside)
            .filter(|(_, inside)| *inside)
            .map(|((body, _), _)| *body)
            .collect())
    }

    fn probe_tool(
        &mut self,
        uid: FeatureUid,
        probe: ExtrudeDef<ValueInput>,
    ) -> Result<Option<K::Shape>, ModelError> {
        let Some(preview) = &self.preview else {
            return Ok(None);
        };
        let mut state = preview.state.clone();
        if state
            .edit_feature_keeping(uid, &FeatureDef::Extrude(probe))
            .is_err()
        {
            return Ok(None);
        }
        let Some(position) = state.features.iter().position(|f| f.uid == uid) else {
            return Ok(None);
        };
        state.marker = position + 1;
        match self.compute(&state) {
            Ok(result) => {
                let probed = result.result(uid);
                // (An extrusion that fails is no error of the recompute's: it
                // is told by the feature's status.)
                if let Some(failure) = probed.and_then(|r| r.status.failure()) {
                    told(Err::<(), _>(KernelError::Failed(failure.text())))?;
                }
                Ok(probed
                    .and_then(|r| r.output.as_ref())
                    .and_then(|output| output.tool.clone()))
            }
            Err(ModelError::Cancelled) => Err(ModelError::Cancelled),
            // A start that does not compute tells nothing.
            Err(_) => Ok(None),
        }
    }
}

/// Whether two boxes meet, `slack` apart at most.
fn boxes_meet(a: &BoundingBox, b: &BoundingBox, slack: f64) -> bool {
    (0..3).all(|i| a.min[i] <= b.max[i] + slack && b.min[i] <= a.max[i] + slack)
}

/// The bodies the tool touches or overlaps, in their order: bounding boxes
/// first, so that only the bodies the tool's box reaches get the kernel's
/// contact test. Mesh bodies are neither joined nor cut (mitcad#399).
fn touched_bodies<K: Kernel>(
    kernel: &K,
    tool: &K::Shape,
    bodies: &[(BodyUid, K::Shape)],
) -> Result<Vec<(BodyUid, K::Shape)>, KernelError> {
    let tool_box = match kernel.enclosing_box(tool) {
        // An empty tool touches nothing.
        Ok(None) => return Ok(Vec::new()),
        Ok(Some(tool_box)) => Some(tool_box),
        // A kernel without boxes tests every body.
        Err(_) => None,
    };
    let mut near = Vec::new();
    for (uid, shape) in bodies {
        if crate::features::surface_bodies::is_mesh(kernel, shape) {
            continue;
        }
        let meets = match (&tool_box, kernel.enclosing_box(shape)) {
            (_, Ok(None)) => false,
            (Some(tool_box), Ok(Some(body_box))) => boxes_meet(tool_box, &body_box, BOX_SLACK),
            _ => true,
        };
        if meets {
            near.push((*uid, shape));
        }
    }
    if near.is_empty() {
        return Ok(Vec::new());
    }
    let shapes: Vec<&K::Shape> = near.iter().map(|(_, shape)| *shape).collect();
    let contacts = kernel.tool_contacts(tool, &shapes)?;
    Ok(near
        .into_iter()
        .zip(contacts)
        .filter(|(_, contact)| *contact != ToolContact::Apart)
        .map(|((uid, shape), _)| (uid, shape.clone()))
        .collect())
}

/// The kernel's answer to a contact test, None where it cannot tell: such a
/// test decides nothing. One that ran out of memory is an error: passed over,
/// it left out a start inside a body, and Join was suggested, and kept, for a
/// Cut (W-1032).
fn told<T>(answer: Result<T, KernelError>) -> Result<Option<T>, ModelError> {
    match answer {
        Ok(answer) => Ok(Some(answer)),
        Err(error) => {
            let error = error.to_string();
            if KernelError::is_out_of_memory(&error) {
                Err(ModelError::Invalid(error))
            } else {
                Ok(None)
            }
        }
    }
}

/// How deep a side of `length` (None: not known here) is sampled.
fn depth(length: Option<f64>) -> f64 {
    length.map_or(START_DEPTH, |length| START_DEPTH.min(length.abs() / 2.0))
}

/// A side's taper.
fn side_taper(side: &Side<ValueInput>) -> Option<ValueInput> {
    match side {
        Side::Distance { taper, .. }
        | Side::ToObject { taper, .. }
        | Side::ThroughAll { taper }
        | Side::ToNext { taper } => taper.clone(),
    }
}

/// The extrusions of the material just beyond where each side of `def`
/// begins (mitcad#4284), each a list of tries in order: the same extrusion
/// from the same start, with the same profile, walls and taper, but
/// [`depth`] long. A side of two is the two-sided extrusion with the other
/// side zero long, which leaves that side alone as it is. Where the way a
/// side runs is not known without the tool (up to an object), both ways
/// are tried. The caller keeps the one in the tool.
/// A signed side ending on the other side's side (mitcad#765) moves the
/// start to its end, where the tool begins.
fn start_probes(
    def: &ExtrudeDef<ValueInput>,
    lengths: [Option<f64>; 2],
) -> Vec<Vec<ExtrudeDef<ValueInput>>> {
    let with = |extent: Extent<ValueInput>| {
        let mut probe = def.clone();
        probe.extent = extent;
        probe
    };
    let one = |distance: f64, taper: &Option<ValueInput>| {
        with(Extent::Distance {
            distance: ValueInput::Number(distance),
            taper: taper.clone(),
        })
    };
    let side = |distance: f64, taper: Option<ValueInput>| Side::Distance {
        distance: ValueInput::Number(distance),
        taper,
    };
    let two = |d1: f64, t1: Option<ValueInput>, d2: f64, t2: Option<ValueInput>, signed: bool| {
        with(Extent::TwoSides {
            side1: side(d1, t1),
            side2: side(d2, t2),
            signed,
        })
    };
    match &def.extent {
        Extent::Distance { taper, .. } => match lengths[0] {
            Some(0.0) | None => Vec::new(),
            Some(d) => vec![vec![one(d.signum() * depth(Some(d)), taper)]],
        },
        Extent::ToObject {
            both_sides: false,
            taper,
            ..
        } => {
            vec![vec![one(START_DEPTH, taper), one(-START_DEPTH, taper)]]
        }
        Extent::ThroughAll {
            both_sides: false,
            taper,
        }
        | Extent::ToNext { taper } => vec![vec![one(START_DEPTH, taper)]],
        Extent::ThroughAll {
            both_sides: true,
            taper,
        }
        | Extent::ToObject {
            both_sides: true,
            taper,
            ..
        } => vec![
            vec![two(START_DEPTH, taper.clone(), 0.0, None, false)],
            vec![two(0.0, None, START_DEPTH, taper.clone(), false)],
        ],
        Extent::Symmetric {
            full_length, taper, ..
        } => {
            let size = lengths[0].map(|d| if *full_length { d / 2.0 } else { d });
            if size == Some(0.0) {
                return Vec::new();
            }
            let h = depth(size);
            vec![
                vec![two(h, taper.clone(), 0.0, None, false)],
                vec![two(0.0, None, h, taper.clone(), false)],
            ]
        }
        Extent::TwoSides {
            side1,
            side2,
            signed,
        } => {
            let (t1, t2) = (side_taper(side1), side_taper(side2));
            if *signed
                && let [Some(d1), Some(d2)] = lengths
                && d1 + d2 > 0.0
            {
                let h = depth(Some(d1 + d2));
                // Side two ends at -d2 along the direction: the tool runs
                // from there to d1.
                if d2 < 0.0 {
                    return vec![vec![two(-d2 + h, t1, d2, t2, true)]];
                }
                // Side one ends at d1 against it: the tool runs from there
                // to -d2.
                if d1 < 0.0 {
                    return vec![vec![two(d1, t1, -d1 + h, t2, true)]];
                }
            }
            let mut probes = Vec::new();
            for (k, s) in [side1, side2].into_iter().enumerate() {
                if lengths[k] == Some(0.0) {
                    continue;
                }
                let h = depth(lengths[k]);
                let taper = side_taper(s);
                probes.push(vec![if k == 0 {
                    two(h, taper, 0.0, None, *signed)
                } else {
                    two(0.0, None, h, taper, *signed)
                }]);
            }
            probes
        }
    }
}
