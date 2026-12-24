// SPDX-License-Identifier: MIT
//! Toolpath patterns of a mill setup (PT1, `docs/cam.md` "Toolpath
//! patterns", engine `mitcad_cam::pattern`): a run of the setup's
//! operations (standing together in its list) cut again at more places of
//! the work XY, Linear or Grid. Copy 1 is the operations as they are; only
//! the setup's program makes the copies, so the post, the simulation, the
//! run-alone check and the machine check all see them, and an edited
//! operation changes every copy. A setup without patterns is written as
//! before.

use std::ops::Not;

use serde::{Deserialize, Serialize};

use super::{CamSetup, CamValue};
pub use mitcad_cam::pattern::PatternOrder;

/// The most patterns a setup has.
pub const MAX_PATTERNS: usize = 100;
/// The gap between copies when no spacing is given: the stock's size
/// along the direction plus this (mm).
pub const AUTO_GAP: f64 = 10.0;

fn along_x() -> [f64; 2] {
    [1.0, 0.0]
}

fn along_y() -> [f64; 2] {
    [0.0, 1.0]
}

fn two() -> u32 {
    2
}

fn is_by_operation(order: &PatternOrder) -> bool {
    *order == PatternOrder::ByOperation
}

/// Where the copies are. A direction is in the setup's work X and Y (any
/// length but zero); a spacing left out is the stock's size along the
/// direction plus [`AUTO_GAP`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum CamPatternKind {
    Linear {
        #[serde(default = "along_x")]
        direction: [f64; 2],
        #[serde(default = "two")]
        count: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        spacing: Option<CamValue>,
    },
    Grid {
        #[serde(default = "along_x")]
        direction: [f64; 2],
        #[serde(default = "two")]
        count: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        spacing: Option<CamValue>,
        #[serde(default = "along_y")]
        direction2: [f64; 2],
        #[serde(default = "two")]
        count2: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        spacing2: Option<CamValue>,
    },
}

impl Default for CamPatternKind {
    fn default() -> Self {
        CamPatternKind::Linear {
            direction: along_x(),
            count: two(),
            spacing: None,
        }
    }
}

fn pattern_name() -> String {
    "Pattern".to_owned()
}

/// A pattern of a setup's operations (by id, standing together in the
/// setup's list; they are cut in the list's order).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CamPattern {
    #[serde(default = "pattern_name")]
    pub name: String,
    pub operations: Vec<u32>,
    #[serde(default)]
    pub kind: CamPatternKind,
    /// Order by operation (each operation on every copy before the next,
    /// the default), preserve order (every operation on one copy before
    /// the next copy) or order by tool (as by operation, the operations
    /// sorted by their tool first, never one ahead of what it depends on:
    /// PT3).
    #[serde(default, skip_serializing_if = "is_by_operation")]
    pub order: PatternOrder,
    /// Copies left out, by number (1: the operations as they are).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<u32>,
    /// Off: only the operations as they are (copy 1) are cut.
    #[serde(default, skip_serializing_if = "Not::not")]
    pub suppressed: bool,
    /// A work offset per copy (G55 for copy 2 of a setup in G54 …) in place
    /// of shifted moves.
    #[serde(default, skip_serializing_if = "Not::not")]
    pub work_offsets: bool,
}

impl CamSetup {
    /// A copy of the setup whose patterns cut only the copies `numbers`
    /// (idea B3, a post of some copies): every other copy skipped, as
    /// Skipped Copies counts them. Refused without a pattern, with no
    /// number, or with one no pattern has.
    pub fn with_only_copies(&self, numbers: &[u32]) -> Result<CamSetup, String> {
        if numbers.is_empty() {
            return Err("Name the copies to post (1 is the operations as they are).".to_owned());
        }
        let mut setup = self.clone();
        let mut most = 0;
        let mut any = false;
        for pattern in setup.patterns.iter_mut().filter(|p| !p.suppressed) {
            any = true;
            let total = match &pattern.kind {
                CamPatternKind::Linear { count, .. } => *count,
                CamPatternKind::Grid { count, count2, .. } => count * count2,
            };
            most = most.max(total);
            for n in 1..=total {
                if !numbers.contains(&n) && !pattern.skipped.contains(&n) {
                    pattern.skipped.push(n);
                }
            }
            pattern.skipped.sort_unstable();
        }
        if !any {
            return Err("The setup has no toolpath pattern: post it whole.".to_owned());
        }
        if let Some(n) = numbers.iter().find(|n| **n == 0 || **n > most) {
            return Err(format!(
                "There is no copy {n}: the pattern has {most} copies."
            ));
        }
        Ok(setup)
    }

    /// The pattern an operation is in, by index.
    pub fn pattern_of(&self, operation: u32) -> Option<usize> {
        self.patterns
            .iter()
            .position(|p| p.operations.contains(&operation))
    }

    /// The operations cut at every copy together with `operation`: those of
    /// its pattern, when it is in one that is not suppressed.
    pub fn copied_with(&self, operation: u32) -> Option<&CamPattern> {
        self.pattern_of(operation)
            .map(|p| &self.patterns[p])
            .filter(|p| !p.suppressed)
    }

    /// What is wrong with how the setup's patterns stand: one with no
    /// operations or one the setup does not have, an operation in two, a
    /// pattern's operations not together in the setup's list. The values
    /// are checked where the setup's frame is known.
    pub fn check_patterns_together(&self) -> Result<(), String> {
        if self.patterns.len() > MAX_PATTERNS {
            return Err(format!("A setup has at most {MAX_PATTERNS} patterns."));
        }
        for (k, pattern) in self.patterns.iter().enumerate() {
            if pattern.name.trim().is_empty() {
                return Err("A pattern needs a name.".to_owned());
            }
            if pattern.operations.is_empty() {
                return Err(format!("{} has no operations.", pattern.name));
            }
            let mut places = Vec::with_capacity(pattern.operations.len());
            for id in &pattern.operations {
                let Some(place) = self.operations.iter().position(|o| o.id == *id) else {
                    return Err(format!(
                        "{} has an operation the setup does not have.",
                        pattern.name
                    ));
                };
                if places.contains(&place) {
                    return Err(format!(
                        "{} has {} twice.",
                        pattern.name, self.operations[place].name
                    ));
                }
                if let Some(other) = self.patterns[..k]
                    .iter()
                    .find(|p| p.operations.contains(id))
                {
                    return Err(format!(
                        "{} is in {} and {}: an operation is in one pattern only.",
                        self.operations[place].name, other.name, pattern.name
                    ));
                }
                places.push(place);
            }
            places.sort_unstable();
            if let Some(gap) = places.windows(2).find(|w| w[1] != w[0] + 1) {
                return Err(format!(
                    "{}'s operations must stand together in the setup: {} is between them.",
                    pattern.name,
                    self.operations[gap[0] + 1].name
                ));
            }
        }
        Ok(())
    }

    /// Takes an operation leaving the setup out of its pattern; a pattern
    /// left with none goes too.
    pub fn operation_leaves_patterns(&mut self, operation: u32) {
        for pattern in &mut self.patterns {
            pattern.operations.retain(|id| *id != operation);
        }
        self.patterns.retain(|p| !p.operations.is_empty());
    }
}

/// The unit length of a direction, none for one of no length.
pub fn unit(direction: [f64; 2]) -> Option<[f64; 2]> {
    let length = direction[0].hypot(direction[1]);
    (length.is_finite() && length > 1e-9).then(|| [direction[0] / length, direction[1] / length])
}

/// The spacing when none is given: the stock (work X and Y from `min` to
/// `max`) along the direction plus [`AUTO_GAP`].
pub fn auto_spacing(direction: [f64; 2], min: [f64; 3], max: [f64; 3]) -> f64 {
    let u = unit(direction).unwrap_or([1.0, 0.0]);
    u[0].abs() * (max[0] - min[0]) + u[1].abs() * (max[1] - min[1]) + AUTO_GAP
}
