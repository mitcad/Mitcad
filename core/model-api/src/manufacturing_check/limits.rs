// SPDX-License-Identifier: MIT
//! The limits one check uses (mitcad#7292), each with where it came from:
//! the user's own for the check, else what the design has (the Sheet Rules,
//! the Plastic Rule, the printer, the tool libraries), else the default.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use mitcad_model::manufacturing::limits::{LIMITS, Limit, LimitGroup};

/// A limit's value from the design, or the default that follows something
/// else of it (a multiple of the sheet's thickness, two nozzles).
#[derive(Debug, Clone)]
pub(super) struct FromDesign {
    pub key: &'static str,
    pub value: Option<f64>,
    /// `sheet_rules`, `plastic_rule`, `printer`, `tool_libraries`,
    /// `machine`, `material`, `parameter` or `default`.
    pub source: &'static str,
    /// The rule, the printer or the machine by its name.
    pub from: String,
}

impl FromDesign {
    pub fn new(
        key: &'static str,
        value: Option<f64>,
        source: &'static str,
        from: impl Into<String>,
    ) -> Self {
        Self {
            key,
            value,
            source,
            from: from.into(),
        }
    }
}

/// A limit as the check uses it.
#[derive(Debug, Clone)]
struct Used {
    limit: &'static Limit,
    /// What the check goes by; none: not checked.
    value: Option<f64>,
    given: bool,
    design: FromDesign,
}

/// The limits of one check.
#[derive(Debug, Clone, Default)]
pub(super) struct Limits(Vec<Used>);

impl Limits {
    /// The limits of a method but those in `without`.
    pub fn new(
        group: LimitGroup,
        user: &BTreeMap<String, f64>,
        design: Vec<FromDesign>,
        without: &[&str],
    ) -> Self {
        Self(
            LIMITS
                .iter()
                .filter(|limit| limit.group == group && !without.contains(&limit.key))
                .map(|limit| {
                    let design = design
                        .iter()
                        .find(|d| d.key == limit.key)
                        .cloned()
                        .unwrap_or_else(|| {
                            FromDesign::new(limit.key, limit.default, "default", "")
                        });
                    let given = user.get(limit.key).copied();
                    Used {
                        limit,
                        value: given.or(design.value),
                        given: given.is_some(),
                        design,
                    }
                })
                .collect(),
        )
    }

    pub fn value(&self, key: &str) -> Option<f64> {
        self.0.iter().find(|u| u.limit.key == key)?.value
    }

    /// A limit that always has a value: its default at least.
    pub fn need(&self, key: &str) -> f64 {
        self.value(key)
            .or_else(|| mitcad_model::manufacturing::limits::limit_of(key)?.default)
            .unwrap_or_default()
    }

    /// Whether the user gave it for this check.
    pub fn is_given(&self, key: &str) -> bool {
        self.0.iter().any(|u| u.limit.key == key && u.given)
    }

    pub fn json(&self) -> Value {
        Value::Array(
            self.0
                .iter()
                .map(|used| {
                    json!({
                        "key": used.limit.key,
                        "label": used.limit.label,
                        "unit": used.limit.unit.word(),
                        "value": used.value,
                        "source": if used.given { "given" } else { used.design.source },
                        "from": used.design.from,
                        // What it is without the user's own.
                        "default": used.design.value,
                        "default_source": used.design.source,
                    })
                })
                .collect(),
        )
    }
}
