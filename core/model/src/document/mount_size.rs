// SPDX-License-Identifier: MIT
//! A part's size chosen by the hole it is placed in (mitcad#6398;
//! `reference/linked-designs.md`, "Placing on a hole frame"): a placement's
//! `size` `by_diameter`. The part's own frame (a `shaft` one) gives its
//! diameter in each size, the hole its mount frame's diameter, else its
//! round wall's or its rim's. The size is the largest one that goes into
//! the hole with at most [`HOLE_CLEARANCE`] to spare, the clearance Mount
//! Component lets a shaft have without a warning.
//!
//! Only what sets the diameter is chosen: in a closed table the row with
//! that diameter whose other options (a length) are the ones asked for, in
//! an open one the value of the option that sets it. No size, or none with
//! the other options, is refused in words; nothing else is tried. The size
//! is chosen when the part is placed: it is then the component's row and
//! options, which Edit Options changes as any other's.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::component_options::trial_values_in;
use super::library_parts::LibraryPart;
use super::mount_setup::{MOUNT_TOLERANCE, same_hole_diameter};
use super::mounts::{MountInput, MountOptions, MountSource, listed_mounts};
use super::{DocState, Document, ModelError, invalid};
use crate::configurations::{ConfigurationRow, Configurations, Domain, constant_text_in};
use crate::features::joint::{MountKind, evaluated_mount_of};
use crate::features::{FeatureDef, ValueInput};
use crate::ids::FeatureUid;
use crate::kernel::Kernel;
use crate::library::LibraryRequest;
use crate::parameters::Parameters;
use crate::part_options::configure_state;
use mitcad_model_base::internal::configurations::apply_values;

/// How much smaller than its hole a shaft may be, mm: more is a warning in
/// Mount Component and no size of a placement's By Diameter.
pub const HOLE_CLEARANCE: f64 = 0.5;

/// How a placement chooses the part's size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MountSize {
    /// By the diameter of the hole it goes into.
    ByDiameter,
}

/// The size a hole's diameter chose: both diameters, mm, the row and the
/// options the part is then inserted with, and the options that set the
/// diameter with their values as texts (`Size`, `8`).
#[derive(Debug, Clone, PartialEq)]
pub struct FittedSize {
    pub hole: f64,
    pub diameter: f64,
    pub config: Option<String>,
    pub parameters: Option<BTreeMap<String, ValueInput>>,
    pub options: Vec<(String, String)>,
}

/// A diameter for a message: to a hundredth of a millimetre.
fn mm(value: f64) -> String {
    format!("{}", (value * 100.0).round() / 100.0)
}

/// The diameter a design's mount frame gives with `parameters`.
fn diameter_with(design: &DocState, frame: FeatureUid, parameters: &Parameters) -> Option<f64> {
    let entry = design.entry(frame)?;
    let FeatureDef::JointOrigin(def) = &entry.def else {
        return None;
    };
    evaluated_mount_of(&entry.name, def, parameters)?
        .ok()?
        .diameter_mm()
}

/// The text of an option's value with `parameters`, as a row's is compared
/// with it ([`row_text`]).
fn option_now(table: &Configurations, parameters: &Parameters, option: &str) -> Option<String> {
    table.designation_values(parameters).remove(option)
}

/// The text of an option's value in a row; None when the row leaves it out.
fn row_text(row: &ConfigurationRow, parameters: &Parameters, option: &str) -> Option<String> {
    let unit = parameters
        .find(option)
        .and_then(|id| parameters.get(id))
        .map(|p| p.unit());
    constant_text_in(row.values.get(option)?, unit)
}

/// The options of a closed table's rows that set the diameter: each value
/// of the option has one diameter, and not every value the same.
fn size_options(table: &Configurations, rows: &[(&ConfigurationRow, f64)]) -> Vec<String> {
    let sets_it = |option: &String| {
        let mut seen: BTreeMap<&str, f64> = BTreeMap::new();
        for (row, diameter) in rows {
            let Some(value) = row.values.get(option) else {
                return false;
            };
            let first = *seen.entry(value.as_str()).or_insert(*diameter);
            if !same_hole_diameter(first, *diameter) {
                return false;
            }
        }
        let mut diameters = seen.into_values();
        let first = diameters.next();
        first.is_some_and(|first| diameters.any(|d| !same_hole_diameter(first, d)))
    };
    table.row_options().into_iter().filter(sets_it).collect()
}

impl<K: Kernel> Document<K> {
    /// The size a placement's `size` chooses for the part `source` with
    /// the row and options asked for; None without `size` (or when the part
    /// has not the frame asked for: the placement says so). Refused in
    /// words when the part has no size for the hole.
    pub(super) fn size_by_hole(
        &self,
        source: MountSource<'_>,
        options: Option<MountOptions<'_>>,
        input: &MountInput,
    ) -> Result<Option<FittedSize>, ModelError> {
        let Some(MountSize::ByDiameter) = input.size else {
            return Ok(None);
        };
        let (design, label, config) = match source {
            MountSource::Library(part) => {
                let request = LibraryRequest {
                    library: part.library.clone(),
                    url: part.url.clone(),
                    rev: part.rev.clone(),
                    component: part.component.clone(),
                };
                let (read, design) = self.library_options_design(&request)?;
                (design, read.name, part.config.clone())
            }
            MountSource::File { path, base } => {
                let (design, name) = self.file_design(path, base)?;
                let config = options.and_then(|o| o.config).map(str::to_owned);
                (design, name, config)
            }
        };
        let listed = listed_mounts(&design);
        let own = match &input.frame {
            Some(name) => listed.iter().find(|(_, spec)| spec.name == *name),
            None => listed.first(),
        };
        let Some((frame, spec)) = own else {
            return Ok(None);
        };
        if spec.kind != MountKind::Shaft {
            return Err(invalid(format!(
                "By Diameter sizes a component that goes into a hole, and {label} does not go \
                 into one by this mount frame"
            )));
        }
        let hole = self.hole_diameter_at(input, &label)?.ok_or_else(|| {
            invalid(
                "the hole's diameter is not known, so By Diameter cannot choose a size: click \
                 the hole's rim or choose the size",
            )
        })?;
        let given = options.map(|o| o.parameters);
        let none = BTreeMap::new();
        let (values, pinned) = trial_values_in(
            &self.state.parameters,
            &design,
            &label,
            given.unwrap_or(&none),
        )?;
        let base = configure_state(&design, &label, config.as_deref(), &values, &pinned)
            .map_err(invalid)?
            .state;
        let now = diameter_with(&design, *frame, &base.parameters).ok_or_else(|| {
            invalid(format!(
                "{label} does not give its diameter, so By Diameter cannot choose its size: \
                 choose the size"
            ))
        })?;
        let fits =
            |d: f64| d <= hole + MOUNT_TOLERANCE && hole - d <= HOLE_CLEARANCE + MOUNT_TOLERANCE;
        let table = &design.configurations;
        let by_rows = table.closed || table.options.is_empty();
        // The sizes there are: a table's rows, or the listed values of an
        // open table's option that sets the diameter.
        let mut rows: Vec<(&ConfigurationRow, f64)> = Vec::new();
        let mut listed_values: Vec<(String, String, f64)> = Vec::new();
        if by_rows {
            for row in &table.rows {
                let mut parameters = design.parameters.clone();
                if apply_values(&mut parameters, row).is_ok()
                    && let Some(d) = diameter_with(&design, *frame, &parameters)
                {
                    rows.push((row, d));
                }
            }
        } else {
            let reports = table.option_reports(&base.parameters).map_err(invalid)?;
            for report in reports.iter().filter(|r| !r.driven) {
                let (Domain::List(domain), Some(id)) =
                    (&report.domain, base.parameters.find(&report.name))
                else {
                    continue;
                };
                let mut sizes = Vec::with_capacity(domain.len());
                for value in domain {
                    let mut parameters = base.parameters.clone();
                    if parameters.set_expression(id, &value.expression).is_ok()
                        && let Some(d) = diameter_with(&design, *frame, &parameters)
                    {
                        sizes.push((report.name.clone(), value.expression.clone(), d));
                    }
                }
                if sizes.iter().any(|(_, _, d)| !same_hole_diameter(*d, now)) {
                    listed_values = sizes;
                    break;
                }
            }
        }
        let best = rows
            .iter()
            .map(|(_, d)| *d)
            .chain(listed_values.iter().map(|(_, _, d)| *d))
            .chain([now])
            .filter(|d| fits(*d))
            .max_by(f64::total_cmp)
            .ok_or_else(|| {
                invalid(format!(
                    "no size of {label} fits the hole, which is {} mm in diameter",
                    mm(hole)
                ))
            })?;
        let sizing = if by_rows {
            size_options(table, &rows)
        } else {
            listed_values
                .first()
                .map(|(name, _, _)| name.clone())
                .into_iter()
                .collect()
        };
        let mut chosen = FittedSize {
            hole,
            diameter: best,
            config,
            parameters: given.cloned(),
            options: Vec::new(),
        };
        let others = || {
            invalid(format!(
                "{label} has a size for this hole, but not with the other options chosen: change \
                 them or choose the size"
            ))
        };
        if !same_hole_diameter(now, best) {
            if by_rows {
                let kept: Vec<String> = table
                    .row_options()
                    .into_iter()
                    .filter(|o| !sizing.contains(o))
                    .collect();
                let mut found = rows.iter().filter(|(row, d)| {
                    same_hole_diameter(*d, best)
                        && kept.iter().all(|option| {
                            row_text(row, &design.parameters, option).is_none_or(|text| {
                                option_now(table, &base.parameters, option) == Some(text)
                            })
                        })
                });
                let (row, _) = found.next().ok_or_else(others)?;
                if found.next().is_some() {
                    return Err(invalid(format!(
                        "more than one size of {label} fits this hole: choose the size"
                    )));
                }
                chosen.config = Some(row.name.clone());
                if let Some(parameters) = &mut chosen.parameters {
                    for option in &sizing {
                        if let (Some(value), Some(expression)) =
                            (parameters.get_mut(option), row.values.get(option))
                        {
                            *value = ValueInput::Name(expression.clone());
                        }
                    }
                }
            } else if let Some((name, expression, _)) = listed_values
                .iter()
                .find(|(_, _, d)| same_hole_diameter(*d, best))
            {
                chosen
                    .parameters
                    .get_or_insert_with(BTreeMap::new)
                    .insert(name.clone(), ValueInput::Name(expression.clone()));
            }
        }
        // The part in that size, as the insert makes it: the diameter found
        // and no rule broken.
        let (values, pinned) = trial_values_in(
            &self.state.parameters,
            &design,
            &label,
            chosen.parameters.as_ref().unwrap_or(&none),
        )?;
        let made = configure_state(&design, &label, chosen.config.as_deref(), &values, &pinned)
            .map_err(invalid)?;
        let sized = diameter_with(&design, *frame, &made.state.parameters);
        if made.broken.is_some() || !sized.is_some_and(|d| same_hole_diameter(d, best)) {
            return Err(others());
        }
        chosen.options = sizing
            .into_iter()
            .filter_map(|option| {
                let text = option_now(table, &made.state.parameters, &option)?;
                Some((option, text))
            })
            .collect();
        Ok(Some(chosen))
    }

    /// [`Document::mount_source`] in the size a hole chose, when one did.
    pub(super) fn sized_source(
        &self,
        source: MountSource<'_>,
        options: Option<MountOptions<'_>>,
        size: Option<&FittedSize>,
    ) -> Result<(DocState, String), ModelError> {
        let Some(size) = size else {
            return self.mount_source(source, options);
        };
        match source {
            MountSource::Library(part) => {
                let part = LibraryPart {
                    config: size.config.clone(),
                    ..part.clone()
                };
                let options = size.parameters.as_ref().map(|parameters| MountOptions {
                    parameters,
                    config: None,
                });
                self.mount_source(MountSource::Library(&part), options)
            }
            MountSource::File { .. } => {
                let none = BTreeMap::new();
                let options = MountOptions {
                    parameters: size.parameters.as_ref().unwrap_or(&none),
                    config: size.config.as_deref(),
                };
                self.mount_source(source, Some(options))
            }
        }
    }
}
