// SPDX-License-Identifier: MIT
//! Component and body names given by text formulas (mitcad#3861): Rename's
//! fx takes a text expression of the design's parameters and tables, such
//! as `'Panel ' & text(Width)`, and the name is its value. The formula is
//! kept with the design (`name_formulas` in the file) and the name follows
//! it in every undo step that changes what it reads: a parameter edit, a
//! configuration switch, a table edit. The usual rules of the name hold
//! for its value: not empty, a component's unique in the design, a body's
//! unique in its component. A formula that cannot be evaluated or gives
//! such a name is refused when it is entered; one that later does keeps
//! the last name it gave, and Rename says why ([`NameFormula::problem`]).
//! A literal rename takes the formula off.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use super::{DocState, Document, ModelError, display_names, invalid};
use crate::expr::{Expr, replace_references, replace_table_references};
use crate::ids::{BodyUid, ComponentUid};
use crate::kernel::Kernel;
use crate::recompute::Recomputed;

/// The formulas of names, by component and by body; only those that have
/// one are listed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NameFormulas {
    pub components: BTreeMap<ComponentUid, String>,
    pub bodies: BTreeMap<BodyUid, String>,
}

/// A name's formula as Rename shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct NameFormula {
    pub formula: String,
    /// Why the name is not the formula's value now (it cannot be
    /// evaluated, it gives an empty name or one that is taken); None when
    /// it is.
    pub problem: Option<String>,
}

impl NameFormulas {
    pub fn is_empty(&self) -> bool {
        self.components.is_empty() && self.bodies.is_empty()
    }

    /// Runs `edit` on every formula.
    pub(crate) fn edit_texts(&mut self, mut edit: impl FnMut(&mut String)) {
        self.components.values_mut().for_each(&mut edit);
        self.bodies.values_mut().for_each(&mut edit);
    }

    /// The file's `name_formulas` (mitcad#3861): `components` and `bodies`,
    /// each an object of formulas by uid, each left out when empty; None
    /// when there are none.
    pub(crate) fn to_json(&self) -> Option<Value> {
        if self.is_empty() {
            return None;
        }
        let mut out = Map::new();
        if !self.components.is_empty() {
            let components: Map<String, Value> = self
                .components
                .iter()
                .map(|(uid, formula)| (uid.to_string(), json!(formula)))
                .collect();
            out.insert("components".to_owned(), Value::Object(components));
        }
        if !self.bodies.is_empty() {
            let bodies: Map<String, Value> = self
                .bodies
                .iter()
                .map(|(uid, formula)| (uid.to_string(), json!(formula)))
                .collect();
            out.insert("bodies".to_owned(), Value::Object(bodies));
        }
        Some(Value::Object(out))
    }

    /// Reads the file's `name_formulas`; what is wrong with it otherwise.
    pub(crate) fn from_json(value: Value) -> Result<Self, String> {
        let Value::Object(mut map) = value else {
            return Err("name_formulas is not an object".to_owned());
        };
        let mut formulas = Self::default();
        if let Some(components) = map.remove("components") {
            for (key, text) in object(components, "components")? {
                let uid = key
                    .parse::<ComponentUid>()
                    .map_err(|e| format!("components: {e}"))?;
                formulas
                    .components
                    .insert(uid, formula_text(text, "components", &key)?);
            }
        }
        if let Some(bodies) = map.remove("bodies") {
            for (key, text) in object(bodies, "bodies")? {
                let uid = key.parse::<BodyUid>().map_err(|e| format!("bodies: {e}"))?;
                formulas
                    .bodies
                    .insert(uid, formula_text(text, "bodies", &key)?);
            }
        }
        if let Some(key) = map.keys().next() {
            return Err(format!("name_formulas: unknown field {key}"));
        }
        Ok(formulas)
    }
}

fn object(value: Value, what: &str) -> Result<Map<String, Value>, String> {
    match value {
        Value::Object(map) => Ok(map),
        _ => Err(format!("name_formulas.{what} is not an object")),
    }
}

fn formula_text(value: Value, what: &str, key: &str) -> Result<String, String> {
    let Value::String(text) = value else {
        return Err(format!("name_formulas.{what}.{key} is not a text"));
    };
    Expr::parse(&text).map_err(|e| format!("name_formulas.{what}.{key}: {e}"))?;
    Ok(text)
}

impl DocState {
    /// The name a formula gives now: its text value without the spaces
    /// around it, or why it gives none.
    pub(crate) fn name_formula_value(&self, formula: &str) -> Result<String, String> {
        if formula.trim().is_empty() {
            return Err("the name's formula is empty".to_owned());
        }
        let name = self
            .parameters
            .table()
            .evaluate_text(formula)
            .map_err(|e| format!("the name's formula cannot be evaluated: {e}"))?;
        let name = name.trim();
        if name.is_empty() {
            return Err("the name's formula gives an empty name".to_owned());
        }
        Ok(name.to_owned())
    }

    /// Why `name` cannot be the name of the body `uid`: empty, or another
    /// body of its component has it (`names`: the bodies' display names,
    /// `owners`: their components).
    fn body_name_problem(
        uid: BodyUid,
        name: &str,
        names: &BTreeMap<BodyUid, String>,
        owners: &BTreeMap<BodyUid, ComponentUid>,
    ) -> Option<String> {
        if name.trim().is_empty() {
            return Some("the body name is empty".to_owned());
        }
        let component = owners.get(&uid);
        names
            .iter()
            .any(|(other, n)| n == name && *other != uid && owners.get(other) == component)
            .then(|| "another body of the component already has this name".to_owned())
    }

    /// The parameter `old` renamed `new` in the formulas.
    pub(crate) fn rename_in_name_formulas(&mut self, old: &str, new: &str) {
        self.name_formulas.edit_texts(|text| {
            if let Ok(expr) = Expr::parse(text)
                && expr.references().contains(&old)
            {
                *text = replace_references(text, &expr, old, new);
            }
        });
    }

    /// The table `table` (`column` None) or its column renamed `new` in the
    /// formulas.
    pub(crate) fn rename_table_in_name_formulas(
        &mut self,
        table: &str,
        column: Option<&str>,
        new: &str,
    ) {
        self.name_formulas.edit_texts(|text| {
            if let Ok(expr) = Expr::parse(text) {
                *text = replace_table_references(text, &expr, table, column, new);
            }
        });
    }

    /// The components and bodies whose name's formula `uses` holds for, in
    /// words, by the names they have: `the name of the component Panel 40`,
    /// `the name of the body Oak top`. The formula of what is no longer in
    /// the design uses nothing: it goes with the next evaluation
    /// ([`DocState::follow_name_formulas`]).
    pub(super) fn name_formula_users(&self, uses: &dyn Fn(&Expr) -> bool) -> Vec<String> {
        let uses = |text: &str| Expr::parse(text).is_ok_and(|expr| uses(&expr));
        let mut users = Vec::new();
        for (uid, formula) in &self.name_formulas.components {
            if self.assembly.exists(*uid) && uses(formula) {
                users.push(format!(
                    "the name of the component {}",
                    self.assembly.name(*uid)
                ));
            }
        }
        for (uid, formula) in &self.name_formulas.bodies {
            if self.position(uid.feature).is_some() && uses(formula) {
                users.push(match self.body_names.get(uid) {
                    Some(name) => format!("the name of the body {name}"),
                    None => "the name of a body".to_owned(),
                });
            }
        }
        users
    }

    /// Names follow their formulas (in the undo step of the edit that
    /// changed what they read): each formula whose value is a name it may
    /// have gives it; one that cannot keeps the name it has. The formulas
    /// of components and bodies that are gone go with them. `result`: the
    /// evaluation of this state (the bodies and their components).
    pub(crate) fn follow_name_formulas<S>(&mut self, result: &Recomputed<S>) {
        if self.name_formulas.is_empty() {
            return;
        }
        let assembly = &self.assembly;
        self.name_formulas
            .components
            .retain(|uid, _| uid.is_root() || assembly.component(*uid).is_some());
        let gone: Vec<BodyUid> = self
            .name_formulas
            .bodies
            .keys()
            .filter(|uid| self.position(uid.feature).is_none())
            .copied()
            .collect();
        for uid in gone {
            self.name_formulas.bodies.remove(&uid);
        }
        // Twice: a name one formula leaves may be the one another takes.
        for _ in 0..2 {
            let components: Vec<(ComponentUid, String)> = self
                .name_formulas
                .components
                .iter()
                .map(|(uid, formula)| (*uid, formula.clone()))
                .collect();
            for (uid, formula) in components {
                let Ok(name) = self.name_formula_value(&formula) else {
                    continue;
                };
                if self.assembly.name(uid) == name || self.check_component_name(&name, uid).is_err()
                {
                    continue;
                }
                if uid.is_root() {
                    self.assembly.root_name = name;
                } else if let Some(c) = self.assembly.component_mut(uid) {
                    c.name = name;
                }
            }
            let bodies: Vec<(BodyUid, String)> = self
                .name_formulas
                .bodies
                .iter()
                .map(|(uid, formula)| (*uid, formula.clone()))
                .collect();
            if bodies.is_empty() {
                continue;
            }
            let mut names = display_names(self, result);
            for (uid, formula) in bodies {
                if !result.owners.contains_key(&uid) && !names.contains_key(&uid) {
                    continue;
                }
                let Ok(name) = self.name_formula_value(&formula) else {
                    continue;
                };
                if names.get(&uid) == Some(&name)
                    || Self::body_name_problem(uid, &name, &names, &result.owners).is_some()
                {
                    continue;
                }
                names.insert(uid, name.clone());
                self.body_names.insert(uid, name);
            }
        }
    }
}

impl<K: Kernel> Document<K> {
    /// Every name's formula.
    pub fn name_formulas(&self) -> &NameFormulas {
        &self.state.name_formulas
    }

    /// The formula of a component's name, with why the name is not its
    /// value now; None when the name is literal.
    pub fn component_name_formula(&self, uid: ComponentUid) -> Option<NameFormula> {
        let state = &self.state;
        let formula = state.name_formulas.components.get(&uid)?;
        let problem = match state.name_formula_value(formula) {
            Err(problem) => Some(problem),
            Ok(name) if name == state.assembly.name(uid) => None,
            Ok(name) => Some(
                state
                    .check_component_name(&name, uid)
                    .err()
                    .map(|_| "another component already has the name the formula gives".to_owned())
                    .unwrap_or_else(|| "the name has not followed its formula yet".to_owned()),
            ),
        };
        Some(NameFormula {
            formula: formula.clone(),
            problem,
        })
    }

    /// The formula of a body's name, as [`Document::component_name_formula`].
    pub fn body_name_formula(&self, uid: BodyUid) -> Option<NameFormula> {
        let state = &self.state;
        let formula = state.name_formulas.bodies.get(&uid)?;
        let problem = match state.name_formula_value(formula) {
            Err(problem) => Some(problem),
            Ok(name) => {
                let names = display_names(state, &self.result);
                if names.get(&uid) == Some(&name) {
                    None
                } else {
                    Some(
                        DocState::body_name_problem(uid, &name, &names, &self.result.owners)
                            .unwrap_or_else(|| {
                                "the name has not followed its formula yet".to_owned()
                            }),
                    )
                }
            }
        };
        Some(NameFormula {
            formula: formula.clone(),
            problem,
        })
    }

    /// Names a component by a text formula of the design's parameters
    /// (Rename's fx): its value now is the name, which follows the formula
    /// from then on. Refused when the formula cannot be evaluated or gives
    /// an empty name or one another component has. One undo step; the
    /// component's only body keeps its name (only a literal rename gives a
    /// default-named body the component's name, mitcad#291).
    pub fn rename_component_by_formula(
        &mut self,
        uid: ComponentUid,
        formula: &str,
    ) -> Result<(), ModelError> {
        if !uid.is_root() && self.state.assembly.component(uid).is_none() {
            return Err(invalid(format!("component {uid} does not exist")));
        }
        let formula = formula.trim().to_owned();
        let name = self.state.name_formula_value(&formula).map_err(invalid)?;
        if self.state.assembly.name(uid) == name
            && self.state.name_formulas.components.get(&uid) == Some(&formula)
        {
            return Ok(());
        }
        self.apply_with(|state| {
            state
                .check_component_name(&name, uid)
                .map_err(|_| invalid("another component already has the name the formula gives"))?;
            let label = format!("Rename {} to {name}", state.assembly.name(uid));
            if uid.is_root() {
                state.assembly.root_name = name;
            } else if let Some(c) = state.assembly.component_mut(uid) {
                c.name = name;
            }
            state.name_formulas.components.insert(uid, formula);
            // One linked from a design file is no longer named after that
            // (mitcad#7917).
            state.keep_own_name(uid);
            Ok((label, (), false))
        })
    }

    /// Names a body by a text formula, as
    /// [`Document::rename_component_by_formula`]; the name is to be unique
    /// in the body's component.
    pub fn rename_body_by_formula(
        &mut self,
        uid: BodyUid,
        formula: &str,
    ) -> Result<(), ModelError> {
        if self.state.position(uid.feature).is_none() {
            return Err(invalid(format!("body {uid} does not exist")));
        }
        let formula = formula.trim().to_owned();
        let name = self.state.name_formula_value(&formula).map_err(invalid)?;
        let names = display_names(&self.state, &self.result);
        if names.get(&uid) == Some(&name)
            && self.state.name_formulas.bodies.get(&uid) == Some(&formula)
        {
            return Ok(());
        }
        if let Some(problem) = DocState::body_name_problem(uid, &name, &names, &self.result.owners)
        {
            return Err(invalid(problem));
        }
        self.apply(|state| {
            state.body_names.insert(uid, name.clone());
            state.name_formulas.bodies.insert(uid, formula);
            Ok((format!("Rename Body to {name}"), ()))
        })
    }
}
