// SPDX-License-Identifier: MIT
//! Equation curves of sketches (mitcad#2237, `mitcad_sketch::equation`)
//! and 3D Equation Curves (mitcad#3222, `features::equation_curve`) name
//! the design's parameters in their formulas by text: a renamed parameter
//! is renamed in them too, in the undo step of the rename, as the
//! bindings' expressions follow it. The formulas use the parameters they
//! name, so these are not deleted under them (`parameter_readers.rs`). An
//! edit of a table that either kind looks values up in evaluates them
//! again (mitcad#6696, `document/tables.rs`).

use std::collections::BTreeSet;
use std::sync::Arc;

use super::DocState;
use crate::features::FeatureDef;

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
