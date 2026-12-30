// SPDX-License-Identifier: MIT
//! Which part of the world a standard is of, by its name (mitcad#7833): what
//! the component pickers' Standards filter goes by (`docs/libraries.md`,
//! "Standards by region"), and what a Build part is named by where its row
//! has standards of several regions (mitcad#7938, [`ChosenStandard`]).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::library::LibraryRow;

/// Where a standard is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StandardsRegion {
    /// ISO and IEC: in use everywhere.
    International,
    Europe,
    NorthAmerica,
    Japan,
    Korea,
    China,
    India,
}

impl StandardsRegion {
    /// The one a manifest or MitCad Cloud names.
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "international" => Some(Self::International),
            "europe" => Some(Self::Europe),
            "north_america" => Some(Self::NorthAmerica),
            "japan" => Some(Self::Japan),
            "korea" => Some(Self::Korea),
            "china" => Some(Self::China),
            "india" => Some(Self::India),
            _ => None,
        }
    }

    /// Its name in a manifest.
    pub fn name(self) -> &'static str {
        match self {
            Self::International => "international",
            Self::Europe => "europe",
            Self::NorthAmerica => "north_america",
            Self::Japan => "japan",
            Self::Korea => "korea",
            Self::China => "china",
            Self::India => "india",
        }
    }

    /// The region of a standards body, by the letters its standards start
    /// with.
    fn of_body(letters: &str) -> Option<Self> {
        match letters {
            "ISO" | "IEC" => Some(Self::International),
            "EN" | "DIN" | "BS" | "NF" | "SFS" | "SS" | "UNI" => Some(Self::Europe),
            "ASME" | "ANSI" | "ASTM" | "NEMA" | "AISC" | "SAE" | "AWWA" | "MSS" | "API" => {
                Some(Self::NorthAmerica)
            }
            "JIS" => Some(Self::Japan),
            "KS" => Some(Self::Korea),
            "GB" | "JB" => Some(Self::China),
            "IS" => Some(Self::India),
            _ => None,
        }
    }
}

/// The regions that the bodies named in `words` are of. A European edition
/// of an ISO or IEC standard (EN ISO, DIN ISO) is that standard:
/// international alone. Another country's (KS C IEC, JIS B ISO) is of the
/// country too, whose own name it is.
fn regions_of_bodies<'a>(words: impl Iterator<Item = &'a str>) -> BTreeSet<StandardsRegion> {
    let mut regions: BTreeSet<StandardsRegion> =
        words.filter_map(StandardsRegion::of_body).collect();
    if regions.contains(&StandardsRegion::International) {
        regions.remove(&StandardsRegion::Europe);
    }
    regions
}

/// The regions of the standards a text names, as people write them:
/// `EN 1092-1`, `ISO 4762 / DIN 912`, `GB/T 879.1`, `KS C IEC 60072-1`. A
/// body counts in capitals, before its standard's number.
pub fn regions_in(text: &str) -> BTreeSet<StandardsRegion> {
    let mut found = BTreeSet::new();
    // Bodies without a number of their own: the GB of GB/T 879.1, the ANSI
    // of ANSI/ASME B18.2.1. They count when a number comes next.
    let mut waiting = BTreeSet::new();
    for piece in text.split(['/', ',', ';', '(']) {
        let number = piece.find(|c: char| c.is_ascii_digit());
        let words = || {
            piece[..number.unwrap_or(piece.len())]
                .split(|c: char| !c.is_alphabetic())
                .filter(|word| !word.is_empty())
        };
        if number.is_some() {
            found.append(&mut waiting);
            found.extend(regions_of_bodies(words()));
        } else if words().all(|word| StandardsRegion::of_body(word).is_some()) {
            waiting.extend(regions_of_bodies(words()));
        } else {
            waiting.clear();
        }
    }
    found
}

/// The regions of the `standards` a component without the field names, in
/// the order of [`StandardsRegion`]. None: not known.
pub fn regions_of_standards<'a>(
    standards: impl IntoIterator<Item = &'a str>,
) -> Option<Vec<StandardsRegion>> {
    let regions: BTreeSet<StandardsRegion> = standards.into_iter().flat_map(regions_in).collect();
    (!regions.is_empty()).then(|| regions.into_iter().collect())
}

/// What a Build part is named by where its row has several standards
/// (mitcad#7938), kept with the part: the row's first standard of the region
/// the part was placed for, and that region, by which the part is named in
/// another row and the fasteners placed with it later.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChosenStandard {
    /// The standard; empty when the row it was placed in has none of the
    /// region.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<StandardsRegion>,
}

impl LibraryRow {
    /// The row's first standard of a region; None when it has none.
    pub fn standard_of(&self, region: StandardsRegion) -> Option<&str> {
        self.standards
            .iter()
            .map(|s| s.trim())
            .find(|s| regions_in(s).contains(&region))
    }

    /// The standard a part placed with `chosen` is named by: the chosen one
    /// when the row has it, else the row's first of the chosen region, else
    /// its first, as without a choice.
    pub fn standard_by(&self, chosen: Option<&ChosenStandard>) -> Option<&str> {
        let Some(chosen) = chosen else {
            return self.named_standard("");
        };
        let own = !chosen.name.trim().is_empty() && self.has_standard(&chosen.name);
        let of_region = || chosen.region.and_then(|region| self.standard_of(region));
        if own {
            self.named_standard(&chosen.name)
        } else {
            of_region().or_else(|| self.named_standard(""))
        }
    }
}
