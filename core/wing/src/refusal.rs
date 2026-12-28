// SPDX-License-Identifier: MIT
//! Why a structure cannot be made (`docs/wings.md`, "What the panel asks").

use crate::spec::RibKey;

/// A sentence for a person, and what of the definition it is about, so that
/// nobody has to read that out of the sentence. The numbers are those of the
/// ids: 1 for `s1`, and for `r1`. Nothing is named when it is about the wing
/// or the whole structure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub message: String,
    pub spars: Vec<u32>,
    /// Rib groups.
    pub groups: Vec<u32>,
    /// One rib of the group.
    pub rib: Option<RibKey>,
}

fn with(numbers: &mut Vec<u32>, number: u32) {
    if !numbers.contains(&number) {
        numbers.push(number);
    }
}

impl Refusal {
    /// About the spar with this number, too.
    pub fn spar(why: impl Into<Self>, number: u32) -> Self {
        let mut why = why.into();
        with(&mut why.spars, number);
        why
    }

    /// About the rib group with this number, too.
    pub fn group(why: impl Into<Self>, number: u32) -> Self {
        let mut why = why.into();
        with(&mut why.groups, number);
        why
    }

    /// About this rib and with it its group.
    pub fn rib(why: impl Into<Self>, key: RibKey) -> Self {
        let mut why = Self::group(why, key.group);
        why.rib = Some(key);
        why
    }
}

impl From<String> for Refusal {
    fn from(message: String) -> Self {
        Self {
            message,
            spars: Vec::new(),
            groups: Vec::new(),
            rib: None,
        }
    }
}

/// The sentence alone, where nothing more can be told.
impl From<Refusal> for String {
    fn from(why: Refusal) -> Self {
        why.message
    }
}
