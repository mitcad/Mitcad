// SPDX-License-Identifier: MIT
//! Equation curves of sketches (mitcad#2237, `mitcad_sketch::equation`)
//! and 3D Equation Curves (mitcad#3222, `features::equation_curve`) name
//! the design's parameters in their formulas by text: a renamed parameter
//! is renamed in them too, in the undo step of the rename, as the
//! bindings' expressions follow it. A 3D Equation Curve's formulas use the
//! parameters they name, so these are not deleted under them.

use std::sync::Arc;

use super::DocState;
use crate::features::FeatureDef;

impl DocState {
    /// Rewrites the equation curves' references to a renamed parameter.
    pub(crate) fn rename_in_equation_curves(&mut self, old: &str, new: &str) {
        for i in 0..self.features.len() {
            let uses = match &self.features[i].def {
                FeatureDef::Sketch(def) => def
                    .equations
                    .iter()
                    .any(|q| q.parameter_names().contains(old)),
                FeatureDef::EquationCurve(def) => def.parameter_names().contains(old),
                _ => false,
            };
            if !uses {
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

    /// The 3D Equation Curves whose formulas or range name the parameter
    /// `name` (mitcad#3222): what keeps it from being deleted.
    pub(crate) fn equation_curve_users(&self, name: &str) -> Vec<String> {
        self.features
            .iter()
            .filter(|f| match &f.def {
                FeatureDef::EquationCurve(def) => def.parameter_names().contains(name),
                _ => false,
            })
            .map(|f| f.name.clone())
            .collect()
    }
}
