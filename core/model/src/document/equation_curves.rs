// SPDX-License-Identifier: MIT
//! Equation curves of sketches (mitcad#2237, `mitcad_sketch::equation`)
//! and 3D Equation Curves (mitcad#3222, `features::equation_curve`) name
//! the design's parameters in their formulas by text: a renamed parameter
//! is renamed in them too, in the undo step of the rename, as the
//! bindings' expressions follow it. The formulas use the parameters they
//! name, so these are not deleted under them (`parameter_readers.rs`). An
//! edit of a table that either kind looks values up in evaluates them
//! again (mitcad#6696, `document/tables.rs`). A copy of such a feature
//! brings the parameters and tables its formulas read and names them as the
//! copy has them (mitcad#6905, `copy.rs`).

use std::collections::BTreeSet;
use std::sync::Arc;

use mitcad_drafting::constraint::copied::Reads;

use super::DocState;
use crate::expr::Expr;
use crate::features::FeatureDef;
use crate::sketch::equation::ExpressionUnits;

/// The parameters the formulas and ranges of a sketch's Equation Curves, or
/// of a 3D Equation Curve, name; none for other features.
fn curve_parameter_names(def: &FeatureDef) -> BTreeSet<String> {
    match def {
        FeatureDef::Sketch(def) => def
            .equations
            .iter()
            .flat_map(|q| q.parameter_names())
            .collect(),
        FeatureDef::EquationCurve(def) => def.parameter_names(),
        _ => BTreeSet::new(),
    }
}

impl DocState {
    /// Rewrites the equation curves' references to a renamed parameter.
    pub(crate) fn rename_in_equation_curves(&mut self, old: &str, new: &str) {
        for i in 0..self.features.len() {
            if !curve_parameter_names(&self.features[i].def).contains(old) {
                continue;
            }
            match &mut Arc::make_mut(&mut self.features[i]).def {
                FeatureDef::Sketch(def) => {
                    for q in &mut def.equations {
                        q.rename_parameter(old, new);
                    }
                }
                FeatureDef::EquationCurve(def) => {
                    def.rename_parameter(old, new);
                }
                _ => {}
            }
        }
    }

    /// Whether an equation curve of a sketch or a 3D Equation Curve looks
    /// values up in the table `name` itself, without a parameter between
    /// (mitcad#6696).
    pub(crate) fn equation_curves_read_table(&self, name: &str) -> bool {
        self.features.iter().any(|f| match &f.def {
            FeatureDef::Sketch(def) => def.equations.iter().any(|q| q.table_names().contains(name)),
            FeatureDef::EquationCurve(def) => def.table_names().contains(name),
            _ => false,
        })
    }

    /// The 3D Equation Curves (mitcad#3222) and the sketches with an
    /// Equation Curve (mitcad#6697) whose formulas or range name the
    /// parameter `name`, in words: what keeps it from being deleted.
    pub(super) fn equation_curve_users(&self, name: &str) -> Vec<String> {
        self.features
            .iter()
            .filter(|f| curve_parameter_names(&f.def).contains(name))
            .map(|f| match &f.def {
                FeatureDef::Sketch(_) => format!("an Equation Curve of {}", f.name),
                _ => f.name.clone(),
            })
            .collect()
    }

    /// The names every Equation Curve's formulas and range use.
    pub(super) fn equation_curve_parameters(&self) -> BTreeSet<String> {
        self.features
            .iter()
            .flat_map(|f| curve_parameter_names(&f.def))
            .collect()
    }
}

/// Adds the parameters and tables that the equation curves of a feature read
/// (a sketch's, a 3D Equation Curve's): what a copy of the feature brings
/// with it (mitcad#6905).
pub(super) fn add_curve_reads(def: &FeatureDef, reads: &mut Reads) {
    let expressions: Vec<(&str, Option<&str>)> = match def {
        FeatureDef::Sketch(def) => def.equations.iter().flat_map(|q| q.expressions()).collect(),
        FeatureDef::EquationCurve(def) => def.expressions(),
        _ => Vec::new(),
    };
    for (text, variable) in expressions {
        let Ok(expr) = Expr::parse(text) else {
            continue;
        };
        reads.parameters.extend(
            expr.references()
                .into_iter()
                .filter(|name| Some(*name) != variable)
                .map(str::to_owned),
        );
        reads.tables.extend(
            expr.table_references()
                .into_iter()
                .map(|(table, _)| table.to_owned()),
        );
    }
}

/// Puts what `rewrite` gives for each formula and range end of a feature's
/// equation curves in its place; `rewrite` gets the text and the variable
/// that hides a parameter of the same name in it.
pub(super) fn rewrite_curves(def: &mut FeatureDef, rewrite: &dyn Fn(&str, Option<&str>) -> String) {
    match def {
        FeatureDef::Sketch(def) => {
            for q in &mut def.equations {
                q.rewrite_expressions(rewrite);
            }
        }
        FeatureDef::EquationCurve(def) => def.rewrite_expressions(rewrite),
        _ => {}
    }
}

/// Gives a feature's equation curves the default units `units`, which their
/// formulas are written in, before it goes into another design; a curve that
/// has units of its own keeps them (mitcad#6908).
pub(super) fn keep_units(def: &mut FeatureDef, units: ExpressionUnits) {
    match def {
        FeatureDef::Sketch(def) => {
            for q in &mut def.equations {
                q.expression_units.get_or_insert(units);
            }
        }
        FeatureDef::EquationCurve(def) => {
            def.expression_units.get_or_insert(units);
        }
        _ => {}
    }
}
