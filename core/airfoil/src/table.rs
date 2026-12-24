// SPDX-License-Identifier: MIT
//! A section's data from a table the user gives: measured or computed
//! elsewhere (mitcad#6073).

use crate::polar::{Curve, Point, Polar};

/// A row of a table: degrees, as such tables are printed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub degrees: f64,
    pub cl: f64,
    pub cd: f64,
    /// About the quarter chord, positive nose up.
    pub cm: f64,
}

/// The rows between the lowest and the highest lift: beyond them the flow
/// has come off, and the polar goes on by itself.
fn to_the_stalls(rows: &[Row]) -> &[Row] {
    // The stalls on the two sides of the angle without lift.
    let zero = rows.iter().position(|r| r.cl > 0.0).unwrap_or(rows.len());
    let (below, above) = rows.split_at(zero);
    let first = below
        .iter()
        .enumerate()
        .min_by(|a, b| a.1.cl.total_cmp(&b.1.cl))
        .map_or(0, |(i, _)| i);
    let last = above
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.cl.total_cmp(&b.1.cl))
        .map_or(rows.len(), |(i, _)| zero + i + 1);
    &rows[first..last]
}

/// The polar of a table: its rows by Reynolds number, on a wing of an
/// aspect ratio. Its source stands behind it between its lowest and highest
/// Reynolds number, or by a quarter around a single one.
pub fn polar(table: &[(f64, Vec<Row>)], aspect: f64) -> Result<Polar, String> {
    let mut curves = Vec::with_capacity(table.len());
    for (reynolds, rows) in table {
        let mut rows = rows.clone();
        rows.sort_by(|a, b| a.degrees.total_cmp(&b.degrees));
        let points: Vec<Point> = to_the_stalls(&rows)
            .iter()
            .map(|r| Point {
                alpha: r.degrees.to_radians(),
                cl: r.cl,
                cd: r.cd,
                cm: r.cm,
            })
            .collect();
        let curve = Curve::from_points(&points, aspect)
            .map_err(|e| format!("at a Reynolds number of {reynolds:.0}: {e}"))?;
        curves.push((*reynolds, curve));
    }
    let (mut low, mut high) = (f64::INFINITY, 0.0_f64);
    for (reynolds, _) in table {
        low = low.min(*reynolds);
        high = high.max(*reynolds);
    }
    Polar::new(curves, (0.8 * low, 1.25 * high))
}
