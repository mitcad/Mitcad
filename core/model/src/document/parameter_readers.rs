// SPDX-License-Identifier: MIT
//! The formulas a design keeps beside its parameters that name them by
//! text and are neither a binding, the form nor CAM (mitcad#6697): the
//! formulas of names (`name_formulas.rs`), the Equation Curves of sketches
//! and the 3D ones (`equation_curves.rs`), and the options of linked
//! designs bound to this design's values (`link_tree_options.rs`). A
//! parameter one of them uses is not deleted
//! ([`super::Document::delete_parameter`]), the refusal, the Parameters
//! window and Where Used naming each in words; a feature's own one stays
//! as a user parameter when the feature goes
//! ([`DocState::release_params`]). What of them reads a table is in
//! `table_readers.rs`.

use std::cell::RefCell;
use std::collections::BTreeSet;

use super::DocState;
use crate::expr::Expr;
use crate::ids::ComponentUid;
use crate::parameters::ParamId;

impl DocState {
    /// The name of a use's component (mitcad#3308), None for the design's
    /// root: only a use inside another component names it.
    #[doc(hidden)]
    pub fn component_of_use(&self, component: ComponentUid) -> Option<String> {
        (!component.is_root()).then(|| self.assembly.name(component))
    }

    /// What uses the parameter `name` among these formulas, in words: `the
    /// name of the component Panel 40`, `an Equation Curve of Sketch1`,
    /// `EquationCurve1`, `the option Length of slide`.
    #[doc(hidden)]
    pub fn stored_parameter_users(&self, name: &str) -> Vec<String> {
        let uses = |expr: &Expr| expr.references().contains(&name);
        let mut users = self.name_formula_users(&uses);
        users.extend(self.equation_curve_users(name));
        users.extend(self.tree_option_users(&uses));
        users
    }

    /// The parameters these formulas use: kept when their feature is
    /// deleted.
    pub(super) fn stored_parameter_ids(&self) -> BTreeSet<ParamId> {
        let names = RefCell::new(self.equation_curve_parameters());
        // Holds for no expression, so that every one is read.
        let note = |expr: &Expr| {
            names
                .borrow_mut()
                .extend(expr.references().into_iter().map(str::to_owned));
            false
        };
        self.name_formula_users(&note);
        self.tree_option_users(&note);
        names
            .into_inner()
            .iter()
            .filter_map(|name| self.parameters.find(name))
            .collect()
    }
}
