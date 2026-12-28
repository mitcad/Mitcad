// SPDX-License-Identifier: MIT
//! Threaded joints in the `interference` query's answer (mitcad#6575): what
//! of a pair's overlap its mating threads make by design, at least one of
//! each two cosmetic (mitcad#6703), what is left of it, and the threads'
//! relationships. The threads are the model's
//! (`Document::mating_threads_on`), whether two mate and the ring they share
//! `mitcad_model::thread_mates`', the volumes the kernel's
//! (`Kernel::without_rings`). See `reference/construction-measure.md`,
//! "Threaded joints in the interference check".

use std::collections::BTreeSet;

use serde_json::{Value, json};

use mitcad_model::BodyThreads;
use mitcad_model::analysis::{Interference, Ring};
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::thread_mates::{
    self, MateStatus, ResolvedThread, ThreadParameter, ThreadProblem, Unsupported,
};
use mitcad_model::transform::Transform;

/// What a pair says when its threads agree but cannot be taken off the
/// overlap.
const NOT_TAKEN_OFF: &str = "Threads were not taken off the overlap: it could not be split \
                             reliably. The whole overlap is listed.";

/// The threads of one body of a pair, in the coordinates its overlap was
/// found in.
pub(crate) struct JointSide {
    body: BodyUid,
    threads: Vec<ResolvedThread>,
    problems: BTreeSet<ThreadProblem>,
    /// Those of its modelled threads.
    modeled_problems: BTreeSet<ThreadProblem>,
}

impl JointSide {
    pub(crate) fn new(known: &BodyThreads, body: BodyUid, placed: &Transform) -> Self {
        let mut side = Self {
            body,
            threads: Vec::new(),
            problems: known.problems(body).collect(),
            modeled_problems: known.modeled_problems(body).collect(),
        };
        for thread in known.of(body) {
            match thread.placed(placed) {
                Some(thread) => side.threads.push(thread),
                None if thread.modeled.is_some() => {
                    side.modeled_problems.insert(ThreadProblem::Scaled);
                }
                None => {
                    side.problems.insert(ThreadProblem::Scaled);
                }
            }
        }
        side
    }

    /// Whether it has a cosmetic thread, known or not: only beside one does
    /// a modelled thread of the other body matter.
    fn has_cosmetic(&self) -> bool {
        !self.problems.is_empty() || self.threads.iter().any(|thread| thread.modeled.is_none())
    }
}

/// Two threads of a pair that mate.
struct Mate {
    /// Which side of the pair (0: `a`, 1: `b`) has the external thread.
    external: usize,
    threads: [ResolvedThread; 2],
    differs: Vec<ThreadParameter>,
    /// Why they are not compared.
    unsupported: Option<Unsupported>,
}

/// What the threads of a pair make of its overlap.
pub(crate) struct ThreadJoint<S> {
    bodies: [BodyUid; 2],
    mates: Vec<Mate>,
    excused: f64,
    remaining: f64,
    /// Something is left to report.
    residual: bool,
    /// What is left of the overlap where part of it was excused and
    /// something is left.
    pub(crate) left: Option<S>,
    diagnostics: Vec<&'static str>,
}

/// The mating threads of a pair found to overlap. An overlap up to
/// `min_volume` left without the threads is none.
pub(crate) fn joint_of<K: Kernel>(
    kernel: &K,
    pair: &Interference<K::Shape>,
    sides: &[JointSide; 2],
    min_volume: f64,
) -> ThreadJoint<K::Shape> {
    let mut problems: BTreeSet<ThreadProblem> = BTreeSet::new();
    for (side, other) in [(&sides[0], &sides[1]), (&sides[1], &sides[0])] {
        problems.extend(&side.problems);
        if other.has_cosmetic() {
            problems.extend(&side.modeled_problems);
        }
    }
    let mut joint = ThreadJoint {
        bodies: [sides[0].body, sides[1].body],
        mates: Vec::new(),
        excused: 0.0,
        remaining: pair.volume,
        residual: true,
        left: None,
        diagnostics: problems.into_iter().map(ThreadProblem::text).collect(),
    };
    let mut rings: Vec<Ring> = Vec::new();
    let mut end_unknown = false;
    for external in [0, 1] {
        for outside in &sides[external].threads {
            for inside in &sides[1 - external].threads {
                let Some(status) = thread_mates::mate(outside, inside) else {
                    continue;
                };
                let (differs, unsupported) = match status {
                    MateStatus::Matching(ring) => {
                        rings.push(ring);
                        end_unknown |= outside.end_unknown || inside.end_unknown;
                        (Vec::new(), None)
                    }
                    MateStatus::Mismatching(differs) => (differs, None),
                    MateStatus::Unsupported(why) => (Vec::new(), Some(why)),
                };
                joint.mates.push(Mate {
                    external,
                    threads: [outside.clone(), inside.clone()],
                    differs,
                    unsupported,
                });
            }
        }
    }
    if rings.is_empty() {
        return joint;
    }
    match kernel.without_rings(&pair.shape, &rings) {
        Ok(left) => {
            joint.excused = left.excused;
            joint.remaining = left.remaining;
            joint.residual = left.remaining > min_volume;
            // (Nothing excused: the overlap as it was.)
            joint.left = (joint.residual && left.excused > 0.0).then_some(left.shape);
            if joint.residual && end_unknown {
                joint.diagnostics.push(thread_mates::END_UNKNOWN);
            }
        }
        // The geometric result, with why (never a larger ring).
        Err(_) => joint.diagnostics.push(NOT_TAKEN_OFF),
    }
    joint
}

impl<S> ThreadJoint<S> {
    /// The volume left without the threads, where something is left.
    pub(crate) fn remaining(&self) -> Option<f64> {
        self.residual.then_some(self.remaining)
    }

    /// `thread_mismatch` where threads differ, else `solid` where an
    /// overlap is left, else `thread`: a joint and nothing more.
    fn kind(&self) -> &'static str {
        if self.mates.iter().any(|mate| !mate.differs.is_empty()) {
            "thread_mismatch"
        } else if self.residual {
            "solid"
        } else {
            "thread"
        }
    }

    /// What is left of the overlap without the threads, mm³; none where
    /// nothing is left to report.
    pub(crate) fn left_volume(&self) -> f64 {
        if self.residual { self.remaining } else { 0.0 }
    }

    /// Writes the pair's fields: `kind`, `excused_volume` and
    /// `remaining_volume` always, `threads` and `diagnostics` where there
    /// are any.
    pub(crate) fn write(&self, pair: &mut Value) {
        pair["kind"] = json!(self.kind());
        pair["excused_volume"] = json!(self.excused);
        pair["remaining_volume"] = json!(self.remaining);
        if !self.mates.is_empty() {
            pair["threads"] = self.mates.iter().map(|mate| self.mate_json(mate)).collect();
        }
        if !self.diagnostics.is_empty() {
            pair["diagnostics"] = json!(self.diagnostics);
        }
    }

    fn mate_json(&self, mate: &Mate) -> Value {
        let side = |thread: &ResolvedThread, i: usize| {
            json!({
                "side": if i == 0 { "a" } else { "b" },
                "body": self.bodies[i],
                "name": thread.name,
                "designation": thread.designation,
                "class": thread.class,
                "text": thread.text(),
                "text_with_class": thread.text_with_class(),
                "basis": thread.basis,
                "major_diameter": thread.major,
                "pitch": thread.pitch,
                "starts": thread.starts,
                "right_handed": thread.right_handed,
                "modeled": thread.modeled.is_some(),
            })
        };
        let [outside, inside] = &mate.threads;
        let mut value = json!({
            "external": side(outside, mate.external),
            "internal": side(inside, 1 - mate.external),
        });
        if let Some(why) = mate.unsupported {
            value["status"] = json!("unsupported");
            value["explanation"] = json!(why.text());
        } else if mate.differs.is_empty() {
            value["status"] = json!("matching");
        } else {
            value["status"] = json!("mismatching");
            value["differs"] = json!(mate.differs);
        }
        value
    }
}

/// A pair's threads and diagnostics as lines of the text answer:
/// `M10x1.5 6H / M10x1.5 6g`, `Thread mismatch: M10x1 in M10x1.5: pitch`.
pub(crate) fn thread_lines(pair: &Value) -> Vec<String> {
    let text = |value: &Value, key: &str| value[key].as_str().unwrap_or_default().to_owned();
    let mut lines = Vec::new();
    for mate in pair["threads"].as_array().into_iter().flatten() {
        let (outside, inside) = (&mate["external"], &mate["internal"]);
        lines.push(match mate["status"].as_str() {
            Some("mismatching") => {
                let differs: Vec<&str> = mate["differs"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|name| serde_json::from_value::<ThreadParameter>(name.clone()).ok())
                    .map(ThreadParameter::word)
                    .collect();
                format!(
                    "Thread mismatch: {} in {}: {}",
                    text(outside, "text"),
                    text(inside, "text"),
                    differs.join(", ")
                )
            }
            Some("unsupported") => format!(
                "{} / {}: {}",
                text(inside, "text_with_class"),
                text(outside, "text_with_class"),
                text(mate, "explanation")
            ),
            _ => format!(
                "{} / {}",
                text(inside, "text_with_class"),
                text(outside, "text_with_class")
            ),
        });
    }
    lines.extend(
        pair["diagnostics"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned),
    );
    lines
}
