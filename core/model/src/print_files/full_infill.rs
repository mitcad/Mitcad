// SPDX-License-Identifier: MIT
//! The warning of bodies that print 100 % sparse infill, or an Infill Zone
//! of 100 % (mitcad#6068), in a pattern that does not work at it
//! (mitcad#7719; the rule is [`print_keys::full_infill`]). Nothing is
//! changed: the export writes the design's own values, and `set_property`
//! sets what it was given.

use crate::document::EffectivePrint;
use crate::print_keys::{self, Dialect, Kind, Value, full_infill};

/// A body with the settings it prints with.
pub(crate) struct Body<'a> {
    pub name: String,
    pub settings: &'a EffectivePrint,
    /// Whether it has an Infill Zone of 100 %.
    pub zone: bool,
}

/// A pattern's plain name ("Gyroid").
fn pattern_name(pattern: &str) -> String {
    let choices = match print_keys::key(full_infill::PATTERN).map(|def| def.kind) {
        Some(Kind::Choice(choices)) => choices,
        _ => &[],
    };
    choices
        .iter()
        .find(|(value, _)| *value == pattern)
        .map_or(pattern, |(_, name)| *name)
        .to_owned()
}

/// The warnings, one for the bodies of each pattern that does not work and
/// one for those without a pattern, whose slicer then takes its own; those
/// that only a zone prints at 100 % apart. None for a slicer without the
/// limit.
pub(crate) fn warnings(dialect: Dialect, bodies: &[Body<'_>]) -> Vec<String> {
    if !full_infill::limits(dialect) {
        return Vec::new();
    }
    // Whether the body's own density is 100 % (else a zone's), the pattern
    // and the bodies, in the bodies' order.
    let mut found: Vec<(bool, Option<String>, Vec<&str>)> = Vec::new();
    for body in bodies {
        let own = body
            .settings
            .value(full_infill::DENSITY)
            .is_some_and(|density| full_infill::is_full_value(&density));
        if !own && !body.zone {
            continue;
        }
        let pattern = match body.settings.value(full_infill::PATTERN) {
            Some(Value::Text(pattern)) => Some(pattern),
            _ => None,
        };
        if pattern.as_deref().is_some_and(full_infill::works) {
            continue;
        }
        let name = body.name.as_str();
        match found
            .iter_mut()
            .find(|(o, p, _)| *o == own && *p == pattern)
        {
            Some((_, _, names)) if names.contains(&name) => {}
            Some((_, _, names)) => names.push(name),
            None => found.push((own, pattern, vec![name])),
        }
    }
    found
        .into_iter()
        .map(|(own, pattern, names)| {
            let names = names.join(", ");
            match (own, pattern.as_deref().map(pattern_name)) {
                (true, Some(pattern)) => format!(
                    "{names}: the sparse infill pattern {pattern} does not work at 100 % infill, \
                     and the slicer may refuse the print: choose Rectilinear or another pattern \
                     that works at 100 %, or set a lower density"
                ),
                (true, None) => format!(
                    "{names}: no sparse infill pattern is set for 100 % infill, and the slicer's \
                     own may not work at it: choose Rectilinear or another pattern that works at \
                     100 %, or set a lower density"
                ),
                (false, Some(pattern)) => format!(
                    "{names}: the sparse infill pattern {pattern} does not work in an infill zone \
                     of 100 %, and the slicer may refuse the print: choose Rectilinear or another \
                     pattern that works at 100 %, or give the zone a lower density"
                ),
                (false, None) => format!(
                    "{names}: no sparse infill pattern is set for an infill zone of 100 %, and \
                     the slicer's own may not work in it: choose Rectilinear or another pattern \
                     that works at 100 %, or give the zone a lower density"
                ),
            }
        })
        .collect()
}
