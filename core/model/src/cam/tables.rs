// SPDX-License-Identifier: MIT
//! The design's tables (mitcad#667) that CAM's values look values up in
//! (mitcad#6682): a rename of a table or of one of its columns is
//! followed, and the setups and operations that read one are named when
//! its delete is refused, as for the parameters they use (mitcad#1830).
//! Which values there are is listed in `values.rs`.

use super::{CamNest, CamOperation, CamSetup, CamState, CamValue};
use crate::expr::{Expr, replace_table_references};

impl CamValue {
    /// Whether it is an expression that reads the table `table` (its column
    /// `column` when given).
    pub(crate) fn uses_table(&self, table: &str, column: Option<&str>) -> bool {
        match self {
            CamValue::Number(_) => false,
            CamValue::Expression(text) => {
                Expr::parse(text).is_ok_and(|expr| expr.uses_table(table, column))
            }
        }
    }

    /// Rewrites an expression's references to a renamed table (`column`
    /// None) or column; a number, and a text that does not parse, stay.
    pub(crate) fn rename_table(&mut self, table: &str, column: Option<&str>, new: &str) {
        if let CamValue::Expression(text) = self
            && let Ok(expr) = Expr::parse(text)
        {
            *text = replace_table_references(text, &expr, table, column, new);
        }
    }
}

impl CamSetup {
    /// Whether a value of the setup itself (not its operations') reads the
    /// table.
    fn uses_table(&self, table: &str, column: Option<&str>) -> bool {
        self.values()
            .iter()
            .any(|(value, _)| value.uses_table(table, column))
    }
}

impl CamOperation {
    /// Whether a value of the operation reads the table.
    fn uses_table(&self, table: &str, column: Option<&str>) -> bool {
        self.values()
            .iter()
            .any(|(value, _)| value.uses_table(table, column))
    }
}

impl CamState {
    /// Rewrites every setup's and operation's expressions that read the
    /// renamed table `table` (`column` None) or its renamed column.
    pub(crate) fn rename_table(&mut self, table: &str, column: Option<&str>, new: &str) {
        for setup in &mut self.setups {
            for (value, _) in setup.values_mut() {
                value.rename_table(table, column, new);
            }
            for op in &mut setup.operations {
                for (value, _) in op.values_mut() {
                    value.rename_table(table, column, new);
                }
            }
        }
        for (value, _) in self.nests.iter_mut().flat_map(CamNest::values_mut) {
            value.rename_table(table, column, new);
        }
    }

    /// The setups and operations with a value that reads the table `table`
    /// (its column `column` when given), in the words of
    /// [`CamState::parameter_users`].
    pub(crate) fn table_users(&self, table: &str, column: Option<&str>) -> Vec<String> {
        let mut users = Vec::new();
        for setup in &self.setups {
            if setup.uses_table(table, column) {
                users.push(format!("the CAM setup {}", setup.name));
            }
            for op in &setup.operations {
                if op.uses_table(table, column) {
                    users.push(format!("the CAM operation {} of {}", op.name, setup.name));
                }
            }
        }
        for nest in &self.nests {
            let reads = |(value, _): &(&CamValue, _)| value.uses_table(table, column);
            if nest.values().iter().any(reads) {
                users.push(format!("the nest {}", nest.name));
            }
        }
        users
    }
}
