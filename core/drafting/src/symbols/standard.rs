// SPDX-License-Identifier: MIT
//! The library that comes with MitCad (mitcad#6225): electrical and
//! pneumatic symbols, drawn for MitCad after the conventions of IEC 60617
//! and ISO 1219, all Paper Size, their connections on one grid
//! ([`GRID`]) so that lines join.
//!
//! The symbols are text files (`standard/*.txt`), read when the library is
//! first used. A line each, millimeters on paper with y up and the base
//! point at the origin, angles in degrees counter-clockwise:
//!
//! - `@ id | Name | Group/Subgroup | search words | tag`: starts a symbol;
//!   the tag is the default of its `TAG` attribute, left out for a symbol
//!   without one.
//! - `L x y x y …`: a line, or an open polyline of more points.
//! - `P x y x y x y …`: a closed polyline.
//! - `F x y x y x y [x y]`: a filled triangle or quadrilateral.
//! - `C x y r`: a circle; `A x y r start end`: an arc.
//! - `D x y r`: a filled dot.
//! - `H x y x y`: a dashed line, its dashes drawn one by one so that they
//!   do not depend on the drawing's line type scale.
//! - `T x y h text`: a text centered on the point.
//! - `G x y`: where the tag starts.
//! - `K x y …`: the connections, for the test of the set; not drawn.
//! - `#`: a comment.

use std::sync::{Arc, LazyLock};

use mitcad_geom2d::geometry::{P2, dist};

use super::{Symbol, SymbolLabel, SymbolSize, from_drafting};
use crate::entity::{
    Arc as ArcEntity, Boundary, Circle, EntityKind, Hatch, HatchEdge, HatchLoop, Line, Polyline,
    Text, Vertex,
};
use crate::kinds::{AttDef, Solid};
use crate::space::{Drafting, SpaceId};

/// The grid the connections are on, millimeters on paper.
pub const GRID: f64 = 2.5;
/// The height of the tags.
const TAG_HEIGHT: f64 = 2.5;
/// The dashes and gaps of a dashed line.
const DASH: f64 = 1.0;
const GAP: f64 = 0.6;

/// The files of the set.
const FILES: [&str; 2] = [
    include_str!("standard/electrical.txt"),
    include_str!("standard/pneumatic.txt"),
];

/// How large the set is in the program, bytes.
pub const fn stored_size() -> usize {
    FILES[0].len() + FILES[1].len()
}

/// A symbol of the set with its connections.
#[derive(Clone, Debug)]
pub struct StandardSymbol {
    pub symbol: Arc<Symbol>,
    pub connections: Vec<P2>,
}

/// The set; a symbol that could not be read is missing (the set's test
/// reads each of them).
static SET: LazyLock<Vec<StandardSymbol>> = LazyLock::new(|| {
    FILES
        .iter()
        .flat_map(|text| read(text))
        .filter_map(Result::ok)
        .collect()
});

/// The symbols that come with MitCad, in their files' order.
pub fn set() -> &'static [StandardSymbol] {
    &SET
}

/// The set's symbols alone.
pub fn symbols() -> Vec<Arc<Symbol>> {
    SET.iter().map(|s| s.symbol.clone()).collect()
}

/// Every symbol of the files, or why it could not be read.
pub fn read_all() -> Vec<Result<StandardSymbol, String>> {
    FILES.iter().flat_map(|text| read(text)).collect()
}

/// The symbols of a file.
fn read(text: &str) -> Vec<Result<StandardSymbol, String>> {
    let mut out = Vec::new();
    let mut head: Option<&str> = None;
    let mut body: Vec<&str> = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(next) = line.strip_prefix('@') {
            if let Some(head) = head.replace(next) {
                out.push(symbol(head, &body));
            }
            body.clear();
        } else {
            body.push(line);
        }
    }
    if let Some(head) = head {
        out.push(symbol(head, &body));
    }
    out
}

fn numbers(text: &str, line: &str) -> Result<Vec<f64>, String> {
    text.split_whitespace()
        .map(|n| {
            n.parse::<f64>()
                .map_err(|_| format!("not a number: {line}"))
        })
        .collect()
}

fn points(values: &[f64], line: &str) -> Result<Vec<P2>, String> {
    if values.is_empty() || !values.len().is_multiple_of(2) {
        return Err(format!("not pairs of numbers: {line}"));
    }
    Ok(values.as_chunks::<2>().0.to_vec())
}

/// One symbol from its head and its lines.
fn symbol(head: &str, body: &[&str]) -> Result<StandardSymbol, String> {
    let parts: Vec<&str> = head.split('|').map(str::trim).collect();
    let [id, name, group, words, rest @ ..] = parts.as_slice() else {
        return Err(format!(
            "a symbol without its name, group and words: {head}"
        ));
    };
    let tag = rest.first().copied().filter(|t| !t.is_empty());
    let mut d = Drafting::new();
    let style = d.tables.current_text_style;
    let mut kinds: Vec<EntityKind> = Vec::new();
    let mut connections = Vec::new();
    for line in body {
        let (what, rest) = line
            .split_once(' ')
            .ok_or_else(|| format!("a line without numbers: {line}"))?;
        match what {
            "L" | "P" => {
                let p = points(&numbers(rest, line)?, line)?;
                kinds.push(match p.as_slice() {
                    [a, b] if what == "L" => EntityKind::Line(Line { start: *a, end: *b }),
                    [_, _, ..] => EntityKind::Polyline(Polyline::new(
                        p.iter().map(|p| Vertex::at(*p)).collect(),
                        what == "P",
                    )),
                    _ => return Err(format!("a line of one point: {line}")),
                });
            }
            "F" => {
                let p = points(&numbers(rest, line)?, line)?;
                // DXF's order: the third and fourth corners crossed.
                let corners = match p.as_slice() {
                    [a, b, c] => [*a, *b, *c, *c],
                    [a, b, c, e] => [*a, *b, *e, *c],
                    _ => return Err(format!("a fill has three or four corners: {line}")),
                };
                kinds.push(EntityKind::Solid(Solid {
                    corners,
                    thickness: 0.0,
                }));
            }
            "C" | "D" => {
                let v = numbers(rest, line)?;
                let [x, y, r] = v[..] else {
                    return Err(format!("a circle has a center and a radius: {line}"));
                };
                if what == "D" {
                    kinds.push(dot([x, y], r));
                }
                kinds.push(EntityKind::Circle(Circle {
                    center: [x, y],
                    radius: r,
                }));
            }
            "A" => {
                let v = numbers(rest, line)?;
                let [x, y, r, start, end] = v[..] else {
                    return Err(format!(
                        "an arc has a center, a radius and two angles: {line}"
                    ));
                };
                kinds.push(EntityKind::Arc(ArcEntity {
                    center: [x, y],
                    radius: r,
                    start_angle: start.to_radians(),
                    end_angle: end.to_radians(),
                }));
            }
            "H" => {
                let p = points(&numbers(rest, line)?, line)?;
                let [a, b] = p[..] else {
                    return Err(format!("a dashed line has two points: {line}"));
                };
                kinds.extend(dashes(a, b));
            }
            "T" => {
                let mut fields = rest.splitn(4, ' ');
                let mut number = || {
                    fields
                        .next()
                        .and_then(|n| n.parse::<f64>().ok())
                        .ok_or_else(|| format!("a text has a point and a height: {line}"))
                };
                let (x, y, height) = (number()?, number()?, number()?);
                let content = fields
                    .next()
                    .ok_or_else(|| format!("a text without letters: {line}"))?;
                kinds.push(EntityKind::Text(Text {
                    at: [x, y],
                    align_at: Some([x, y]),
                    height,
                    text: content.to_string(),
                    rotation: 0.0,
                    width_factor: 1.0,
                    oblique: 0.0,
                    style,
                    halign: 1,
                    valign: 2,
                    flags: 0,
                }));
            }
            "G" => {
                let v = numbers(rest, line)?;
                let ([x, y], Some(tag)) = (&v[..], tag) else {
                    return Err(format!("a tag's place without a tag: {line}"));
                };
                kinds.push(EntityKind::AttDef(Box::new(AttDef {
                    text: Text {
                        at: [*x, *y],
                        align_at: None,
                        height: TAG_HEIGHT,
                        text: tag.to_string(),
                        rotation: 0.0,
                        width_factor: 1.0,
                        oblique: 0.0,
                        style,
                        halign: 0,
                        valign: 0,
                        flags: 0,
                    },
                    tag: "TAG".to_string(),
                    prompt: "Tag".to_string(),
                    modes: 0,
                    field_length: 0,
                    lock_position: false,
                })));
            }
            "K" => connections.extend(points(&numbers(rest, line)?, line)?),
            _ => return Err(format!("not a line of a symbol: {line}")),
        }
    }
    let mut handles = Vec::with_capacity(kinds.len());
    for kind in kinds {
        let common = d.new_common();
        handles.extend(d.add(&SpaceId::Model, common, kind));
    }
    let mut made = from_drafting(
        &d,
        &SpaceId::Model,
        &handles,
        Some([0.0, 0.0]),
        &SymbolLabel {
            name: name.to_string(),
            group: group.to_string(),
            words: words.to_string(),
            size: SymbolSize::Paper,
        },
    )?;
    made.id = id.to_string();
    Ok(StandardSymbol {
        symbol: Arc::new(made),
        connections,
    })
}

/// A filled circle: a solid hatch.
fn dot(center: P2, radius: f64) -> EntityKind {
    EntityKind::Hatch(Hatch {
        pattern: "SOLID".to_string(),
        solid: true,
        associative: false,
        style: 0,
        pattern_type: 1,
        angle: 0.0,
        scale: 1.0,
        double: false,
        loops: vec![HatchLoop {
            flags: 1,
            boundary: Boundary::Edges {
                edges: vec![HatchEdge::Arc {
                    center,
                    radius,
                    start_angle: 0.0,
                    end_angle: std::f64::consts::TAU,
                    ccw: true,
                }],
            },
            sources: Vec::new(),
        }],
        pattern_lines: Vec::new(),
        seeds: vec![center],
        gradient: None,
    })
}

/// A dashed line's dashes, the first and the last at its ends.
fn dashes(a: P2, b: P2) -> Vec<EntityKind> {
    let length = dist(a, b);
    if length <= DASH {
        return vec![EntityKind::Line(Line { start: a, end: b })];
    }
    // As many whole dashes as fit, the gaps stretched to end on a dash.
    let count = ((length + GAP) / (DASH + GAP)).round().max(2.0);
    let step = (length - DASH) / (count - 1.0);
    let at = |s: f64| {
        let t = (s / length).clamp(0.0, 1.0);
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
    };
    (0..count as usize)
        .map(|i| {
            let start = i as f64 * step;
            EntityKind::Line(Line {
                start: at(start),
                end: at(start + DASH),
            })
        })
        .collect()
}
