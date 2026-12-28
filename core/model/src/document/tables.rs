// SPDX-License-Identifier: MIT
//! Tables of data in the design (mitcad#667, `tables.rs`,
//! `docs/table-lookups.md`): creating or replacing a table, renaming it or
//! one of its columns, deleting it. The parameters evaluate with the
//! design's tables; an edit re-evaluates the parameters that use the
//! table, and their dependents, in the same step, and is refused when one
//! of them would fail. The features that read the table themselves (table
//! patterns, equation curves) and the options of linked designs bound to it
//! follow in that step too (mitcad#6696). Renames rewrite the expressions
//! and limits that use the table (and the configuration rows' values, the
//! distances and angles of explode steps and CAM's values, mitcad#6682, and
//! the drawings' dimensional constraints, mitcad#6720); a table in use is
//! not deleted.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use super::configuration_tables::move_off_removed_values;
use super::{DocState, Document, ModelError, invalid};
use crate::configurations::ConfigurationMove;
use crate::drawing::shared::Shared;
use crate::expr::{Expr, replace_table_references};
use crate::features::FeatureDef;
use crate::kernel::Kernel;
use crate::parameters::{ChangeSet, ParamId};
use crate::recompute::{Read, Recomputed};
use crate::tables::{Table, Tables, fingerprint, is_column_name};

impl DocState {
    /// The design's tables.
    pub fn tables(&self) -> &Tables {
        &self.tables
    }

    /// Makes `tables` the design's tables, which the parameters then
    /// evaluate with, re-evaluating the parameters that use one of the
    /// tables `changed` in the same step; on failure nothing changes.
    /// Returns the parameters whose values changed.
    pub(crate) fn put_tables(
        &mut self,
        tables: Tables,
        changed: &[&str],
    ) -> Result<ChangeSet, ModelError> {
        let changed = self.parameters.set_tables(tables.source(), changed)?;
        self.tables = tables;
        Ok(changed)
    }

    /// The names of the parameters whose expressions or limits use the
    /// table `name`, in creation order, then of the table patterns that
    /// read it (mitcad#2691), in timeline order.
    pub fn table_users(&self, name: &str) -> Vec<String> {
        let mut users: Vec<String> = self
            .parameters
            .table_users(name)
            .into_iter()
            .map(|id| self.parameters.name(id))
            .collect();
        users.extend(self.table_patterns(name).map(|entry| entry.name.clone()));
        users
    }

    /// The table patterns that read the table `name` (mitcad#2691).
    pub(crate) fn table_patterns<'a>(
        &'a self,
        name: &'a str,
    ) -> impl Iterator<Item = &'a crate::features::FeatureEntry> + 'a {
        self.features.iter().map(|entry| &**entry).filter(
            move |entry| matches!(&entry.def, FeatureDef::TablePattern(p) if p.uses_table(name)),
        )
    }

    /// Whether the rows of a table pattern work out a parameter that looks
    /// a value up in the table `name` (mitcad#6721): a changed cell can
    /// change a row's copy where the design's own values stay.
    fn table_pattern_rows_use(&self, name: &str) -> bool {
        self.features.iter().any(|entry| {
            matches!(&entry.def, FeatureDef::TablePattern(p)
                if p.row_inputs(&self.parameters).tables.contains(name))
        })
    }

    /// The table patterns that read the table `table` follow its rename
    /// (`column` None) or the rename of one of its columns (mitcad#2691).
    fn rename_in_table_patterns(&mut self, table: &str, column: Option<&str>, new: &str) {
        for entry in &mut self.features {
            if matches!(&entry.def, FeatureDef::TablePattern(p) if p.uses_table(table))
                && let FeatureDef::TablePattern(p) = &mut Arc::make_mut(entry).def
            {
                p.rename_table(table, column, new);
            }
        }
    }

    /// The explode views with a step whose distance or angle looks a value
    /// up in the table `name` (in its column `column` when given), then
    /// CAM's setups and operations with such a value, in words
    /// (mitcad#6682): `the explode view Explode1`, `the CAM operation
    /// Pocket 1 of Setup 1`, each once.
    fn step_and_cam_table_users(&self, name: &str, column: Option<&str>) -> Vec<String> {
        let uses = |text: &String| Expr::parse(text).is_ok_and(|e| e.uses_table(name, column));
        let mut users: Vec<String> = self
            .explode_views
            .iter()
            .filter(|view| {
                view.steps
                    .iter()
                    .any(|s| s.distance.iter().chain(&s.angle).any(uses))
            })
            .map(|view| format!("the explode view {}", view.name))
            .collect();
        users.extend(self.cam.table_users(name, column));
        users
    }

    /// The distances and angles of explode steps with the table `table`
    /// (`column` None) or its column renamed (mitcad#6682).
    fn rename_table_in_explode_steps(&mut self, table: &str, column: Option<&str>, new: &str) {
        for step in self.explode_views.iter_mut().flat_map(|v| &mut v.steps) {
            for text in step.distance.iter_mut().chain(&mut step.angle) {
                if let Ok(expr) = Expr::parse(text) {
                    *text = replace_table_references(text, &expr, table, column, new);
                }
            }
        }
    }

    /// The configuration rows whose values use the table `name`.
    fn configuration_table_users(&self, name: &str) -> Vec<String> {
        self.configurations
            .rows
            .iter()
            .filter(|row| {
                row.values.values().any(|expression| {
                    Expr::parse(expression)
                        .is_ok_and(|e| e.table_references().iter().any(|(t, _)| *t == name))
                })
            })
            .map(|row| format!("configuration {}", row.name))
            .collect()
    }

    /// Creates the table of `table`'s name, or replaces it, and
    /// re-evaluates the parameters that use it. Refused with the table's
    /// first problem, a column a parameter still uses, or the first
    /// parameter that would fail. Returns the parameters whose values
    /// changed.
    #[doc(hidden)]
    pub fn set_table(&mut self, table: Table) -> Result<ChangeSet, ModelError> {
        self.set_table_moving(table).map(|(changed, _)| changed)
    }

    /// [`DocState::set_table`], which also moves the options whose allowed
    /// values are a column of the table off values the edit removed
    /// (mitcad#806); returns the moves too.
    pub(crate) fn set_table_moving(
        &mut self,
        table: Table,
    ) -> Result<(ChangeSet, Vec<ConfigurationMove>), ModelError> {
        table.check().map_err(invalid)?;
        let name = table.name.clone();
        if self.parameters.find(&name).is_some() {
            return Err(invalid(format!("{name} is the name of a parameter")));
        }
        // A column a parameter uses stays; its unit or kind may change, which
        // the re-evaluation checks.
        let mut gone: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for id in self.parameters.table_users(&name) {
            let p = self.parameters.get(id).expect("users exist");
            for (t, column) in p.table_references() {
                if t == name && table.column(column).is_none() {
                    let users = gone.entry(column.to_owned()).or_default();
                    if !users.iter().any(|u| u == p.name()) {
                        users.push(p.name().to_owned());
                    }
                }
            }
        }
        // So does one a formula kept beside the parameters reads
        // (mitcad#6687).
        for column in self.tables.get(&name).into_iter().flat_map(|t| &t.columns) {
            if table.column(&column.name).is_none() {
                let users = self.stored_table_users(&name, Some(&column.name));
                if !users.is_empty() {
                    gone.entry(column.name.clone()).or_default().extend(users);
                }
            }
        }
        // So does a column a drawing sketch's dimension reads (mitcad#6734).
        for column in self.tables.get(&name).into_iter().flat_map(|t| &t.columns) {
            if table.column(&column.name).is_none() {
                let users = self.drawing_sketch_table_users(&name, Some(&column.name));
                if !users.is_empty() {
                    gone.entry(column.name.clone()).or_default().extend(users);
                }
            }
        }
        // So does a column a table pattern reads (mitcad#2691).
        let before = self.tables.get(&name);
        for entry in self.table_patterns(&name) {
            let FeatureDef::TablePattern(pattern) = &entry.def else {
                continue;
            };
            for column in pattern.columns() {
                if table.column(column).is_none()
                    && before.is_some_and(|t| t.column(column).is_some())
                {
                    let users = gone.entry(column.to_owned()).or_default();
                    if !users.contains(&entry.name) {
                        users.push(entry.name.clone());
                    }
                }
            }
        }
        // And one an explode step or a CAM value reads (mitcad#6682).
        for column in before.into_iter().flat_map(|t| &t.columns) {
            if table.column(&column.name).is_none() {
                let users = self.step_and_cam_table_users(&name, Some(&column.name));
                if !users.is_empty() {
                    gone.entry(column.name.clone()).or_default().extend(users);
                }
            }
        }
        // And one a drawing's dimensional constraint (mitcad#6720) or a cut
        // sheet's length (mitcad#7222) reads.
        for column in before.into_iter().flat_map(|t| &t.columns) {
            if table.column(&column.name).is_none() {
                let mut users = self.drafting_table_users(&name, Some(&column.name));
                users.extend(self.cut_sheet_table_users(&name, Some(&column.name)));
                if !users.is_empty() {
                    gone.entry(column.name.clone()).or_default().extend(users);
                }
            }
        }
        if let Some((column, users)) = gone.into_iter().next() {
            return Err(invalid(format!(
                "column {name}.{column} is used by {}",
                users.join(", ")
            )));
        }
        let tables = self.tables.with(table);
        let (mut changed, moves) = move_off_removed_values(self, &tables, &name)?;
        changed.extend(self.put_tables(tables, &[name.as_str()])?);
        Ok((changed, moves))
    }

    /// Renames the table `old`; the expressions, limits and configuration
    /// values that use it follow. Returns the parameters rewritten.
    pub(crate) fn rename_table(
        &mut self,
        old: &str,
        new: &str,
    ) -> Result<Vec<ParamId>, ModelError> {
        self.require_table(old)?;
        if old == new {
            return Ok(Vec::new());
        }
        if self.tables.contains(new) {
            return Err(invalid(format!("table {new} already exists")));
        }
        if self.parameters.find(new).is_some() {
            return Err(invalid(format!("{new} is the name of a parameter")));
        }
        let tables = self.tables.renamed(old, new);
        tables.get(new).expect("renamed").check().map_err(invalid)?;
        let rewritten = self
            .parameters
            .rename_table_references(tables.source(), old, None, new)?;
        self.tables = tables;
        self.rename_in_table_expressions(old, None, new);
        self.rename_in_table_patterns(old, None, new);
        Ok(rewritten)
    }

    /// Renames the column `old` of the table `table`; the expressions,
    /// limits and configuration values that use it follow. Returns the
    /// parameters rewritten.
    pub(crate) fn rename_table_column(
        &mut self,
        table: &str,
        old: &str,
        new: &str,
    ) -> Result<Vec<ParamId>, ModelError> {
        let mut renamed = self.require_table(table)?.clone();
        let i = renamed
            .column_index(old)
            .ok_or_else(|| invalid(format!("table {table} has no column {old}")))?;
        if old == new {
            return Ok(Vec::new());
        }
        if !is_column_name(new) {
            return Err(invalid(format!(
                "{new} is not a valid column name: use letters, digits and '_', starting with \
                 a letter"
            )));
        }
        if renamed.column(new).is_some() {
            return Err(invalid(format!("table {table} already has a column {new}")));
        }
        new.clone_into(&mut renamed.columns[i].name);
        let tables = self.tables.with(renamed);
        let rewritten =
            self.parameters
                .rename_table_references(tables.source(), table, Some(old), new)?;
        self.tables = tables;
        self.rename_in_table_expressions(table, Some(old), new);
        self.rename_in_table_patterns(table, Some(old), new);
        Ok(rewritten)
    }

    /// Deletes the table `name`, refused while a parameter, a table
    /// pattern, a configuration row, a rule, an explode step, a CAM value
    /// or a drawing's dimensional constraint uses it.
    pub(crate) fn delete_table(&mut self, name: &str) -> Result<(), ModelError> {
        self.require_table(name)?;
        let mut users = self.table_users(name);
        users.extend(self.configuration_table_users(name));
        // Bindings, the form, names, Equation Curves, linked designs'
        // options (mitcad#6687).
        users.extend(self.stored_table_users(name, None));
        // The drawing sketches' dimensions (mitcad#6734).
        users.extend(self.drawing_sketch_table_users(name, None));
        // Rules with an `in_table` action or a list of its column
        // (mitcad#806).
        users.extend(self.configurations.table_users(name));
        // Explode steps and CAM's setups and operations (mitcad#6682).
        users.extend(self.step_and_cam_table_users(name, None));
        // The drawings' dimensional constraints (mitcad#6720).
        users.extend(self.drafting_table_users(name, None));
        // The cut sheets' lengths (mitcad#7222).
        users.extend(self.cut_sheet_table_users(name, None));
        if !users.is_empty() {
            return Err(invalid(format!(
                "table {name} is used by {}",
                users.join(", ")
            )));
        }
        let tables = self.tables.without(name);
        self.put_tables(tables, &[])?;
        Ok(())
    }

    fn require_table(&self, name: &str) -> Result<&Table, ModelError> {
        self.tables.get(name).ok_or_else(|| {
            if self.tables.is_empty() {
                invalid(format!("the design has no table {name}"))
            } else {
                invalid(format!(
                    "the design has no table {name} (its tables: {})",
                    self.tables
                ))
            }
        })
    }

    /// Bindings, configuration expressions and drawing sketches' dimensions
    /// with the table `table` (`column` None) or its column renamed.
    fn rename_in_table_expressions(&mut self, table: &str, column: Option<&str>, new: &str) {
        // Equation Curves and linked designs' options (mitcad#6687).
        self.rename_table_in_curves_and_options(table, column, new);
        self.edit_binding_texts(|expression| {
            if let Ok(expr) = Expr::parse(expression) {
                *expression = replace_table_references(expression, &expr, table, column, new);
            }
        });
        // The form's conditions and formulas (mitcad#2691).
        self.edit_form_texts(|expression| {
            if let Ok(expr) = Expr::parse(expression) {
                *expression = replace_table_references(expression, &expr, table, column, new);
            }
        });
        // The formulas of names (mitcad#3861).
        self.rename_table_in_name_formulas(table, column, new);
        // The distances and angles of explode steps, and the values of
        // CAM's setups and operations (mitcad#6682).
        self.rename_table_in_explode_steps(table, column, new);
        self.cam.rename_table(table, column, new);
        // The drawing sketches' dimensions (mitcad#6731); a drawing that
        // does not read it stays shared.
        for drawing in &mut self.drawings {
            if drawing.has_view_sketch_values() {
                Shared::change(drawing, |d| {
                    d.rename_table_in_view_sketches(table, column, new)
                });
            }
        }
        // The rules' `in_table` actions and column lists (mitcad#806).
        match column {
            None => self.configurations.rename_table(table, new),
            Some(old) => self.configurations.rename_table_column(table, old, new),
        }
        for row in &mut self.configurations.rows {
            for expression in row.values.values_mut() {
                if let Ok(expr) = Expr::parse(expression) {
                    *expression = replace_table_references(expression, &expr, table, column, new);
                }
            }
        }
        // The drawings' dimensional constraints (mitcad#6720).
        self.rename_table_in_drafting(table, column, new);
        // The cut sheets' lengths (mitcad#7222).
        self.rename_table_in_cut_sheets(table, column, new);
    }

    /// Brings the tables `names` of `source` (another design) that this
    /// one lacks, for parameters copied from it (mitcad#667): the same
    /// table here is used as it is, a different one of the same name (or a
    /// parameter of that name) makes the copy take a free name. Returns the
    /// renamed tables, for the copied expressions to follow.
    pub(crate) fn bring_tables<'a>(
        &mut self,
        source: &DocState,
        names: impl IntoIterator<Item = &'a str>,
    ) -> Result<HashMap<String, String>, ModelError> {
        let mut renamed = HashMap::new();
        let mut tables = self.tables.clone();
        for name in names {
            let Some(table) = source.tables.get(name) else {
                continue;
            };
            if tables.get(name) == Some(table) || renamed.contains_key(name) {
                continue;
            }
            let taken = |n: &str| tables.contains(n) || self.parameters.find(n).is_some();
            let new = if taken(name) {
                Tables::free_name(name, &taken)
            } else {
                name.to_owned()
            };
            let mut copy = table.clone();
            copy.name.clone_from(&new);
            tables = tables.with(copy);
            if new != name {
                renamed.insert(name.to_owned(), new);
            }
        }
        if tables != self.tables {
            self.put_tables(tables, &[])?;
        }
        Ok(renamed)
    }
}

/// `text` with the tables in `renamed` renamed, all at once (a copy's
/// expressions, mitcad#667); a text that does not parse is left as it is.
pub(crate) fn rename_tables_in(text: &str, renamed: &HashMap<String, String>) -> String {
    if renamed.is_empty() {
        return text.to_owned();
    }
    let Ok(expr) = Expr::parse(text) else {
        return text.to_owned();
    };
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    for (table, _, span) in expr.column_reference_spans() {
        if let Some(new) = renamed.get(table) {
            out.push_str(&text[copied..span.start]);
            out.push_str(new);
            copied = span.start + table.len();
        }
    }
    out.push_str(&text[copied..]);
    out
}

/// Whether a feature's evaluation in `result` read a table that `tables`
/// has otherwise, or not at all (mitcad#6715): a table pattern's own, or
/// one that a suppression condition it evaluates with its rows' values
/// looks values up in. It is then evaluated again, in the edit's undo step.
pub(super) fn changed_table_read<S>(result: &Recomputed<S>, tables: &Tables) -> bool {
    result
        .results
        .iter()
        .filter_map(|r| r.output.as_ref())
        .flat_map(|output| &output.reads)
        .any(|read| match read {
            Read::Table(name, key) => fingerprint(tables.get(name)) != *key,
            _ => false,
        })
}

impl<K: Kernel> Document<K> {
    /// The design's tables (mitcad#667).
    pub fn tables(&self) -> &Tables {
        &self.state.tables
    }

    /// The table `name`.
    pub fn table(&self, name: &str) -> Option<&Table> {
        self.state.tables.get(name)
    }

    /// The names of the parameters that use the table `name`.
    pub fn table_users(&self, name: &str) -> Vec<String> {
        self.state.table_users(name)
    }

    /// Creates the table of `table`'s name or replaces it; the parameters
    /// that use it are re-evaluated in the same undo step (`Edit Table
    /// <name>`), and the features whose parameters changed value, or that
    /// read the table themselves, recompute. Refused with the first problem
    /// or the first parameter that would fail, changing nothing. Returns the
    /// parameters whose values changed; the same table is no command at all.
    pub fn set_table(&mut self, table: Table) -> Result<Vec<String>, ModelError> {
        let label = format!("Edit Table {}", table.name);
        self.set_table_as(table, &label)
    }

    /// [`Document::set_table`] as the undo step `label` (a CSV import's
    /// `Import Table <name>`).
    pub fn set_table_as(&mut self, table: Table, label: &str) -> Result<Vec<String>, ModelError> {
        if self.state.tables.get(&table.name) == Some(&table) {
            return Ok(Vec::new());
        }
        let name = table.name.clone();
        let (names, moves) = self.apply_with(|state| {
            let (changed, moves) = state.set_table_moving(table)?;
            let names: Vec<String> = changed
                .iter()
                .map(|id| state.parameters.name(*id))
                .collect();
            // A table pattern reads the table's cells themselves
            // (mitcad#2691), or its rows look values up in them through
            // parameters (mitcad#6721); so do the formulas of equation
            // curves (mitcad#6696).
            let recompute = !names.is_empty()
                || state.table_patterns(&name).next().is_some()
                || state.table_pattern_rows_use(&name)
                || state.equation_curves_read_table(&name);
            Ok((label.to_owned(), (names, moves), recompute))
        })?;
        // The options the edit moved off removed values (mitcad#806) come
        // before the cascade's moves.
        if !moves.is_empty() {
            let mut all = moves;
            all.append(&mut self.configuration_moves.1);
            self.configuration_moves.1 = all;
        }
        Ok(names)
    }

    /// What [`Document::set_table`] would do, without doing it: the
    /// parameters whose values would change, or why it is refused.
    pub fn check_table(&self, table: &Table) -> Result<Vec<String>, ModelError> {
        let mut state = self.state.clone();
        let changed = state.set_table(table.clone())?;
        Ok(changed
            .iter()
            .map(|id| state.parameters.name(*id))
            .collect())
    }

    /// Renames a table; the expressions and limits that use it follow
    /// (`Rename Table <name> to <new>`). Values do not change.
    pub fn rename_table(&mut self, name: &str, new_name: &str) -> Result<(), ModelError> {
        self.state.require_table(name)?;
        if name == new_name {
            return Ok(());
        }
        self.apply_with(|state| {
            state.rename_table(name, new_name)?;
            // Table patterns that follow it are evaluated by their new
            // definitions (mitcad#2691).
            let follows = state.table_patterns(new_name).next().is_some();
            Ok((format!("Rename Table {name} to {new_name}"), (), follows))
        })
    }

    /// Renames a column of a table; the expressions and limits that use it
    /// follow (`Rename Column <table>.<name> to <new>`).
    pub fn rename_table_column(
        &mut self,
        table: &str,
        name: &str,
        new_name: &str,
    ) -> Result<(), ModelError> {
        if name == new_name && self.state.require_table(table)?.column(name).is_some() {
            return Ok(());
        }
        self.apply_with(|state| {
            state.rename_table_column(table, name, new_name)?;
            let follows = state.table_patterns(table).next().is_some();
            Ok((
                format!("Rename Column {table}.{name} to {new_name}"),
                (),
                follows,
            ))
        })
    }

    /// Deletes a table that nothing uses: no parameter, table pattern,
    /// configuration, explode step or CAM value (`Delete Table <name>`).
    pub fn delete_table(&mut self, name: &str) -> Result<(), ModelError> {
        self.apply_with(|state| {
            state.delete_table(name)?;
            Ok((format!("Delete Table {name}"), (), false))
        })
    }
}
