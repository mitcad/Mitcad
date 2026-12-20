// SPDX-License-Identifier: MIT
//! Hatch pattern definition files (`.pat`, mitcad#4746), the kind of file
//! drafting programs keep their patterns in: a pattern starts with a line
//! `*NAME, description`, and each line after it is one family of parallel
//! lines, `angle, x, y, dx, dy[, dash, …]`:
//!
//! - `angle`: the lines' direction, degrees counter-clockwise;
//! - `x, y`: a point one line of the family passes through, where its
//!   dashes start;
//! - `dx, dy`: from one line to the next, along the line and across it
//!   (in the line's own directions, not the drawing's);
//! - dashes: lengths drawn (positive), left out (negative) and dots (0),
//!   repeated; none for a continuous line.
//!
//! A `;` starts a comment to the line's end; blank lines are skipped.
//! What does not read is said in words, a line each, and the rest is read.

use mitcad_geom2d::geometry::P2;

use crate::entity::PatternLine;

/// A line family of a pattern definition, as the file has it.
#[derive(Clone, Debug, PartialEq)]
pub struct PatLine {
    /// Degrees counter-clockwise.
    pub angle: f64,
    pub origin: P2,
    /// Along the line and across it, to the next line.
    pub delta: P2,
    pub dashes: Vec<f64>,
}

/// A pattern of a definition file.
#[derive(Clone, Debug, PartialEq)]
pub struct PatternDef {
    /// As the file writes it.
    pub name: String,
    pub description: String,
    pub lines: Vec<PatLine>,
}

/// What a definition file gave.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PatFile {
    pub patterns: Vec<PatternDef>,
    /// What could not be read, a line each, in words.
    pub problems: Vec<String>,
}

/// Reads a pattern definition file.
pub fn parse(text: &str) -> PatFile {
    let mut out = PatFile::default();
    for (n, raw) in text.lines().enumerate() {
        let line = raw.split(';').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if let Some(header) = line.strip_prefix('*') {
            let (name, description) = match header.split_once(',') {
                Some((name, description)) => (name.trim(), description.trim()),
                None => (header.trim(), ""),
            };
            if name.is_empty() || name.contains(char::is_whitespace) {
                out.problems.push(format!(
                    "Line {} of the pattern file names no pattern.",
                    n + 1
                ));
                continue;
            }
            out.patterns.push(PatternDef {
                name: name.to_string(),
                description: description.to_string(),
                lines: Vec::new(),
            });
            continue;
        }
        let numbers: Option<Vec<f64>> = line
            .split(',')
            .map(|v| v.trim().parse::<f64>().ok().filter(|x| x.is_finite()))
            .collect();
        let Some(numbers) = numbers.filter(|v| v.len() >= 5) else {
            out.problems.push(format!(
                "Line {} of the pattern file is no “angle, x, y, dx, dy” line.",
                n + 1
            ));
            continue;
        };
        let Some(pattern) = out.patterns.last_mut() else {
            out.problems.push(format!(
                "Line {} of the pattern file comes before the first pattern's name.",
                n + 1
            ));
            continue;
        };
        if numbers[4] == 0.0 {
            out.problems.push(format!(
                "Line {} of the pattern file puts its lines no distance apart.",
                n + 1
            ));
            continue;
        }
        pattern.lines.push(PatLine {
            angle: numbers[0],
            origin: [numbers[1], numbers[2]],
            delta: [numbers[3], numbers[4]],
            dashes: numbers[5..].to_vec(),
        });
    }
    let empty: Vec<String> = out
        .patterns
        .iter()
        .filter(|p| p.lines.is_empty())
        .map(|p| p.name.clone())
        .collect();
    for name in empty {
        out.problems.push(format!(
            "The pattern {name} of the pattern file has no lines."
        ));
    }
    out.patterns.retain(|p| !p.lines.is_empty());
    out
}

impl PatternDef {
    /// Its line families on the drawing: turned by `angle` (radians) and
    /// scaled by `scale` about the drawing's origin, as DXF keeps a
    /// hatch's pattern lines (the offset to the next line in the drawing's
    /// directions).
    pub fn pattern_lines(&self, angle: f64, scale: f64) -> Vec<PatternLine> {
        let (s, c) = angle.sin_cos();
        let turn = |p: P2| [p[0] * c - p[1] * s, p[0] * s + p[1] * c];
        self.lines
            .iter()
            .map(|l| {
                let line_angle = l.angle.to_radians() + angle;
                let (ls, lc) = line_angle.sin_cos();
                let along = [lc, ls];
                let across = [-ls, lc];
                let (dx, dy) = (l.delta[0] * scale, l.delta[1] * scale);
                PatternLine {
                    angle: line_angle,
                    base: turn([l.origin[0] * scale, l.origin[1] * scale]),
                    offset: [
                        along[0] * dx + across[0] * dy,
                        along[1] * dx + across[1] * dy,
                    ],
                    dashes: l.dashes.iter().map(|d| d * scale).collect(),
                }
            })
            .collect()
    }
}
