// SPDX-License-Identifier: MIT
//! Which part of the world a component's standards are of (mitcad#7833):
//! what the pickers' Standards filter goes by (`docs/libraries.md`,
//! "Standards by region").
//!
//! A component says it itself in the manifest's `standards_regions`.
//! Without the field it is read from the standards it and its rows name,
//! and from nothing else. No standard of a body the model knows
//! (`mitcad_model::standards_region`) is no answer, and the filter shows
//! such a component always. It is read apart from the units
//! ([`super::units`]): piping has a region.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

// Of one standard by its name: the model's, which names Build's parts by it
// too (mitcad#7938).
pub use mitcad_model::standards_region::{StandardsRegion as Region, regions_of_standards};

use super::manifest::ManifestComponent;

/// A manifest's `standards_regions`: anything but a list of the regions'
/// names refuses the manifest with the reason.
pub(super) fn standards_regions_field<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<Vec<Region>>, D::Error> {
    use serde::de::Error;
    let value = serde_json::Value::deserialize(d)?;
    let refused = |what: &serde_json::Value| {
        D::Error::custom(format!(
            "standards_regions is a list of international, europe, north_america, japan, korea, china and india, not {what}"
        ))
    };
    let Some(list) = value.as_array() else {
        return Err(refused(&value));
    };
    let mut regions = Vec::new();
    for one in list {
        match one.as_str().and_then(Region::named) {
            Some(region) => regions.push(region),
            None => return Err(refused(one)),
        }
    }
    Ok(Some(regions))
}

impl ManifestComponent {
    /// Where the component's standards are of: its own `standards_regions`,
    /// each once in the order of [`Region`], else those its `standard` and
    /// its rows' `standards` name. None when not known (an empty list says
    /// so too).
    pub fn regions(&self) -> Option<Vec<Region>> {
        if let Some(own) = &self.standards_regions {
            let own: BTreeSet<Region> = own.iter().copied().collect();
            return (!own.is_empty()).then(|| own.into_iter().collect());
        }
        let rows = self.row_standards(&[]);
        regions_of_standards(
            std::iter::once(self.standard.as_str()).chain(rows.iter().map(String::as_str)),
        )
    }
}

/// The regions of each of the `standards` that rows are tagged with, those
/// not known left out: by which a picker names a size the way its user's
/// region does.
pub(crate) fn regions_by_standard(standards: &[String]) -> BTreeMap<&str, Vec<Region>> {
    standards
        .iter()
        .filter_map(|one| Some((one.as_str(), regions_of_standards([one.as_str()])?)))
        .collect()
}
