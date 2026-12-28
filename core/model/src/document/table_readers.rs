// SPDX-License-Identifier: MIT
//! The formulas a design keeps beside its parameters that look values up in
//! its tables (mitcad#6687): the bindings and the purchased items
//! (`bindings.rs`), the form (`parameter_forms.rs`), the formulas of names
//! (`name_formulas.rs`), the Equation Curves of sketches and the 3D ones,
//! and the options of linked designs (`link_tree_options.rs`). A table or a
//! column one of them reads is neither deleted nor left out
//! ([`DocState::delete_table`], [`DocState::set_table`]); the refusal names
//! each in words. The renames of the bindings, the form and the names are in
//! `tables.rs`, those of the curves and the options here.

use std::sync::Arc;

use super::DocState;
use crate::expr::{Expr, replace_table_references};
use crate::features::FeatureDef;

/// Whether an expression looks values up in the table `table`, in its column
/// `column` when given.
fn reads(expr: &Expr, table: &str, column: Option<&str>) -> bool {
    expr.table_references()
        .into_iter()
        .any(|(t, c)| t == table && column.is_none_or(|column| column == c))
}

/// Whether the feature is a 3D Equation Curve, or a sketch with an Equation
/// Curve, that reads the table (`column` None) or its column.
fn curve_reads(def: &FeatureDef, table: &str, column: Option<&str>) -> bool {
    let uses = |expr: &Expr| reads(expr, table, column);
    match def {
        FeatureDef::Sketch(def) => def.equations.iter().any(|q| q.any_expression(&uses)),
        FeatureDef::EquationCurve(def) => def.any_expression(&uses),
        _ => false,
    }
}

impl DocState {
    /// What reads the table `table`, or its column `column` when given,
    /// among the formulas kept beside the parameters, in words: `the
    /// appearance of Body1`, `the formula of Wall`, `the name of the
    /// component Panel 40`, `an Equation Curve of Sketch1`,
    /// `EquationCurve1`, `the option Length of slide`.
    pub(super) fn stored_table_users(&self, table: &str, column: Option<&str>) -> Vec<String> {
        let uses = |expr: &Expr| reads(expr, table, column);
        let mut users = self.binding_users_where(&uses);
        users.extend(self.form_users_where(None, &uses));
        users.extend(self.name_formula_users(&uses));
        users.extend(
            self.features
                .iter()
                .filter(|entry| curve_reads(&entry.def, table, column))
                .map(|entry| match &entry.def {
                    FeatureDef::Sketch(_) => format!("an Equation Curve of {}", entry.name),
                    _ => entry.name.clone(),
                }),
        );
        users.extend(self.tree_option_users(&uses));
        // The points of flow data (mitcad#7193), whose expressions are among
        // the bindings.
        for user in self.flow_table_users(table, column) {
            if !users.contains(&user) {
                users.push(user);
            }
        }
        users
    }

    /// The table `table` (`column` None) or its column renamed `new` in the
    /// formulas and ranges of Equation Curves, in the options of linked
    /// designs and where flow data read points.
    pub(super) fn rename_table_in_curves_and_options(
        &mut self,
        table: &str,
        column: Option<&str>,
        new: &str,
    ) {
        for entry in &mut self.features {
            if !curve_reads(&entry.def, table, column) {
                continue;
            }
            match &mut Arc::make_mut(entry).def {
                FeatureDef::Sketch(def) => {
                    for q in &mut def.equations {
                        q.rename_table(table, column, new);
                    }
                }
                FeatureDef::EquationCurve(def) => def.rename_table(table, column, new),
                _ => {}
            }
        }
        self.rename_table_in_flow(table, column, new);
        self.edit_tree_option_expressions(|expression| {
            if let Ok(expr) = Expr::parse(expression) {
                *expression = replace_table_references(expression, &expr, table, column, new);
            }
        });
    }
}
