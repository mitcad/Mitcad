// SPDX-License-Identifier: MIT
//! A saw plan: a cut sheet whose rectangular parts are cut with straight
//! cuts from edge to edge on a table or panel saw ([`CutSheet::saw`]).
//!
//! The design keeps what was asked (the sheets there are, the saw's kerf,
//! the trimmed edges, the parts with how many and which way their grain
//! runs) and what came of it: for each thickness and material the sheets,
//! each a tree of cuts, with the measures they were worked out from
//! ([`SawnPlan`]). The parts follow the model; a plan whose measures are
//! others since is out of date and is planned again by a command, never by
//! itself.
//!
//! [`CutSheet::saw`]: super::cut_sheet_def::CutSheet::saw

use serde::{Deserialize, Serialize};

use super::P2;
use crate::cam::CamValue;
use crate::cam::nest::PartGrain;
use crate::ids::BodyUid;

/// The saw's kerf of a new plan, mm.
pub const DEFAULT_KERF: f64 = 4.0;
/// A strip left over at a sheet's edge that is narrower than this is told,
/// mm: a sheet a little smaller than its nominal size would not do.
pub const DEFAULT_NARROW: f64 = 10.0;
/// The sheets of a new plan, mm.
pub const DEFAULT_SHEET: P2 = [1220.0, 2440.0];
/// How many of one part a plan takes at most.
pub const MAX_COUNT: u32 = 10_000;

fn is_false(value: &bool) -> bool {
    !*value
}

fn free() -> PartGrain {
    PartGrain::Free
}

fn is_free(grain: &PartGrain) -> bool {
    *grain == PartGrain::Free
}

/// What a saw plan keeps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SawPlan {
    /// The sheets there are.
    pub stocks: Vec<SawStock>,
    pub kerf: CamValue,
    /// What is trimmed off each edge of a sheet first.
    pub trim: CamValue,
    /// A strip left over narrower than this is told.
    pub narrow: CamValue,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<SawPart>,
    /// What came of it; none before it is planned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sawn: Option<SawnPlan>,
}

impl Default for SawPlan {
    fn default() -> Self {
        Self {
            stocks: vec![SawStock {
                width: DEFAULT_SHEET[0].into(),
                height: DEFAULT_SHEET[1].into(),
                count: None,
                thickness: None,
            }],
            kerf: DEFAULT_KERF.into(),
            trim: 0.0.into(),
            narrow: DEFAULT_NARROW.into(),
            parts: Vec::new(),
            sawn: None,
        }
    }
}

/// A size of sheet; its grain runs along its longer side.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SawStock {
    pub width: CamValue,
    pub height: CamValue,
    /// How many there are of each thickness and material; as many as
    /// needed when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    /// Only for parts of this thickness; for every one when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thickness: Option<CamValue>,
}

/// A sheet part of the plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SawPart {
    pub body: BodyUid,
    /// How many; as many as the design places when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    /// Its side along the sheet's grain: its longer one (`length`), its
    /// shorter one (`width`), or either (`free`).
    #[serde(default = "free", skip_serializing_if = "is_free")]
    pub grain: PartGrain,
    /// Made of other material: listed, not cut from the sheets.
    #[serde(default, skip_serializing_if = "is_false")]
    pub left_out: bool,
    /// A part that is no rectangle is sawn as the rectangle around it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub around: bool,
}

/// A plan worked out, with what it was worked out from (mm).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SawnPlan {
    pub kerf: f64,
    pub trim: f64,
    /// Each stock's shorter and longer side.
    pub stocks: Vec<P2>,
    /// Each part of [`SawPlan::parts`] that is sawn.
    pub parts: Vec<SawnPart>,
    pub groups: Vec<SawnGroup>,
}

/// A part as it was sawn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SawnPart {
    /// Its place in [`SawPlan::parts`].
    pub part: usize,
    /// Its longer and shorter side.
    pub size: P2,
    pub count: u32,
    pub thickness: f64,
    pub material: String,
}

/// The sheets of one thickness and material.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SawnGroup {
    pub thickness: f64,
    pub material: String,
    pub kinds: Vec<SawnKind>,
    pub sheets: Vec<SawnSheet>,
    /// No plan takes fewer sheets than this.
    pub bound: usize,
}

impl SawnGroup {
    /// How many sheets it takes.
    pub fn count(&self) -> usize {
        self.sheets.iter().map(|s| s.copies as usize).sum()
    }
}

/// Parts of one size that are sawn alike, each a place in
/// [`SawPlan::parts`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SawnKind {
    pub size: P2,
    pub parts: Vec<usize>,
}

/// A sheet and how many are cut like it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SawnSheet {
    /// Its place in [`SawPlan::stocks`].
    pub stock: usize,
    pub copies: u32,
    pub cuts: usize,
    /// How often the fence is set.
    pub settings: usize,
    /// The sheet inside its trimmed edges.
    pub piece: SawnPiece,
}

/// A piece of a sheet: `at` its lower left corner and `size`, along the
/// sheet's shorter and longer side.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SawnPiece {
    pub at: P2,
    pub size: P2,
    pub of: SawnOf,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SawnOf {
    /// A part of a kind ([`SawnGroup::kinds`]).
    Part(usize),
    /// Left over.
    Waste,
    /// Cut into these beside each other along the sheet's shorter side: the
    /// cuts run along its longer one.
    Lengthwise(Vec<SawnPiece>),
    /// Cut into these one after another along the sheet's longer side.
    Across(Vec<SawnPiece>),
}

impl SawnPiece {
    /// Its parts and what is left over, in the order they are cut.
    pub fn leaves(&self) -> Vec<&SawnPiece> {
        match &self.of {
            SawnOf::Lengthwise(pieces) | SawnOf::Across(pieces) => {
                pieces.iter().flat_map(SawnPiece::leaves).collect()
            }
            _ => vec![self],
        }
    }

    pub fn area(&self) -> f64 {
        self.size[0] * self.size[1]
    }
}

impl SawPlan {
    /// Why the plan cannot be kept, if it cannot.
    pub fn check(&self) -> Result<(), String> {
        if self.stocks.is_empty() {
            return Err("a saw plan needs a size of sheet".to_owned());
        }
        if self.stocks.iter().any(|s| s.count == Some(0)) {
            return Err("a size of sheet needs at least one sheet".to_owned());
        }
        for (i, part) in self.parts.iter().enumerate() {
            if self.parts[..i].iter().any(|p| p.body == part.body) {
                return Err("a component is in the saw plan more than once".to_owned());
            }
            if part.count.is_some_and(|n| n > MAX_COUNT) {
                return Err(format!(
                    "a saw plan takes at most {MAX_COUNT} of a component"
                ));
            }
        }
        let Some(sawn) = &self.sawn else {
            return Ok(());
        };
        let kept = sawn.parts.iter().all(|p| p.part < self.parts.len())
            && sawn.stocks.len() == self.stocks.len()
            && sawn.groups.iter().all(|group| {
                group
                    .kinds
                    .iter()
                    .all(|k| k.parts.iter().all(|p| *p < self.parts.len()))
                    && group.sheets.iter().all(|s| {
                        s.stock < self.stocks.len()
                            && s.piece.leaves().iter().all(|leaf| match leaf.of {
                                SawnOf::Part(kind) => kind < group.kinds.len(),
                                _ => true,
                            })
                    })
            });
        if kept {
            Ok(())
        } else {
            Err("the saw plan's sheets do not match its components".to_owned())
        }
    }
}
