// SPDX-License-Identifier: MIT
//! A closed table's row chosen by option values (mitcad#6281;
//! `docs/configurations.md`, "Inserted components"): the parameter columns
//! that go with the row, the one row the values given leave when they name
//! only some of its options, and in words why the values have no row or do
//! not go together. The options a table leaves open (mitcad#1950) are no
//! part of its rows' combinations and none of this.

use super::super::has_value;
use super::*;

/// How many of the rows' values a refusal lists.
const LISTED: usize = 12;

impl Configurations {
    /// Whether `name` is an option the rows of a closed table choose.
    pub fn is_row_option(&self, name: &str) -> bool {
        self.closed && !self.rows.is_empty() && self.is_option(name) && !self.is_open(name)
    }

    /// Whether the rows of a closed table set the parameter `name` beside
    /// its options (a parameter column).
    pub fn is_row_column(&self, name: &str) -> bool {
        self.closed
            && !self.is_option(name)
            && self.rows.iter().any(|row| row.values.contains_key(name))
    }

    /// Sets the parameter columns of the row whose combination the options
    /// have, but for the parameters `kept` (those given a value of their
    /// own); whether a value changed. Nothing for a table that is not
    /// closed, whose rows no option chooses, or without such a row.
    pub fn take_row_columns(
        &self,
        parameters: &mut Parameters,
        kept: &dyn Fn(&str) -> bool,
    ) -> Result<bool, String> {
        let chosen = self.options.iter().any(|o| self.is_row_option(o));
        let columns = self
            .rows
            .iter()
            .any(|row| row.values.keys().any(|name| !self.is_option(name)));
        if !chosen || !columns {
            return Ok(false);
        }
        let Some(row) = self.matching_row(parameters) else {
            return Ok(false);
        };
        let mut expressions = Vec::new();
        for (name, expression) in &row.values {
            if self.is_option(name) || kept(name) {
                continue;
            }
            let id = parameters
                .find(name)
                .ok_or_else(|| format!("parameter {name} does not exist"))?;
            expressions.push((id, expression.as_str()));
        }
        if expressions.is_empty() {
            return Ok(false);
        }
        let changed = parameters
            .set_expressions(&expressions)
            .map_err(|e| format!("{}: {e}", row.name))?;
        Ok(!changed.is_empty())
    }

    /// When the options have no row's combination and only one row has the
    /// `given` ones' values: the other options moved to that row's, as the
    /// moves it returns (their rule [`CLOSED_TABLE`]). Nothing when several
    /// rows have them, or none.
    pub fn take_only_row(
        &self,
        parameters: &mut Parameters,
        given: &dyn Fn(&str) -> bool,
    ) -> Result<Vec<ConfigurationMove>, String> {
        let mut moves = Vec::new();
        if !self
            .options
            .iter()
            .any(|o| self.is_row_option(o) && given(o))
            || self.matching_row(parameters).is_some()
        {
            return Ok(moves);
        }
        let opts = self.row_option_infos(parameters)?;
        let mut rows = self.rows.iter().filter(|row| {
            opts.iter()
                .filter(|o| given(&o.name))
                .all(|o| row_val(parameters, o, row).is_some_and(|v| v.same(&o.value)))
        });
        let (Some(row), None) = (rows.next(), rows.next()) else {
            return Ok(moves);
        };
        let mut ids = Vec::new();
        for opt in &opts {
            if given(&opt.name) || opt.driven {
                continue;
            }
            let Some(value) = row_val(parameters, opt, row) else {
                continue;
            };
            if value.same(&opt.value) {
                continue;
            }
            ids.push(opt.id);
            moves.push(ConfigurationMove {
                option: opt.name.clone(),
                from: opt.value.text(opt.unit),
                to: value.text(opt.unit),
                from_expression: parameters
                    .get(opt.id)
                    .map(|p| p.expression().to_owned())
                    .unwrap_or_default(),
                to_expression: value.expression(opt.unit),
                rule: CLOSED_TABLE.to_owned(),
            });
        }
        let expressions: Vec<(ParamId, &str)> = ids
            .into_iter()
            .zip(moves.iter().map(|m| m.to_expression.as_str()))
            .collect();
        if !expressions.is_empty() {
            parameters
                .set_expressions(&expressions)
                .map_err(|e| format!("{}: {e}", row.name))?;
        }
        Ok(moves)
    }

    /// Why the options have no row of a closed table, in words that name
    /// the first option, in choice order, whose value no row has with the
    /// options before it, and the values the rows have there; None when a
    /// row has their combination or no option chooses the rows.
    pub fn no_row_text(&self, parameters: &Parameters) -> Result<Option<String>, String> {
        if !self.options.iter().any(|o| self.is_row_option(o))
            || self.matching_row(parameters).is_some()
        {
            return Ok(None);
        }
        let opts = self.row_option_infos(parameters)?;
        let mut rows: Vec<&crate::configurations::ConfigurationRow> = self.rows.iter().collect();
        for (i, opt) in opts.iter().enumerate() {
            let with: Vec<_> = rows
                .iter()
                .copied()
                .filter(|row| row_val(parameters, opt, row).is_some_and(|v| v.same(&opt.value)))
                .collect();
            if !with.is_empty() {
                rows = with;
                continue;
            }
            let mut values: Vec<String> = Vec::new();
            for row in &rows {
                if let Some(v) = row_val(parameters, opt, row) {
                    let text = v.text(opt.unit);
                    if !values.contains(&text) {
                        values.push(text);
                    }
                }
            }
            let listed = if values.len() > LISTED {
                format!(
                    "{}, ... ({} in all)",
                    values[..LISTED].join(", "),
                    values.len()
                )
            } else {
                values.join(", ")
            };
            let option = &opt.name;
            let value = opt.value.text(opt.unit);
            return Ok(Some(if i == 0 {
                format!("no row of its table has {option} {value} (its rows have {listed})")
            } else {
                let others = combination_text(&opts[..i]);
                format!(
                    "no row of its table has {option} {value} with {others} (its rows have \
                     {listed} there)"
                )
            }));
        }
        Ok(None)
    }

    /// Why a `given` value of a parameter column does not go with the row
    /// the options have, in words that name the column and the options:
    /// the row gives it another value. None when they agree.
    pub fn column_conflict(
        &self,
        parameters: &Parameters,
        given: &dyn Fn(&str) -> bool,
    ) -> Result<Option<String>, String> {
        if !self.options.iter().any(|o| self.is_row_option(o)) {
            return Ok(None);
        }
        let Some(row) = self.matching_row(parameters) else {
            return Ok(None);
        };
        for (name, expression) in &row.values {
            if self.is_option(name) || !given(name) || has_value(parameters, name, expression) {
                continue;
            }
            let own = option_info(parameters, name)?;
            let mut trial = parameters.clone();
            trial
                .set_expression(own.id, expression)
                .map_err(|e| format!("{}: {e}", row.name))?;
            let rows = option_info(&trial, name)?;
            let options = combination_text(&self.row_option_infos(parameters)?);
            let (value, wanted) = (own.value.text(own.unit), rows.value.text(rows.unit));
            return Ok(Some(format!(
                "{name} {value} does not go with {options}: that row has {name} {wanted}"
            )));
        }
        Ok(None)
    }

    /// The options the rows choose, in choice order.
    fn row_option_infos(&self, parameters: &Parameters) -> Result<Vec<Opt>, String> {
        self.options
            .iter()
            .filter(|name| self.is_row_option(name))
            .map(|name| option_info(parameters, name))
            .collect()
    }
}

/// `Size M8 and Length 40 mm`.
fn combination_text(opts: &[Opt]) -> String {
    opts.iter()
        .map(|o| format!("{} {}", o.name, o.value.text(o.unit)))
        .collect::<Vec<_>>()
        .join(" and ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::configurations::ConfigurationRow;
    use crate::expr::ParamSpec;

    /// A pin's table: Size and Length choose the row, D follows it.
    fn pin() -> (Configurations, Parameters) {
        let row = |size: &str, length: &str, d: &str| ConfigurationRow {
            name: format!("{size}x{length}"),
            values: BTreeMap::from([
                ("Size".to_owned(), format!("'{size}'")),
                ("Length".to_owned(), format!("{length} mm")),
                ("D".to_owned(), format!("{d} mm")),
            ]),
            ..ConfigurationRow::default()
        };
        let table = Configurations {
            options: vec!["Size".to_owned(), "Length".to_owned()],
            closed: true,
            parameters: vec!["D".to_owned()],
            rows: vec![
                row("M6", "20", "6"),
                row("M8", "20", "8"),
                row("M8", "40", "8"),
            ],
            ..Configurations::default()
        };
        let mut parameters = Parameters::default();
        for (name, expression, unit) in [
            ("Size", "'M6'", Unit::TEXT),
            ("Length", "20 mm", Unit::MM),
            ("D", "6 mm", Unit::MM),
        ] {
            parameters
                .add(ParamSpec::user(name, expression, unit), None)
                .unwrap();
        }
        (table, parameters)
    }

    fn set(parameters: &mut Parameters, name: &str, expression: &str) {
        let id = parameters.find(name).unwrap();
        parameters.set_expression(id, expression).unwrap();
    }

    fn value(parameters: &Parameters, name: &str) -> f64 {
        parameters.value(parameters.find(name).unwrap()).unwrap()
    }

    #[test]
    fn a_rows_columns_go_with_its_options() {
        let (table, mut parameters) = pin();
        set(&mut parameters, "Size", "'M8'");
        assert!(table.take_row_columns(&mut parameters, &|_| false).unwrap());
        assert!((value(&parameters, "D") - 8.0).abs() < 1e-9);
        // Again: nothing to change. One given a value of its own stays, and
        // is said not to go with the row.
        assert!(!table.take_row_columns(&mut parameters, &|_| false).unwrap());
        set(&mut parameters, "D", "7 mm");
        assert!(
            !table
                .take_row_columns(&mut parameters, &|n| n == "D")
                .unwrap()
        );
        let conflict = table
            .column_conflict(&parameters, &|n| n == "D")
            .unwrap()
            .unwrap();
        assert_eq!(
            conflict,
            "D 7 mm does not go with Size M8 and Length 20 mm: that row has D 8 mm"
        );
        assert_eq!(table.column_conflict(&parameters, &|_| false), Ok(None));
    }

    #[test]
    fn the_only_row_of_the_given_values_gives_the_other_options() {
        let (table, mut parameters) = pin();
        set(&mut parameters, "Length", "40 mm");
        let moves = table
            .take_only_row(&mut parameters, &|n| n == "Length")
            .unwrap();
        assert_eq!(moves.len(), 1);
        assert_eq!(
            (moves[0].option.as_str(), moves[0].to_expression.as_str()),
            ("Size", "'M8'")
        );
        assert_eq!(
            table.matching_row(&parameters).map(|r| r.name.as_str()),
            Some("M8x40")
        );
    }

    #[test]
    fn values_of_no_row_name_the_option() {
        let (table, mut parameters) = pin();
        assert_eq!(table.no_row_text(&parameters), Ok(None));
        set(&mut parameters, "Length", "40 mm");
        assert_eq!(
            table.no_row_text(&parameters).unwrap().unwrap(),
            "no row of its table has Length 40 mm with Size M6 (its rows have 20 mm there)"
        );
        set(&mut parameters, "Size", "'M9'");
        assert_eq!(
            table.no_row_text(&parameters).unwrap().unwrap(),
            "no row of its table has Size M9 (its rows have M6, M8)"
        );
    }
}
