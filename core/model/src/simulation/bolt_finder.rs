// SPDX-License-Identifier: MIT
//! Bolts found on the design (mitcad#3355, mitcad#1335 section 10: "the
//! BUILD library's fasteners and modelled threads are recognised as bolts
//! where they can be"): what Find Bolts proposes, without a kernel.
//!
//! The finding itself needs the bodies' geometry and lives with the
//! document (`document/simulation_bolt_finder.rs`): a study body is a bolt
//! when it is an inserted library fastener whose size names a nominal
//! diameter and length (`M5x20`, [`fastener_size`]) or a body with a
//! modelled external thread, and its shank passes through holes of at
//! least two other study bodies (the parts it clamps, a nut or a tapped
//! body among them). Here: the nominal size it is proposed with
//! ([`BoltNominal`]), its proposed preload ([`proposed_preload`]), where its
//! pretension section goes along the shank ([`section_along`]), and how a
//! fresh finding is merged into the study's bolts ([`merge_found_bolts`]),
//! as automatic contacts are (`contacts::merge_found`).

use serde::{Deserialize, Serialize};

use super::AxisSpec;
use super::bolts::{BoltSpec, PreloadSpec, StudyBolt};
use crate::features::OccurrencePath;
use crate::ids::BodyUid;

/// The proposed preload stresses the bolt's tensile stress area to this
/// share of its yield strength (the usual assembly preload of a tightened
/// bolt).
pub const PRELOAD_SHARE: f64 = 0.7;

/// The yield strength the proposed preload assumes (MPa): a steel bolt of
/// property class 8.8 (ISO 898-1, R_p0.2 640 MPa), the commonest class.
pub const PROPOSED_YIELD_STRENGTH: f64 = 640.0;

/// What a found bolt was recognised by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoltSource {
    /// An inserted library fastener: its size and length are the library
    /// item's.
    Library,
    /// A body with a modelled external thread: its size is the thread's.
    Thread,
}

/// The nominal size a found bolt was recognised with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoltNominal {
    pub source: BoltSource,
    /// The size as people read it: a library fastener's `M5x20` (diameter
    /// and length), a thread's designation (`M8x1.25`).
    pub designation: String,
    /// The nominal (major) diameter (mm).
    pub diameter: f64,
    /// A library fastener's nominal length (mm); none for a thread.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<f64>,
    /// The thread's pitch (mm): a library fastener's the one its size
    /// names, else the coarse pitch of its diameter (ISO 261).
    pub pitch: f64,
}

impl BoltNominal {
    /// Why it cannot be kept, if it cannot: finite positive values.
    pub(super) fn check(&self) -> Result<(), String> {
        let positive = |v: f64| v.is_finite() && v > 0.0;
        if !positive(self.diameter) || !positive(self.pitch) {
            return Err("its nominal size needs a positive diameter and pitch".to_owned());
        }
        if self.length.is_some_and(|l| !positive(l)) {
            return Err("its nominal length must be positive".to_owned());
        }
        Ok(())
    }

    /// The tensile stress area of the thread (ISO 898-1): π/4 of the mean
    /// of its pitch and minor diameters squared, (d − 0.938194 P)².
    pub fn stress_area(&self) -> f64 {
        let mean = self.diameter - 0.938_194 * self.pitch;
        std::f64::consts::PI / 4.0 * mean * mean
    }

    /// How many times higher the stress in the thread is than in a plain
    /// shank of the nominal diameter: strength is checked on the thread's
    /// stress area (ISO 898-1).
    pub fn thread_stress_ratio(&self) -> f64 {
        std::f64::consts::PI / 4.0 * self.diameter * self.diameter / self.stress_area()
    }
}

/// The preload proposed for a found bolt (N): its stress area at
/// [`PRELOAD_SHARE`] of [`PROPOSED_YIELD_STRENGTH`], to the newton. The
/// user changes it for the bolt's own class and tightening.
pub fn proposed_preload(nominal: &BoltNominal) -> f64 {
    (PRELOAD_SHARE * PROPOSED_YIELD_STRENGTH * nominal.stress_area()).round()
}

/// The nominal diameter and length a library item's size names (mm), the
/// pitch when it names one, and before them the size as written: the first
/// word of the form `M<d>x<l>` (`M5x20`, a row `M10x20 DIN 933`, a
/// designation `ISO 4762 M5x16`), or `M<d>x<pitch>x<l>` with a fine pitch.
/// None for a size without a length (a nut's, a washer's `M5`).
pub fn fastener_size(text: &str) -> Option<(String, f64, f64, Option<f64>)> {
    text.split_whitespace().find_map(|word| {
        let rest = word.strip_prefix(['M', 'm'])?;
        if !rest.starts_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
        let parts: Vec<&str> = rest.split(['x', 'X', '×']).collect();
        let number = |s: &str| s.parse::<f64>().ok().filter(|v| v.is_finite() && *v > 0.0);
        let (d, l, pitch) = match parts.as_slice() {
            [d, l] => (number(d)?, number(l)?, None),
            [d, p, l] => (number(d)?, number(l)?, Some(number(p)?)),
            _ => return None,
        };
        Some((word.to_owned(), d, l, pitch))
    })
}

/// Pieces of a line (each `(from, to)` with from < to, in its parameter)
/// where it runs inside a body, from the line's crossings of the body's
/// faces between `start` and `end` (`Kernel::segment_crossings`: the
/// fraction of the way and whether it enters the material). The line
/// starts outside the body.
pub fn material_spans(crossings: &[(f64, bool)], start: f64, end: f64) -> Vec<(f64, f64)> {
    let mut sorted = crossings.to_vec();
    sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
    let at = |fraction: f64| start + fraction * (end - start);
    let mut spans = Vec::new();
    let mut entered: Option<f64> = None;
    for (fraction, enters) in sorted {
        match (enters, entered) {
            (true, None) => entered = Some(at(fraction)),
            (false, Some(from)) => {
                let to = at(fraction);
                let (low, high) = if from <= to { (from, to) } else { (to, from) };
                if high > low {
                    spans.push((low, high));
                }
                entered = None;
            }
            _ => {}
        }
    }
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    spans
}

/// The pieces both sets of pieces cover.
pub fn intersect_spans(a: &[(f64, f64)], b: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for &(a0, a1) in a {
        for &(b0, b1) in b {
            let (from, to) = (a0.max(b0), a1.min(b1));
            if to > from {
                out.push((from, to));
            }
        }
    }
    out.sort_by(|x, y| x.0.total_cmp(&y.0));
    out
}

/// The pieces of `a` that `b` does not cover.
pub fn subtract_spans(a: &[(f64, f64)], b: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for &(from, to) in a {
        let mut pieces = vec![(from, to)];
        for &(b0, b1) in b {
            pieces = pieces
                .into_iter()
                .flat_map(|(p0, p1)| {
                    let mut kept = Vec::new();
                    if b0 > p0 {
                        kept.push((p0, p1.min(b0)));
                    }
                    if b1 < p1 {
                        kept.push((p0.max(b1), p1));
                    }
                    kept.into_iter().filter(|(x, y)| y > x).collect::<Vec<_>>()
                })
                .collect();
        }
        out.extend(pieces);
    }
    out.sort_by(|x, y| x.0.total_cmp(&y.0));
    out
}

/// Where along the shank the pretension section goes, given where each
/// clamped body surrounds the shank (pieces along the bolt's axis, one
/// list per body) and the middle of the bolt's head along the axis (none:
/// a bolt without a head, a stud): the middle of the piece nearest the
/// head (the part under the head, between the head and the nut or the
/// tapped body), else the middle of the whole clamped length. None
/// without pieces.
pub fn section_along(clamped: &[Vec<(f64, f64)>], head: Option<f64>) -> Option<f64> {
    let pieces = clamped.iter().flatten();
    match head {
        Some(head) => {
            let distance = |&&(from, to): &&(f64, f64)| {
                if head < from {
                    from - head
                } else if head > to {
                    head - to
                } else {
                    0.0
                }
            };
            pieces
                .min_by(|a, b| distance(a).total_cmp(&distance(b)))
                .map(|(from, to)| (from + to) / 2.0)
        }
        None => {
            let low = pieces.clone().map(|p| p.0).reduce(f64::min)?;
            let high = pieces.map(|p| p.1).reduce(f64::max)?;
            Some((low + high) / 2.0)
        }
    }
}

/// A bolt found on the design: its body in the placement the study has it
/// in (mitcad#3896: a screw placed twice is two bolts), its nominal size
/// and its pretension section (across the shank, its direction toward the
/// head).
#[derive(Debug, Clone, PartialEq)]
pub struct FoundBolt {
    pub body: BodyUid,
    /// The study body's occurrence path, as the study lists it.
    pub occurrence: OccurrencePath,
    pub nominal: BoltNominal,
    pub section: AxisSpec,
}

/// Whether a bolt is on a found bolt's body in its placement: the same
/// body and occurrence path, or the same body with either path left out
/// (a study that gives no placement has the body once).
fn on_found(bolt: &StudyBolt, found: &FoundBolt) -> bool {
    match &bolt.kind {
        BoltSpec::Body {
            body, occurrence, ..
        } => {
            *body == found.body
                && (*occurrence == found.occurrence
                    || occurrence.is_empty()
                    || found.occurrence.is_empty())
        }
        BoltSpec::Connector { .. } => false,
    }
}

/// The study's bolts with a fresh finding merged in: bolts added by hand
/// stay, and a body (in its placement) that has one is not proposed again;
/// a found body that an automatic bolt is on keeps that bolt's name,
/// preload and suppression with the section and size found now; a new one
/// gets a new bolt (`Bolt<n>`) preloaded by [`proposed_preload`]; an
/// automatic bolt found no more is dropped.
pub fn merge_found_bolts(bolts: &[StudyBolt], found: Vec<FoundBolt>) -> Vec<StudyBolt> {
    let mut merged: Vec<StudyBolt> = bolts.iter().filter(|b| !b.automatic).cloned().collect();
    let mut used = vec![false; bolts.len()];
    let mut fresh = Vec::new();
    for bolt in found {
        if merged.iter().any(|b| !b.automatic && on_found(b, &bolt)) {
            continue;
        }
        let earlier = bolts
            .iter()
            .enumerate()
            .find(|(i, b)| b.automatic && !used[*i] && on_found(b, &bolt));
        let kind = BoltSpec::Body {
            body: bolt.body,
            occurrence: bolt.occurrence,
            section: Some(bolt.section),
        };
        match earlier {
            Some((i, earlier)) => {
                used[i] = true;
                merged.push(StudyBolt {
                    kind,
                    nominal: Some(bolt.nominal),
                    resolved: None,
                    ..earlier.clone()
                });
            }
            None => fresh.push((kind, bolt.nominal)),
        }
    }
    for (kind, nominal) in fresh {
        let name = (1..)
            .map(|n| format!("Bolt{n}"))
            .find(|n| !merged.iter().any(|b| b.name == *n))
            .expect("a free name");
        merged.push(StudyBolt {
            name,
            kind,
            preload: PreloadSpec::Force {
                force: proposed_preload(&nominal),
            },
            suppressed: false,
            automatic: true,
            nominal: Some(nominal),
            resolved: None,
        });
    }
    merged
}

#[cfg(test)]
#[path = "bolt_finder_tests.rs"]
mod tests;
