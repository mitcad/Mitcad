// SPDX-License-Identifier: MIT
//! The design's threads as CAM reads them (mitcad#7221): from the resolver
//! that the `interference` and `threads` queries use
//! ([`Document::threads_on_bodies`]), by the body and the face they are on, so
//! that a tapped hole's, a Thread feature's, a linked design's and a library
//! part's are all found, on a copy at the copy's size. CAM looks up no
//! thread and no hole by a feature's number: a face of a library part is
//! named after its own design, whose numbers mean other features here.
//!
//! With them where an operation and the model differ (`thread_notice`): the
//! thread stays the user's, the notice tells it and gives the change that
//! takes the model's; and what a Same Thread made before finds now
//! (`holes_notice`), told until its next Generate.

#[allow(unused_imports)]
use crate::ops::*;

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use super::holes::{FoundHole, FoundThread};
use super::{Document, SetupFrame};
use crate::BodyThreads;
use crate::cam::engine::SpindleDirection;
use crate::cam::outline::WorkFrame;
use crate::cam::threading::ThreadCut;
use crate::cam::{
    CamInput, CamOperation, CamSetup, CamValue, HoleSelectMode, OperationKind, StandardThread,
    TurnSide, ValueKind,
};
use crate::features::geom_ref::GeomRef;
use crate::features::thread_table::{self, ThreadData, ThreadStandard};
use crate::ids::BodyUid;
use crate::kernel::{Cylinder, Kernel};
use crate::thread_mates::SAME_SIZE;
use crate::topo::FaceName;

/// A diameter typed this much (of the pitch) off the thread's own is another
/// thread: less is a fit.
const DIAMETER_OFF: f64 = 0.35;

/// The threads of the setups' bodies, resolved once for each revision of the
/// design: a side cache of the document.
#[derive(Default)]
struct CamThreadsKnown(Mutex<Option<KnownThreads>>);

struct KnownThreads {
    revision: u64,
    /// The bodies they were asked for.
    of: BTreeSet<BodyUid>,
    threads: Arc<BodyThreads>,
}

/// A thread on a picked face.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FaceThread {
    pub(crate) thread: FoundThread,
    pub(crate) inside: bool,
    /// Where it runs, in the model where the body is placed.
    pub(crate) ends: [[f64; 3]; 2],
}

impl FaceThread {
    /// Its table data with one start, as a lathe's threading and a thread
    /// mill's profile take it.
    fn single(&self) -> ThreadData {
        ThreadData {
            standard: self.thread.data.family,
            starts: 1,
            ..self.thread.data.clone()
        }
    }

    /// The diameter it is cut from: the major outside, the minor inside, a
    /// taper one's where it starts.
    fn crest(&self) -> f64 {
        ThreadCut::of(&self.single(), self.inside, None).map_or(
            if self.inside {
                self.thread.minor
            } else {
                self.thread.major
            },
            |cut| cut.diameter,
        )
    }

    /// The standard and the designation the thread table has it by; None
    /// for a size of its own.
    fn standard(&self) -> Option<StandardThread> {
        let data = &self.thread.data;
        (data.standard != ThreadStandard::Custom).then(|| StandardThread {
            standard: data.standard,
            designation: data.designation.clone(),
        })
    }

    /// It in words, without its class: an operation has none.
    fn words(&self) -> String {
        let size = match self.standard() {
            Some(standard) => standard.designation,
            None => format!("{} x {}", mm(self.thread.major), mm(self.thread.pitch)),
        };
        crate::thread_words(&size, "", self.thread.data.starts, self.thread.right_handed)
    }

    /// The thread for the Threading panel to fill its values from, along the
    /// work's Z.
    pub(crate) fn turn_json(&self, frame: &WorkFrame) -> Value {
        let z = self.ends.map(|p| frame.to_work(p)[2]);
        let standard = self.standard();
        json!({
            "standard": standard.as_ref().map(|s| s.standard),
            "designation": standard.map(|s| s.designation),
            "words": self.words(),
            "pitch": self.thread.pitch,
            "diameter": self.crest(),
            "hand": if self.thread.right_handed { "right" } else { "left" },
            "inside": self.inside,
            "starts": self.thread.data.starts,
            "modelled": self.thread.modelled,
            "z_start": z[0].max(z[1]),
            "z_end": z[0].min(z[1]),
        })
    }
}

/// The thread an operation cuts, for comparing.
struct OperationThread {
    /// Its size from the thread table; none when typed.
    data: Option<ThreadData>,
    /// The diameter typed: the crest on a lathe, the major diameter of a
    /// thread mill's.
    diameter: Option<f64>,
    pitch: f64,
    starts: u32,
    left_hand: bool,
}

impl OperationThread {
    /// Whether it is the model's, `diameter` the model's as typed here.
    fn is_as(&self, model: &FaceThread, diameter: f64) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() <= SAME_SIZE;
        let own = &model.thread;
        near(self.pitch, own.pitch)
            && self.left_hand != own.right_handed
            && self.starts == own.data.starts
            && match (&self.data, self.diameter) {
                (Some(data), _) => near(data.major, own.major) && data.family == own.data.family,
                (None, Some(typed)) => (typed - diameter).abs() <= DIAMETER_OFF * own.pitch,
                (None, None) => true,
            }
    }

    /// The two in words.
    fn differs(&self, model: &FaceThread) -> String {
        let size = match (&self.data, self.diameter) {
            (Some(data), _) => data.designation.clone(),
            (None, Some(typed)) => format!("{} x {}", mm(typed), mm(self.pitch)),
            (None, None) => {
                return if (self.pitch - model.thread.pitch).abs() > SAME_SIZE {
                    format!(
                        "The thread's pitch is {} mm in the operation and {} mm in the model.",
                        mm(self.pitch),
                        mm(model.thread.pitch)
                    )
                } else if self.left_hand {
                    "The thread is left-handed in the operation and right-handed in the model."
                        .to_owned()
                } else {
                    "The thread is right-handed in the operation and left-handed in the model."
                        .to_owned()
                };
            }
        };
        format!(
            "The thread is {} in the operation and {} in the model.",
            crate::thread_words(&size, "", self.starts, !self.left_hand),
            model.words()
        )
    }
}

fn mm(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0" } else { s }.to_owned()
}

/// A length as an operation keeps it, to four decimals.
fn length(v: f64) -> CamValue {
    CamValue::Number((v * 1e4).round() / 1e4)
}

/// The faces an input names: the one picked, or the two an edge lies
/// between.
fn picked_faces(input: &CamInput) -> Option<(BodyUid, Vec<&FaceName>)> {
    match input {
        CamInput::Face { body, face, .. }
        | CamInput::Point {
            at: GeomRef::Face { body, face },
            ..
        } => Some((*body, vec![face])),
        CamInput::Point {
            at: GeomRef::Edge { body, edge },
            ..
        } => Some((*body, edge.faces().iter().collect())),
        _ => None,
    }
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamModelThreadsOps<K: Kernel> {
    /// The threads of `bodies`: those of every setup's bodies are resolved
    /// with them, once for each revision.
    fn cam_threads(&self, bodies: &BTreeSet<BodyUid>) -> Arc<BodyThreads>;

    /// The threads on the faces an input picks, the longest first.
    fn cam_threads_picked(&self, input: &CamInput) -> Vec<FaceThread>;

    /// The bore or the shaft a modelled thread was cut into, as it was, when
    /// `face` of `body` is one of its grooves' faces.
    fn cam_grooved_wall(&self, body: BodyUid, face: &FaceName) -> Option<Cylinder>;

    /// Where the thread of a Threading or a Thread Milling differs from the
    /// one the model has on its picks: `{message, changes}`, `changes` what
    /// `cam_operation_edit` takes to have the model's (none where the
    /// operation cannot cut it). None where they agree, where the operation
    /// has the model's own, and for other operations.
    fn cam_thread_notice(&self, setup: &CamSetup, op: &CamOperation) -> Option<Value>;

    /// [`Self::cam_thread_notice`] of a Threading on a lathe.
    fn cam_turned_thread_notice(&self, op: &CamOperation) -> Option<Value>;

    /// [`Self::cam_thread_notice`] of a Thread Milling.
    fn cam_milled_thread_notice(&self, setup: &CamSetup, op: &CamOperation) -> Option<Value>;

    /// What a Hole Selection by Same Thread made before mitcad#7221 finds
    /// now, when that is not what it found then, until it is generated:
    /// `{message, before, after}`, the numbers of its holes.
    fn cam_holes_notice(&self, setup: &CamSetup, op: &CamOperation) -> Option<Value>;

    /// The threads a Thread Milling with the holes' own thread cuts that CAM
    /// read otherwise, or not at all, before mitcad#7221: its toolpath of
    /// then is out of date.
    fn cam_threads_read_anew(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
    ) -> Vec<String>;

    /// The threads an operation cuts, each once and in words, for the setup
    /// sheet: what a Threading or a Thread Milling has chosen or typed, else
    /// its holes' own; with a tap (`taps`) its holes'. Empty for the others.
    fn cam_operation_threads(&self, setup: &CamSetup, op: &CamOperation, taps: bool)
    -> Vec<String>;
}

impl<K: Kernel> CamModelThreadsOps<K> for Document<K> {
    fn cam_threads(&self, bodies: &BTreeSet<BodyUid>) -> Arc<BodyThreads> {
        let kept = self.side_cache::<CamThreadsKnown>();
        let revision = self.revision();
        let mut of = bodies.clone();
        if let Ok(kept) = kept.0.lock()
            && let Some(known) = kept.as_ref().filter(|known| known.revision == revision)
        {
            if bodies.is_subset(&known.of) {
                return Arc::clone(&known.threads);
            }
            of.extend(known.of.iter().copied());
        }
        for setup in &self.state().cam.setups {
            if let Ok(machined) = self.cam_setup_bodies_at(setup) {
                of.extend(machined.into_iter().map(|(body, ..)| body));
            }
        }
        let threads = Arc::new(self.threads_on_bodies(&of));
        // (A read that a cancel stopped is asked for again.)
        if !self.monitor().is_some_and(|m| m.is_cancelled())
            && let Ok(mut kept) = kept.0.lock()
        {
            *kept = Some(KnownThreads {
                revision,
                of,
                threads: Arc::clone(&threads),
            });
        }
        threads
    }

    fn cam_threads_picked(&self, input: &CamInput) -> Vec<FaceThread> {
        let Some((body, faces)) = picked_faces(input) else {
            return Vec::new();
        };
        let Ok(placed) = self.cam_input_placement(input) else {
            return Vec::new();
        };
        let threads = self.cam_threads(&BTreeSet::from([body]));
        let mut found: Vec<FaceThread> = Vec::new();
        for thread in faces
            .into_iter()
            .flat_map(|face| threads.on_face(body, face))
        {
            let Some(own) = FoundThread::of(thread) else {
                continue;
            };
            let picked = FaceThread {
                thread: own,
                inside: thread.internal,
                ends: [thread.start, thread.end].map(|p| placed.apply_point(p)),
            };
            if !found.contains(&picked) {
                found.push(picked);
            }
        }
        let long = |t: &FaceThread| {
            let [a, b] = t.ends;
            (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>()
        };
        found.sort_by(|a, b| long(b).total_cmp(&long(a)));
        found
    }

    fn cam_grooved_wall(&self, body: BodyUid, face: &FaceName) -> Option<Cylinder> {
        let threads = self.cam_threads(&BTreeSet::from([body]));
        threads
            .on_face(body, face)
            .find(|thread| thread.on_grooves.iter().any(|on| face.matches(on)))
            .and_then(|thread| thread.wall_cylinder())
    }

    fn cam_thread_notice(&self, setup: &CamSetup, op: &CamOperation) -> Option<Value> {
        if op.suppressed {
            return None;
        }
        match &op.kind {
            OperationKind::TurnThread { .. } => self.cam_turned_thread_notice(op),
            OperationKind::ThreadMill { .. } => self.cam_milled_thread_notice(setup, op),
            _ => None,
        }
    }

    fn cam_turned_thread_notice(&self, op: &CamOperation) -> Option<Value> {
        let OperationKind::TurnThread {
            side,
            pitch,
            diameter,
            thread,
            ..
        } = &op.kind
        else {
            return None;
        };
        let models = self.cam_threads_picked(op.inputs.first()?);
        let inside = *side == TurnSide::Inside;
        let own = OperationThread {
            data: thread
                .as_ref()
                .and_then(|t| thread_table::lookup(t.standard, &t.designation).ok()),
            diameter: self.cam_value(diameter, ValueKind::Length).ok()?,
            pitch: pitch.evaluate(self.parameters(), ValueKind::Length).ok()?,
            starts: 1,
            // The tool runs towards the chuck, so the spindle's way is the
            // thread's hand.
            left_hand: op.spindle == SpindleDirection::Ccw,
        };
        if models
            .iter()
            .any(|m| m.inside == inside && own.is_as(m, m.crest()))
        {
            return None;
        }
        // The one of its side first.
        let model = models
            .iter()
            .find(|m| m.inside == inside)
            .or(models.first())?;
        let starts = model.thread.data.starts;
        if starts > 1 {
            return Some(json!({"message": format!(
                "The thread has {starts} starts in the model: Threading cuts single-start threads."
            )}));
        }
        let message = if model.inside == inside {
            own.differs(model)
        } else if inside {
            "The thread is in a bore in the operation and on the outside in the model.".to_owned()
        } else {
            "The thread is on the outside in the operation and in a bore in the model.".to_owned()
        };
        let mut kind = op.kind.clone();
        if let OperationKind::TurnThread {
            side,
            pitch,
            diameter,
            diameter_end,
            depth,
            thread,
            ..
        } = &mut kind
        {
            *side = if model.inside {
                TurnSide::Inside
            } else {
                TurnSide::Outside
            };
            *pitch = length(model.thread.pitch);
            *diameter = Some(length(model.crest()));
            // Both follow from the thread when left out.
            *diameter_end = None;
            *depth = None;
            *thread = model.standard();
        }
        let spindle = if model.thread.right_handed {
            SpindleDirection::Cw
        } else {
            SpindleDirection::Ccw
        };
        Some(json!({
            "message": message,
            "changes": {"kind": kind, "spindle": spindle},
        }))
    }

    fn cam_milled_thread_notice(&self, setup: &CamSetup, op: &CamOperation) -> Option<Value> {
        let OperationKind::ThreadMill {
            thread,
            diameter,
            pitch,
            starts,
            left_hand,
            ..
        } = &op.kind
        else {
            return None;
        };
        if self.cam_on_lathe(setup) {
            return None;
        }
        let given = |v| self.cam_value(v, ValueKind::Length).ok().flatten();
        let table = thread
            .as_ref()
            .and_then(|t| thread_table::lookup(t.standard, &t.designation).ok());
        let typed = given(diameter).zip(given(pitch));
        if table.is_none() && typed.is_none() && left_hand.is_none() {
            // The holes' own.
            return None;
        }
        // The holes its Hole Selection finds count as picked.
        let sf = self.cam_setup_frame(setup).ok()?;
        let expanded = self.cam_op_with_holes(setup, &sf, op).ok()?;
        let differs = expanded
            .inputs
            .iter()
            .flat_map(|input| self.cam_threads_picked(input))
            .find_map(|model| {
                let own = match (&table, typed) {
                    (Some(data), _) => OperationThread {
                        data: Some(data.clone()),
                        diameter: None,
                        pitch: data.pitch,
                        starts: data.starts.max(1),
                        left_hand: left_hand.unwrap_or(false),
                    },
                    (None, Some((major, pitch))) => OperationThread {
                        data: None,
                        diameter: Some(major),
                        pitch,
                        starts: starts.unwrap_or(1).max(1),
                        left_hand: left_hand.unwrap_or(false),
                    },
                    // The holes' own, but for its hand.
                    (None, None) => OperationThread {
                        data: Some(model.thread.data.clone()),
                        diameter: None,
                        pitch: model.thread.pitch,
                        starts: model.thread.data.starts,
                        left_hand: left_hand.unwrap_or(!model.thread.right_handed),
                    },
                };
                (!own.is_as(&model, model.thread.major)).then(|| own.differs(&model))
            })?;
        // The model's: the picks' own, whatever they are.
        let mut kind = op.kind.clone();
        if let OperationKind::ThreadMill {
            thread,
            diameter,
            pitch,
            starts,
            left_hand,
            depth,
            ..
        } = &mut kind
        {
            *thread = None;
            *diameter = None;
            *pitch = None;
            *starts = None;
            *left_hand = None;
            *depth = None;
        }
        Some(json!({"message": differs, "changes": {"kind": kind}}))
    }

    fn cam_holes_notice(&self, setup: &CamSetup, op: &CamOperation) -> Option<Value> {
        let rule = op.kind.hole_selection()?;
        if rule.mode != HoleSelectMode::SameThread
            || op.threads_told
            || op.suppressed
            || self.cam_on_lathe(setup)
        {
            return None;
        }
        let sf = self.cam_setup_frame(setup).ok()?;
        let holes = self.cam_holes(setup, &sf).ok()?;
        let taken = |before: bool| -> Option<BTreeSet<usize>> {
            let (picked, added) = self.cam_hole_selection_as(setup, op, &holes, before).ok()?;
            Some(picked.into_iter().chain(added).collect())
        };
        // (What it refuses now it says itself at Generate.)
        let now = taken(false)?;
        let was = taken(true).unwrap_or_default();
        if now == was {
            return None;
        }
        let (before, after) = (was.len(), now.len());
        let message = match (before, after) {
            (1, 1) => "Same Thread finds another hole than before: check it before you generate."
                .to_owned(),
            (_, 1) => format!(
                "Same Thread now finds 1 hole, {before} before: check it before you generate."
            ),
            _ if before == after => format!(
                "Same Thread finds other holes than before, {after} as then: check them before you generate."
            ),
            _ => format!(
                "Same Thread now finds {after} holes, {before} before: check them before you generate."
            ),
        };
        Some(json!({"message": message, "before": before, "after": after}))
    }

    fn cam_threads_read_anew(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
    ) -> Vec<String> {
        let OperationKind::ThreadMill {
            thread: None,
            diameter: None,
            pitch: None,
            ..
        } = &op.kind
        else {
            return Vec::new();
        };
        let Ok(found) = self.cam_holes(setup, sf) else {
            return Vec::new();
        };
        holes_cut(&found, op)
            .into_iter()
            .filter_map(|h| {
                let own = h.thread.as_ref();
                let same = own.map(|t| &t.designation) == h.before.thread.as_ref()
                    && match (own.and_then(|t| t.depth), h.before.depth) {
                        (Some(is), Some(was)) => (is - was).abs() < super::holes::SAME,
                        (is, was) => is.is_none() && was.is_none(),
                    };
                (!same).then(|| match own {
                    Some(t) => format!("{} {:?}", t.designation, t.depth.map(mm)),
                    None => "none".to_owned(),
                })
            })
            .collect()
    }

    fn cam_operation_threads(
        &self,
        setup: &CamSetup,
        op: &CamOperation,
        taps: bool,
    ) -> Vec<String> {
        let given = |v| self.cam_value(v, ValueKind::Length).ok().flatten();
        let typed = |major: f64, pitch: f64| format!("{} x {}", mm(major), mm(pitch));
        let hand = match &op.kind {
            OperationKind::TurnThread {
                pitch,
                diameter,
                thread,
                ..
            } => {
                let pitch = pitch.evaluate(self.parameters(), ValueKind::Length).ok();
                let size = match (thread, given(diameter).zip(pitch)) {
                    (Some(chosen), _) => chosen.designation.clone(),
                    (None, Some((major, pitch))) => typed(major, pitch),
                    (None, None) => return Vec::new(),
                };
                let right_handed = op.spindle != SpindleDirection::Ccw;
                return vec![crate::thread_words(&size, "", 1, right_handed)];
            }
            OperationKind::ThreadMill {
                thread,
                diameter,
                pitch,
                starts,
                left_hand,
                ..
            } => {
                let right_handed = !left_hand.unwrap_or(false);
                if let Some(chosen) = thread {
                    let starts = thread_table::lookup(chosen.standard, &chosen.designation)
                        .map_or(1, |data| data.starts.max(1));
                    let size = &chosen.designation;
                    return vec![crate::thread_words(size, "", starts, right_handed)];
                }
                if let Some((major, pitch)) = given(diameter).zip(given(pitch)) {
                    let starts = starts.unwrap_or(1).max(1);
                    return vec![crate::thread_words(
                        &typed(major, pitch),
                        "",
                        starts,
                        right_handed,
                    )];
                }
                *left_hand
            }
            _ if taps => None,
            _ => return Vec::new(),
        };
        if self.cam_on_lathe(setup) {
            return Vec::new();
        }
        let Ok(sf) = self.cam_setup_frame(setup) else {
            return Vec::new();
        };
        let (Ok(found), Ok(expanded)) = (
            self.cam_holes(setup, &sf),
            self.cam_op_with_holes(setup, &sf, op),
        ) else {
            return Vec::new();
        };
        let words: BTreeSet<String> = holes_cut(&found, &expanded)
            .into_iter()
            .filter_map(|h| h.thread.as_ref())
            .map(|t| match hand {
                // The holes' own, but for its hand.
                Some(left) if left == t.right_handed => {
                    crate::thread_words(&t.data.designation, "", t.data.starts, !left)
                }
                _ => t.designation.clone(),
            })
            .collect();
        words.into_iter().collect()
    }
}

/// The holes and bosses of `found` that an operation's inputs name.
fn holes_cut<'a>(found: &'a [FoundHole], op: &CamOperation) -> Vec<&'a FoundHole> {
    let picks: Vec<(BodyUid, Vec<&FaceName>)> = op.inputs.iter().filter_map(picked_faces).collect();
    found
        .iter()
        .filter(|h| {
            op.inputs.iter().any(|input| h.is_picked(input))
                || picks.iter().any(|(body, faces)| {
                    h.body == *body
                        && faces
                            .iter()
                            .any(|face| h.aliases.iter().any(|name| name.matches(face)))
                })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thread(designation: &str, right_handed: bool, inside: bool) -> FaceThread {
        let data = thread_table::lookup(ThreadStandard::IsoMetric, designation).unwrap();
        FaceThread {
            thread: FoundThread {
                designation: designation.to_owned(),
                major: data.major,
                minor: data.minor,
                pitch: data.pitch,
                right_handed,
                modelled: false,
                depth: None,
                from: None,
                tapers: false,
                data,
            },
            inside,
            ends: [[0.0, 0.0, 0.0], [0.0, 0.0, -20.0]],
        }
    }

    fn typed(diameter: Option<f64>, pitch: f64, left_hand: bool) -> OperationThread {
        OperationThread {
            data: None,
            diameter,
            pitch,
            starts: 1,
            left_hand,
        }
    }

    #[test]
    fn a_fit_is_the_models_thread_and_another_pitch_size_or_hand_is_not() {
        let model = thread("M20x1.5", true, false);
        let crest = model.crest();
        assert!((crest - 20.0).abs() < 1e-9);
        assert!(typed(Some(19.8), 1.5, false).is_as(&model, crest));
        assert!(typed(None, 1.5, false).is_as(&model, crest));
        for other in [
            typed(Some(18.0), 1.5, false),
            typed(Some(20.0), 2.0, false),
            typed(None, 1.5, true),
        ] {
            assert!(!other.is_as(&model, crest));
        }
        let table = OperationThread {
            data: thread_table::lookup(ThreadStandard::IsoMetric, "M20x2").ok(),
            ..typed(None, 2.0, false)
        };
        assert!(!table.is_as(&model, crest));
        assert_eq!(
            table.differs(&model),
            "The thread is M20x2 in the operation and M20x1.5 in the model."
        );
    }

    #[test]
    fn a_difference_is_said_in_words() {
        let left = thread("M20x1.5", false, false);
        let same = OperationThread {
            data: Some(left.thread.data.clone()),
            ..typed(None, 1.5, false)
        };
        assert_eq!(
            same.differs(&left),
            "The thread is M20x1.5 in the operation and M20x1.5 LH in the model."
        );
        assert_eq!(
            typed(None, 1.5, false).differs(&left),
            "The thread is right-handed in the operation and left-handed in the model."
        );
        assert_eq!(
            typed(None, 2.0, false).differs(&left),
            "The thread's pitch is 2 mm in the operation and 1.5 mm in the model."
        );
        assert_eq!(
            typed(Some(22.0), 2.0, false).differs(&left),
            "The thread is 22 x 2 in the operation and M20x1.5 LH in the model."
        );
    }

    #[test]
    fn a_bores_thread_is_cut_from_its_minor_diameter() {
        let nut = thread("M20x1.5", true, true);
        assert!((nut.crest() - nut.thread.minor).abs() < 1e-9);
    }
}
