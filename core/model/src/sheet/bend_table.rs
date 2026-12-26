// SPDX-License-Identifier: MIT
//! Manufacturing rows from the evaluated Flat Pattern (mitcad#2241), in
//! the bends' order with their numbers (mitcad#3124, `super::bend_order`).

use std::fmt::Write;

use serde::{Deserialize, Serialize};

use super::BendId;
use super::flat::{FlatBend, FlatLine};

#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BendTableFormat {
    #[default]
    Csv,
    Json,
}

#[derive(Debug, Serialize)]
pub struct BendTable {
    pub bends: usize,
    pub rows: Vec<BendRow>,
}

#[derive(Debug, Serialize)]
pub struct BendRow {
    pub body: String,
    pub rule: String,
    pub thickness_mm: f64,
    pub k_factor: f64,
    pub bend: BendId,
    pub angle_deg: f64,
    pub direction: &'static str,
    pub radius_mm: f64,
    pub allowance_mm: f64,
    pub length_mm: f64,
    pub start_x_mm: f64,
    pub start_y_mm: f64,
    pub end_x_mm: f64,
    pub end_y_mm: f64,
    pub included_angle_deg: f64,
    /// The bend's number in the bend order (mitcad#3124), from 1; each
    /// piece of a bend line has its bend's.
    pub order: usize,
}

fn length(line: &FlatLine) -> f64 {
    (line.end[0] - line.start[0]).hypot(line.end[1] - line.start[1])
}

impl BendTable {
    /// The rows of the bends with lines, numbered in the order given.
    pub fn from_bends(body: &str, rule: &str, thickness_mm: f64, bends: &[FlatBend]) -> Self {
        let mut table = Self {
            bends: 0,
            rows: Vec::new(),
        };
        for bend in bends.iter().filter(|bend| !bend.centerlines.is_empty()) {
            table.bends += 1;
            let angle_deg = bend.angle.to_degrees();
            // A curved bend's short lines (mitcad#6670) are one row, from its
            // start to its end, as long as they are together.
            let lines: Vec<([f64; 2], [f64; 2], f64)> =
                match (bend.centerlines.first(), bend.centerlines.last()) {
                    (Some(first), Some(last)) if bend.curved => vec![(
                        first.start,
                        last.end,
                        bend.centerlines.iter().map(length).sum(),
                    )],
                    _ => bend
                        .centerlines
                        .iter()
                        .map(|l| (l.start, l.end, length(l)))
                        .collect(),
                };
            for ([start_x_mm, start_y_mm], [end_x_mm, end_y_mm], length_mm) in lines {
                table.rows.push(BendRow {
                    body: body.to_owned(),
                    rule: rule.to_owned(),
                    thickness_mm,
                    k_factor: bend.k_factor,
                    bend: bend.bend,
                    angle_deg,
                    direction: bend.direction,
                    radius_mm: bend.radius,
                    allowance_mm: bend.allowance,
                    length_mm,
                    start_x_mm,
                    start_y_mm,
                    end_x_mm,
                    end_y_mm,
                    included_angle_deg: (180.0 - angle_deg.abs()).abs(),
                    order: table.bends,
                });
            }
        }
        table
    }

    /// The rows of the bends in `order` (the order in force,
    /// `super::bend_order::numbered`), numbered so; bends with lines that
    /// `order` leaves out follow, in the order they are in.
    pub fn in_order(
        body: &str,
        rule: &str,
        thickness_mm: f64,
        bends: &[FlatBend],
        order: &[BendId],
    ) -> Self {
        let position = |bend: &FlatBend| {
            order
                .iter()
                .position(|b| *b == bend.bend)
                .unwrap_or(order.len())
        };
        let mut sorted: Vec<FlatBend> = bends.to_vec();
        // A stable sort: those left out keep their order.
        sorted.sort_by_key(position);
        Self::from_bends(body, rule, thickness_mm, &sorted)
    }

    pub fn csv(&self) -> String {
        let mut csv = String::from(concat!(
            "body,rule,thickness_mm,k_factor,bend,angle_deg,direction,radius_mm,",
            "allowance_mm,length_mm,start_x_mm,start_y_mm,end_x_mm,end_y_mm,included_angle_deg,",
            "order\r\n"
        ));
        for row in &self.rows {
            let bend = format!("{}:{}", row.bend.feature, row.bend.slot);
            write!(
                csv,
                "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}\r\n",
                csv_text(&row.body),
                csv_text(&row.rule),
                row.thickness_mm,
                row.k_factor,
                csv_text(&bend),
                row.angle_deg,
                csv_text(row.direction),
                row.radius_mm,
                row.allowance_mm,
                row.length_mm,
                row.start_x_mm,
                row.start_y_mm,
                row.end_x_mm,
                row.end_y_mm,
                row.included_angle_deg,
                row.order,
            )
            .expect("writing to a String");
        }
        csv
    }
}

fn csv_text(text: &str) -> String {
    // CSV quoting escapes separators; the apostrophe keeps a spreadsheet
    // from interpreting a text cell as a formula after unquoting it.
    let formula = text.starts_with(['\t', '\r', '\n'])
        || text
            .trim_start()
            .starts_with(['=', '+', '-', '@', '＝', '＋', '－', '＠']);
    let prefix = if formula { "'" } else { "" };
    format!("\"{prefix}{}\"", text.replace('"', "\"\""))
}
