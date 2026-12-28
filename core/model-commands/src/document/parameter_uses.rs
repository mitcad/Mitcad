// SPDX-License-Identifier: MIT
//! Where Used (mitcad#3112, GitHub mitcad/Mitcad#955): every use of one
//! parameter in the design, read-only. A use is a feature's field or a
//! sketch's dimension whose value is the parameter or refers to it, the
//! formula of another parameter that refers to it, or another stored use
//! the model already names when it refuses a delete (bindings, CAM's
//! setups and operations, the form, the formulas of names, Equation
//! Curves, linked designs' options, the explode views, the
//! configurations' rules and columns). A use reached through other
//! parameters' formulas carries those parameters, from the inspected one
//! outwards, so that a field whose value is `depth` with `depth = width /
//! 2` is a use of `width` through `depth`.

#[allow(unused_imports)]
use crate::ops::*;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::DocState;
use crate::parameters::ParamId;

/// What kind of use a [`ParameterUse`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParameterUseKind {
    /// A sketch dimension's value.
    Dimension,
    /// A feature's field (a sketch's pattern, offset or text value too).
    Field,
    /// Another parameter's formula.
    Formula,
    /// Another stored use, in words ([`ParameterUse::text`]).
    Other,
}

impl ParameterUseKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Dimension => "dimension",
            Self::Field => "field",
            Self::Formula => "formula",
            Self::Other => "other",
        }
    }
}

/// One use of a parameter ([`DocState::parameter_uses`]).
#[derive(Debug, Clone, PartialEq)]
pub struct ParameterUse {
    pub kind: ParameterUseKind,
    /// The feature that holds the field or dimension, or that owns the
    /// formula's parameter; None for a user parameter's formula and for
    /// another use.
    pub owner: Option<String>,
    /// That feature's type (`sketch`, `extrude`).
    pub owner_type: Option<String>,
    /// The name of that feature's component when it is not the design's
    /// root (mitcad#3308): a use inside a component names it.
    pub component: Option<String>,
    /// Whether that feature is suppressed.
    pub suppressed: bool,
    /// The field in words (`distance`, `taper angle`, `pattern spacing`,
    /// `distance of side 2`); a dimension's kind (`length`, `horizontal
    /// distance`). None for a formula and another use. English, for agents
    /// and logs: the application words the field from `slot` in the
    /// interface language.
    pub field: Option<String>,
    /// The field's place in the feature's definition, for agents and logs
    /// (`extent.distance`, `dimensions[k3].length`).
    pub slot: Option<String>,
    /// The parameter the field holds (`d4`, or `depth` held directly), or
    /// the parameter whose formula it is.
    pub parameter: Option<String>,
    /// Whether that parameter is the feature's own (its automatic or
    /// named model parameter): the field's value is then its formula.
    pub own: bool,
    /// The field's value (its own parameter's formula, or the name of the
    /// parameter it holds directly), or the formula.
    pub expression: Option<String>,
    /// Another use in words (`the CAM setup Setup 1`).
    pub text: Option<String>,
    /// The parameters between the inspected one and this use, from the
    /// inspected one outwards; empty for a direct use.
    pub via: Vec<String>,
}

impl ParameterUse {
    pub(super) fn new(kind: ParameterUseKind, via: Vec<String>) -> Self {
        Self {
            kind,
            owner: None,
            owner_type: None,
            component: None,
            suppressed: false,
            field: None,
            slot: None,
            parameter: None,
            own: false,
            expression: None,
            text: None,
            via,
        }
    }

    /// Whether the use refers to the inspected parameter itself, not
    /// through another parameter's formula.
    pub fn direct(&self) -> bool {
        self.via.is_empty()
    }
}

/// A slot in words, and whether it is a sketch dimension's:
/// `extent.distance` -> `distance`, `dimensions[k3].horizontal_distance`
/// -> `horizontal distance` (a dimension), `patterns[k4].spacing` ->
/// `pattern spacing`. No ids: the item's id is left out. A field of a
/// second side (Extrude's `extent.side2.distance`, `thin.side2.thickness`)
/// says so (`distance of side 2`, mitcad#3308), apart from the first
/// side's.
pub(crate) fn slot_words(slot: &str) -> (bool, String) {
    let mut parts = slot.rsplit('.');
    let field = parts.next().unwrap_or(slot).replace('_', " ");
    let container = parts
        .next()
        .map(|c| c.split('[').next().unwrap_or(c))
        .unwrap_or("");
    let second_side = slot.split('.').rev().skip(1).any(|part| part == "side2");
    match container {
        "dimensions" => (true, field),
        "patterns" => (false, format!("pattern {field}")),
        "offsets" => (false, format!("offset {field}")),
        "conics" => (false, format!("conic {field}")),
        _ if second_side => (false, format!("{field} of side 2")),
        _ => (false, field),
    }
}

/// The document's methods of this file, an extension trait: the commands live above the model.
pub trait ParameterUsesStateCommands {
    /// Every use of the parameter `name` (mitcad#3112), None when the
    /// design has no parameter of that name: the features' fields and
    /// sketch dimensions in timeline order, then the formulas of other
    /// parameters, then the other stored uses; each reached through other
    /// parameters' formulas with those parameters in `via`. A dimension's
    /// own measured value (a driven dimension's reference parameter) is no
    /// use of it.
    fn parameter_uses(&self, name: &str) -> Option<Vec<ParameterUse>>;

    /// The parameters an expression refers to that the design has, each
    /// once in order of first appearance (mitcad#3112: the parameters a
    /// field's value lets Where Used choose from). An expression that
    /// does not parse refers to none.
    fn expression_parameter_names(&self, expression: &str) -> Vec<String>;
}

impl ParameterUsesStateCommands for DocState {
    fn parameter_uses(&self, name: &str) -> Option<Vec<ParameterUse>> {
        let target = self.parameters.find(name)?;
        let table = self.parameters.table();
        // The parameters whose formulas reach the target, each with the
        // parameters from the target's first user to it (itself last),
        // nearest first.
        let mut paths: BTreeMap<ParamId, Vec<ParamId>> = BTreeMap::new();
        paths.insert(target, Vec::new());
        let mut order = vec![target];
        let mut todo = VecDeque::from([target]);
        while let Some(p) = todo.pop_front() {
            let path = paths.get(&p).cloned().unwrap_or_default();
            for dependent in table.dependents(p) {
                if paths.contains_key(&dependent) {
                    continue;
                }
                let mut next = path.clone();
                next.push(dependent);
                paths.insert(dependent, next);
                order.push(dependent);
                todo.push_back(dependent);
            }
        }
        let names = |ids: &[ParamId]| -> Vec<String> {
            ids.iter().map(|id| self.parameters.name(*id)).collect()
        };
        let mut uses = Vec::new();
        // The parameters that are a field's own (its formula is the
        // field's value, shown with the field) and the measured values of
        // driven dimensions: no formula of their own below. A parameter a
        // field holds directly (Extrude's distance `depth`) keeps its
        // formula, which is a use of its own.
        let mut fields_own: BTreeSet<ParamId> = BTreeSet::new();
        for entry in &self.features {
            let _ = entry.def.map_params(&mut |slot, p: &ParamId| {
                let Some(path) = paths.get(p) else {
                    return Ok::<_, ()>(());
                };
                if self.parameters.is_reference(*p) {
                    fields_own.insert(*p);
                    return Ok(());
                }
                let own = self.parameters.owner(*p) == Some(entry.uid);
                if own {
                    fields_own.insert(*p);
                }
                // A field's own parameter is the field: the parameters
                // before it are between; one it holds directly is between
                // too, unless it is the inspected one.
                let via = if own {
                    &path[..path.len().saturating_sub(1)]
                } else {
                    &path[..]
                };
                let (dimension, field) = slot_words(slot);
                let kind = if dimension {
                    ParameterUseKind::Dimension
                } else {
                    ParameterUseKind::Field
                };
                let mut found = ParameterUse::new(kind, names(via));
                found.owner = Some(entry.name.clone());
                found.owner_type = Some(entry.def.type_name().to_owned());
                found.component = self.component_of_use(entry.component);
                found.suppressed = entry.suppressed;
                found.field = Some(field);
                found.slot = Some(slot.to_owned());
                let parameter = self.parameters.name(*p);
                found.expression = Some(if own {
                    self.parameters
                        .get(*p)
                        .map(|q| q.expression().to_owned())
                        .unwrap_or_default()
                } else {
                    parameter.clone()
                });
                found.parameter = Some(parameter);
                found.own = own;
                uses.push(found);
                Ok(())
            });
        }
        // The formulas of the other parameters that reach the inspected one.
        for p in order.iter().skip(1) {
            if fields_own.contains(p) {
                continue;
            }
            let path = &paths[p];
            let mut found =
                ParameterUse::new(ParameterUseKind::Formula, names(&path[..path.len() - 1]));
            if let Some(owner) = self.parameters.owner(*p).and_then(|uid| self.entry(uid)) {
                found.owner = Some(owner.name.clone());
                found.owner_type = Some(owner.def.type_name().to_owned());
                found.component = self.component_of_use(owner.component);
                found.suppressed = owner.suppressed;
            }
            found.parameter = Some(self.parameters.name(*p));
            found.expression = self.parameters.get(*p).map(|q| q.expression().to_owned());
            uses.push(found);
        }
        // The other stored uses, of the inspected parameter and of each
        // parameter that reaches it.
        for p in &order {
            let via = names(&paths[p]);
            for text in self.other_parameter_users(&self.parameters.name(*p)) {
                let mut found = ParameterUse::new(ParameterUseKind::Other, via.clone());
                found.text = Some(text);
                uses.push(found);
            }
        }
        Some(uses)
    }

    fn expression_parameter_names(&self, expression: &str) -> Vec<String> {
        Self::expression_parameters([expression])
            .into_iter()
            .filter(|name| self.parameters.find(name).is_some())
            .collect()
    }
}

/// This crate's own part of the methods above.
pub(crate) trait ParameterUsesStateOps {
    /// The uses of a parameter other than features and parameters, in
    /// words, as `parameter_users` names them: the bindings, CAM's setups
    /// and operations, the form, the formulas of names, Equation Curves,
    /// linked designs' options, the explode views, the drawing sketches'
    /// dimensions (mitcad#6734), the drawings' dimensional constraints
    /// (mitcad#6738), the cut sheets' lengths (mitcad#7222), the
    /// configurations' rules, options and columns.
    fn other_parameter_users(&self, name: &str) -> Vec<String>;
}

impl ParameterUsesStateOps for DocState {
    fn other_parameter_users(&self, name: &str) -> Vec<String> {
        let mut users = self.binding_users(name);
        users.extend(self.cam.parameter_users(name));
        users.extend(self.form_users(name));
        users.extend(self.stored_parameter_users(name));
        // The tolerance stacks with a row picked from it (mitcad#7237).
        for user in self.tolerance_stack_picks_of(name) {
            if !users.contains(&user) {
                users.push(user);
            }
        }
        users.extend(self.explode_users(name));
        users.extend(self.drawing_sketch_parameter_users(name));
        users.extend(self.drafting_parameter_users(name));
        users.extend(self.cut_sheet_parameter_users(name));
        users.extend(
            self.configurations
                .rules_using(name)
                .into_iter()
                .map(|rule| format!("the rule {rule}")),
        );
        if self.configurations.is_option(name)
            || self.configurations.parameters.iter().any(|p| p == name)
        {
            users.push("the configurations".to_owned());
        }
        users
    }
}

#[cfg(test)]
mod tests {
    use super::slot_words;

    #[test]
    fn slots_in_words_without_ids() {
        assert_eq!(
            slot_words("extent.distance"),
            (false, "distance".to_owned())
        );
        assert_eq!(slot_words("taper_angle"), (false, "taper angle".to_owned()));
        assert_eq!(
            slot_words("dimensions[k3].horizontal_distance"),
            (true, "horizontal distance".to_owned())
        );
        assert_eq!(
            slot_words("patterns[k4].spacing"),
            (false, "pattern spacing".to_owned())
        );
        assert_eq!(
            slot_words("conics[c5].rho"),
            (false, "conic rho".to_owned())
        );
        // A second side's field apart from the first side's (mitcad#3308).
        assert_eq!(
            slot_words("extent.side1.distance"),
            (false, "distance".to_owned())
        );
        assert_eq!(
            slot_words("extent.side2.distance"),
            (false, "distance of side 2".to_owned())
        );
        assert_eq!(
            slot_words("thin.side2.thickness"),
            (false, "thickness of side 2".to_owned())
        );
    }
}
