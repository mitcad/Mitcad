// SPDX-License-Identifier: MIT
//! Toolpath patterns of a mill setup (PT1, `docs/cam.md` "Toolpath
//! patterns", engine `mitcad_cam::pattern`): a run of the setup's
//! operations (standing together in its list) cut again at more places of
//! the work XY, Linear, Grid or Circular. A direction or an axis is picked
//! in the design and follows it, or given in numbers. Copy 1 is the
//! operations as they are; only the setup's program makes the copies, so
//! the post, the simulation, the run-alone check and the machine check all
//! see them, and an edited operation changes every copy. A setup without
//! patterns is written as before.

use std::ops::Not;

use serde::{Deserialize, Serialize};

use super::{CamSetup, CamValue};
use crate::features::OccurrencePath;
use crate::features::geom_ref::GeomRef;
use crate::placed_references::PlacedReference;
use mitcad_cam::pattern::PatternKind;
pub use mitcad_cam::pattern::PatternOrder;

/// The most patterns a setup has.
pub const MAX_PATTERNS: usize = 100;
/// The gap between copies when no spacing is given: the stock's size
/// along the direction plus this (mm).
pub const AUTO_GAP: f64 = 10.0;

fn along_x() -> CamPatternDirection {
    CamPatternDirection::Numbers([1.0, 0.0])
}

fn along_y() -> CamPatternDirection {
    CamPatternDirection::Numbers([0.0, 1.0])
}

fn two() -> CopyCount {
    CopyCount::Number(2)
}

fn yes() -> bool {
    true
}

fn is_yes(value: &bool) -> bool {
    *value
}

/// A direction the copies go along, across the work Z.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CamPatternDirection {
    /// In the setup's work X and Y, any length but zero.
    Numbers([f64; 2]),
    Picked(Box<PickedDirection>),
}

/// A direction picked in the design: a straight edge, a sketch line, an
/// axis, or a flat face's or a plane's normal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PickedDirection {
    pub at: GeomRef,
    /// The occurrence it was picked in (see [`super::CamInput`]).
    #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
    pub occurrence: OccurrencePath,
    /// The copies go the other way.
    #[serde(default, skip_serializing_if = "Not::not")]
    pub flip: bool,
}

/// The axis the copies go round, along the work Z.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CamPatternAxis {
    /// Where it stands in the setup's work X and Y.
    Numbers([f64; 2]),
    Picked(Box<PickedAxis>),
}

/// An axis picked in the design: a round edge, a cylinder's face, a
/// straight edge or an axis along the work Z, or a point it goes through.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PickedAxis {
    pub at: GeomRef,
    /// The occurrence it was picked in.
    #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
    pub occurrence: OccurrencePath,
}

/// How many copies: a whole number, kept as one, or a value that comes to
/// one (an expression, which may name parameters).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CopyCount {
    Number(u32),
    Value(CamValue),
}

fn is_by_operation(order: &PatternOrder) -> bool {
    *order == PatternOrder::ByOperation
}

/// Where the copies are. A spacing left out is the stock's size along the
/// direction plus [`AUTO_GAP`]; an angle left out a full circle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum CamPatternKind {
    Linear {
        #[serde(default = "along_x")]
        direction: CamPatternDirection,
        #[serde(default = "two")]
        count: CopyCount,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        spacing: Option<CamValue>,
    },
    Grid {
        #[serde(default = "along_x")]
        direction: CamPatternDirection,
        #[serde(default = "two")]
        count: CopyCount,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        spacing: Option<CamValue>,
        #[serde(default = "along_y")]
        direction2: CamPatternDirection,
        #[serde(default = "two")]
        count2: CopyCount,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        spacing2: Option<CamValue>,
    },
    /// Copies round an axis along the work Z, counter-clockwise seen from
    /// above for an angle above zero, spread over it as the design's
    /// Circular Pattern spreads them.
    Circular {
        axis: CamPatternAxis,
        #[serde(default = "two")]
        count: CopyCount,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        angle: Option<CamValue>,
        /// Each copy turned about the axis; off: only moved, the stock's
        /// center going round it.
        #[serde(default = "yes", skip_serializing_if = "is_yes")]
        rotate_copies: bool,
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

impl CamPatternKind {
    /// Whether it says nothing that patterns did not from the start:
    /// directions and quantities in numbers, no circle.
    fn is_plain(&self) -> bool {
        let plain = |direction: &CamPatternDirection, count: &CopyCount| {
            matches!(direction, CamPatternDirection::Numbers(_))
                && matches!(count, CopyCount::Number(_))
        };
        match self {
            CamPatternKind::Linear {
                direction, count, ..
            } => plain(direction, count),
            CamPatternKind::Grid {
                direction,
                count,
                direction2,
                count2,
                ..
            } => plain(direction, count) && plain(direction2, count2),
            CamPatternKind::Circular { .. } => false,
        }
    }

    /// Its picks: the directions in their order, or the axis.
    pub(crate) fn picks(&self) -> Vec<PatternPick<'_>> {
        fn direction(direction: &CamPatternDirection) -> Option<PatternPick<'_>> {
            match direction {
                CamPatternDirection::Numbers(_) => None,
                CamPatternDirection::Picked(p) => Some(PatternPick {
                    at: &p.at,
                    occurrence: &p.occurrence,
                    axis: false,
                }),
            }
        }
        match self {
            CamPatternKind::Linear { direction: d, .. } => direction(d).into_iter().collect(),
            CamPatternKind::Grid {
                direction: d,
                direction2,
                ..
            } => direction(d)
                .into_iter()
                .chain(direction(direction2))
                .collect(),
            CamPatternKind::Circular { axis, .. } => match axis {
                CamPatternAxis::Numbers(_) => Vec::new(),
                CamPatternAxis::Picked(p) => vec![PatternPick {
                    at: &p.at,
                    occurrence: &p.occurrence,
                    axis: true,
                }],
            },
        }
    }

    /// Picked directions and a picked axis in the numbers they come to now
    /// (`made`: this pattern worked out), for where the design they are
    /// picked in is not.
    pub fn put_in_numbers(&mut self, made: &PatternKind) {
        let put = |direction: &mut CamPatternDirection, numbers: &[f64; 2]| {
            if matches!(direction, CamPatternDirection::Picked(_)) {
                *direction = CamPatternDirection::Numbers(*numbers);
            }
        };
        match (self, made) {
            (
                CamPatternKind::Linear { direction, .. },
                PatternKind::Linear {
                    direction: numbers, ..
                },
            ) => put(direction, numbers),
            (
                CamPatternKind::Grid {
                    direction,
                    direction2,
                    ..
                },
                PatternKind::Grid {
                    direction: numbers,
                    direction2: numbers2,
                    ..
                },
            ) => {
                put(direction, numbers);
                put(direction2, numbers2);
            }
            (CamPatternKind::Circular { axis, .. }, PatternKind::Circular { center, .. }) => {
                if matches!(axis, CamPatternAxis::Picked(_)) {
                    *axis = CamPatternAxis::Numbers(*center);
                }
            }
            _ => {}
        }
    }

    /// Its quantities as values, a whole number as the value it is, so that
    /// one is compared with an expression as any two values are.
    pub fn quantities_as_values(&mut self) {
        fn value(count: &mut CopyCount) {
            if let CopyCount::Number(n) = *count {
                *count = CopyCount::Value(CamValue::Number(f64::from(n)));
            }
        }
        match self {
            CamPatternKind::Linear { count, .. } | CamPatternKind::Circular { count, .. } => {
                value(count);
            }
            CamPatternKind::Grid { count, count2, .. } => {
                value(count);
                value(count2);
            }
        }
    }

    /// Leaves picked directions for the ones a new pattern has; whether the
    /// pattern can stay: one round a picked axis has no place without it.
    pub(super) fn leave_picks(&mut self) -> bool {
        let leave = |direction: &mut CamPatternDirection, then: fn() -> CamPatternDirection| {
            if matches!(direction, CamPatternDirection::Picked(_)) {
                *direction = then();
            }
        };
        match self {
            CamPatternKind::Linear { direction, .. } => leave(direction, along_x),
            CamPatternKind::Grid {
                direction,
                direction2,
                ..
            } => {
                leave(direction, along_x);
                leave(direction2, along_y);
            }
            CamPatternKind::Circular { axis, .. } => {
                return matches!(axis, CamPatternAxis::Numbers(_));
            }
        }
        true
    }

    /// Whether a direction or the axis is picked in the design.
    pub fn is_picked(&self) -> bool {
        !self.picks().is_empty()
    }

    /// The references of [`CamPatternKind::picks`], in the same order.
    pub(crate) fn placed_references_mut(&mut self) -> Vec<PlacedReference<'_>> {
        fn direction(direction: &mut CamPatternDirection) -> Option<PlacedReference<'_>> {
            match direction {
                CamPatternDirection::Numbers(_) => None,
                CamPatternDirection::Picked(p) => {
                    let PickedDirection {
                        at,
                        occurrence,
                        flip: _,
                    } = &mut **p;
                    Some(PlacedReference::geometry(at, occurrence))
                }
            }
        }
        match self {
            CamPatternKind::Linear { direction: d, .. } => direction(d).into_iter().collect(),
            CamPatternKind::Grid {
                direction: d,
                direction2,
                ..
            } => direction(d)
                .into_iter()
                .chain(direction(direction2))
                .collect(),
            CamPatternKind::Circular { axis, .. } => match axis {
                CamPatternAxis::Numbers(_) => Vec::new(),
                CamPatternAxis::Picked(p) => {
                    let PickedAxis { at, occurrence } = &mut **p;
                    vec![PlacedReference::geometry(at, occurrence)]
                }
            },
        }
    }
}

/// A pick of a pattern: a direction, or the axis it goes round.
pub(crate) struct PatternPick<'a> {
    pub at: &'a GeomRef,
    pub occurrence: &'a OccurrencePath,
    pub axis: bool,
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

impl CamPattern {
    /// Without where its copies are, their order and their work offsets:
    /// what an operation's own toolpath does not follow. Its name, its
    /// operations and whether it is suppressed stay: a drilling is checked
    /// against what its pattern drills.
    pub fn leave_places(&mut self) {
        self.kind = CamPatternKind::default();
        self.order = PatternOrder::default();
        self.skipped.clear();
        self.work_offsets = false;
    }
}

impl CamSetup {
    /// Whether every pattern of the setup is of the kind that designs kept
    /// before directions were picked, quantities took expressions and
    /// copies went round a circle: an operation generated then is known by
    /// the setup with its patterns whole.
    pub fn patterns_are_plain(&self) -> bool {
        self.patterns.iter().all(|p| p.kind.is_plain())
    }

    /// A copy of the setup whose patterns cut only the copies `numbers`
    /// (idea B3, a post of some copies): every other copy skipped, as
    /// Skipped Copies counts them. `total` tells how many copies a pattern
    /// has now. Refused without a pattern, with no number, or with one no
    /// pattern has.
    pub fn with_only_copies(
        &self,
        numbers: &[u32],
        total: impl Fn(&CamPattern) -> Result<u32, String>,
    ) -> Result<CamSetup, String> {
        if numbers.is_empty() {
            return Err("Name the copies to post (1 is the operations as they are).".to_owned());
        }
        let mut setup = self.clone();
        let mut most = 0;
        let mut any = false;
        for pattern in setup.patterns.iter_mut().filter(|p| !p.suppressed) {
            any = true;
            let total = total(pattern)?;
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
