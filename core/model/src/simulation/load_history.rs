// SPDX-License-Identifier: MIT
//! A load history from a file (mitcad#6150): a CSV text whose column holds
//! the factors a load case is multiplied by, one after another in time. A
//! fatigue study keeps its turning points, which are all its cycles are
//! counted from.
//!
//! Commas, semicolons or tabs between the columns; with semicolons or tabs
//! a number may have a decimal comma. A first line that holds no number is
//! the header. Lines that begin with `#` are left out.

use mitcad_fea::fatigue::reversals;

use crate::parameters_csv::records;

/// The most turning points a history may have.
pub const MAX_TURNING_POINTS: usize = 20_000;
/// The largest text read, in bytes.
const MAX_TEXT: usize = 64 * 1024 * 1024;

/// A file's columns, not read as numbers yet.
#[derive(Debug, Clone, PartialEq)]
pub struct HistoryFile {
    /// The header's names, else `Column 1`, `Column 2`, ...
    pub columns: Vec<String>,
    /// The lines with their number in the file.
    lines: Vec<(usize, Vec<String>)>,
    decimal_comma: bool,
}

/// A column read.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadHistory {
    /// The values the column has.
    pub values: usize,
    /// Its turning points.
    pub factors: Vec<f64>,
    pub lowest: f64,
    pub highest: f64,
}

fn separator(text: &str) -> char {
    let first = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    [';', '\t']
        .into_iter()
        .find(|c| first.contains(*c))
        .unwrap_or(',')
}

impl HistoryFile {
    /// Reads a CSV text's columns; why it cannot, in words.
    pub fn read(text: &str) -> Result<Self, String> {
        if text.len() > MAX_TEXT {
            return Err(format!(
                "the file is larger than {} MB",
                MAX_TEXT / (1024 * 1024)
            ));
        }
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        // The comments emptied, so that the lines keep their numbers.
        let text: String = text
            .lines()
            .map(|line| {
                if line.trim_start().starts_with('#') {
                    "\n".to_owned()
                } else {
                    format!("{line}\n")
                }
            })
            .collect();
        let separator = separator(&text);
        let decimal_comma = separator != ',';
        let mut lines = records(&text, separator).map_err(|e| e.to_string())?;
        let Some((_, first)) = lines.first() else {
            return Err("the file has no values".to_owned());
        };
        let is_header = first
            .iter()
            .all(|cell| number(cell, decimal_comma).is_none());
        let columns = if is_header {
            lines.remove(0).1
        } else {
            vec![String::new(); first.len()]
        };
        if lines.is_empty() {
            return Err("the file has no values".to_owned());
        }
        let columns = columns
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let name = name.trim();
                if name.is_empty() {
                    format!("Column {}", i + 1)
                } else {
                    name.to_owned()
                }
            })
            .collect();
        Ok(Self {
            columns,
            lines,
            decimal_comma,
        })
    }

    /// The factors of a column by its name, or of the only one.
    pub fn history(&self, column: Option<&str>) -> Result<LoadHistory, String> {
        let at = match column {
            Some(name) => self
                .columns
                .iter()
                .position(|own| own == name.trim())
                .ok_or_else(|| format!("the file has no column {name}"))?,
            None if self.columns.len() == 1 => 0,
            None => {
                return Err(format!(
                    "the file has several columns: name the one that holds the factors ({})",
                    self.columns.join(", ")
                ));
            }
        };
        let mut values = Vec::with_capacity(self.lines.len());
        for (line, cells) in &self.lines {
            let cell = cells.get(at).map_or("", |c| c.trim());
            if cell.is_empty() {
                continue;
            }
            values.push(
                number(cell, self.decimal_comma)
                    .ok_or_else(|| format!("line {line}: {cell} is no number"))?,
            );
        }
        let factors = reversals(&values);
        check_factors(&factors)?;
        Ok(LoadHistory {
            values: values.len(),
            lowest: factors.iter().copied().fold(f64::INFINITY, f64::min),
            highest: factors.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            factors,
        })
    }
}

/// Why factors are no load history, in words.
pub fn check_factors(factors: &[f64]) -> Result<(), String> {
    if factors.iter().any(|f| !f.is_finite()) {
        return Err("a factor of the load history is no number".to_owned());
    }
    if factors.len() < 2 || factors.windows(2).all(|pair| pair[0] == pair[1]) {
        return Err("the load history never changes: it makes no cycle".to_owned());
    }
    if factors.len() > MAX_TURNING_POINTS {
        return Err(format!(
            "the load history turns more than {MAX_TURNING_POINTS} times: give a shorter part of it and more cycles"
        ));
    }
    Ok(())
}

fn number(cell: &str, decimal_comma: bool) -> Option<f64> {
    let cell = cell.trim();
    let value: f64 = if decimal_comma {
        cell.replace(',', ".").parse().ok()?
    } else {
        cell.parse().ok()?
    };
    value.is_finite().then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_of_one_column_is_read_with_or_without_a_header() {
        for text in [
            "0\n0.5\n1\n-0.2\n0\n",
            "\u{feff}factor\r\n0\r\n0.5\r\n1\r\n-0.2\r\n0\r\n",
            "# measured\nfactor\n0\n0.5\n\n1\n-0.2\n0",
        ] {
            let file = HistoryFile::read(text).unwrap();
            assert_eq!(file.columns.len(), 1, "{text}");
            let read = file.history(None).unwrap();
            assert_eq!(read.values, 5, "{text}");
            assert_eq!(read.factors, [0.0, 1.0, -0.2, 0.0]);
            assert_eq!((read.lowest, read.highest), (-0.2, 1.0));
        }
    }

    #[test]
    fn one_of_several_columns_is_named() {
        let file = HistoryFile::read("time;load\n0,0;0,5\n0,1;-1\n0,2;1,25\n").unwrap();
        assert_eq!(file.columns, ["time", "load"]);
        assert!(file.history(None).unwrap_err().contains("time, load"));
        assert_eq!(
            file.history(Some("load")).unwrap().factors,
            [0.5, -1.0, 1.25]
        );
        assert!(file.history(Some("force")).unwrap_err().contains("force"));
        let tabs = HistoryFile::read("0\t1\n1\t2\n2\t0\n").unwrap();
        assert_eq!(tabs.columns, ["Column 1", "Column 2"]);
        assert_eq!(
            tabs.history(Some("Column 2")).unwrap().factors,
            [1.0, 2.0, 0.0]
        );
    }

    #[test]
    fn what_is_no_history_is_refused_in_words() {
        let refused = |text: &str| {
            HistoryFile::read(text)
                .and_then(|file| file.history(None))
                .unwrap_err()
        };
        assert_eq!(refused(""), "the file has no values");
        assert_eq!(refused("load\n"), "the file has no values");
        assert_eq!(refused("load\n1\nabc\n"), "line 3: abc is no number");
        assert!(refused("1\n1\n1\n").contains("never changes"));
        let long: String = (0..=MAX_TURNING_POINTS)
            .map(|i| format!("{}\n", i % 2))
            .collect();
        assert!(refused(&long).contains("turns more than"));
    }
}
