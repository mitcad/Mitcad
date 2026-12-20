// SPDX-License-Identifier: MIT
//! A proxy entity's graphics (mitcad#4752): the drawing a `.dwg` or `.dxf`
//! file stores with an entity of a class its reader does not know, so that
//! a reader without the class can show it. An `ACAD_PROXY_ENTITY` is kept
//! as stored ([`crate::raw::RawEntity`]: its class, data and handles go
//! back into a file unchanged); this module reads its graphics (DXF 92
//! their size, then the 310 groups of their bytes) into plain curves,
//! drawn and found as the entity's outline, read only.
//!
//! The graphics are a list of primitives in the layout the specification
//! of the format gives: their size and count (each a 32-bit whole number,
//! little-endian), then each primitive's size (with its own 8 bytes), its
//! type and its data, points as three doubles. Read here: circles (2),
//! circles through three points (3), circular arcs (4) and arcs through
//! three points (5), polylines (6), polygons (7) and polylines with their
//! normals (32), under the model transforms pushed (29, 30) and popped
//! (31). Every other primitive (texts, meshes, shells, construction
//! lines, the attributes of what follows) is passed over by its size.
//! Points are the world's; the drawing's plane is the XY plane.

use mitcad_geom2d::geometry::{Curve2, P2};

use crate::raw::RawEntity;

/// The proxy graphics of a kept entity as curves: empty for an entity that
/// is no proxy, has no graphics or none of the kinds read.
pub fn curves(raw: &RawEntity) -> Vec<Curve2> {
    match graphics(raw) {
        Some(bytes) => decode(&bytes),
        None => Vec::new(),
    }
}

/// The bytes of an `ACAD_PROXY_ENTITY`'s graphics: the 310 groups after its
/// size (92), as many as make that size.
pub fn graphics(raw: &RawEntity) -> Option<Vec<u8>> {
    if !raw.dxf_type.eq_ignore_ascii_case("ACAD_PROXY_ENTITY") {
        return None;
    }
    let at = raw.groups.iter().position(|g| g.0 == 92)?;
    let size: usize = raw.groups[at].1.trim().parse().ok()?;
    if size == 0 {
        return None;
    }
    let mut out = Vec::with_capacity(size);
    for g in raw.groups[at + 1..].iter().take_while(|g| g.0 == 310) {
        if out.len() >= size {
            break;
        }
        out.extend(hex(g.1.trim())?);
    }
    (out.len() >= size).then(|| {
        out.truncate(size);
        out
    })
}

fn hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

/// A reader of little-endian values in a primitive's data.
struct Data<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Data<'_> {
    fn rl(&mut self) -> Option<u32> {
        let b = self.bytes.get(self.at..self.at + 4)?;
        self.at += 4;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn rd(&mut self) -> Option<f64> {
        let b = self.bytes.get(self.at..self.at + 8)?;
        self.at += 8;
        let mut a = [0u8; 8];
        a.copy_from_slice(b);
        Some(f64::from_le_bytes(a)).filter(|v| v.is_finite())
    }
    fn p3(&mut self) -> Option<[f64; 3]> {
        Some([self.rd()?, self.rd()?, self.rd()?])
    }
    /// A count of items at least `each` bytes long that fit in the data.
    fn count(&mut self, each: usize) -> Option<usize> {
        let n = self.rl()? as usize;
        (n.saturating_mul(each) <= self.bytes.len().saturating_sub(self.at)).then_some(n)
    }
}

/// A model transform: rows of a 4 by 4 matrix, the translation in the
/// last column.
type Matrix = [[f64; 4]; 4];

const IDENTITY: Matrix = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

fn multiply(a: &Matrix, b: &Matrix) -> Matrix {
    let mut out = [[0.0; 4]; 4];
    for (i, row) in out.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = (0..4).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    out
}

fn apply(m: &Matrix, p: [f64; 3]) -> P2 {
    let x = m[0][0] * p[0] + m[0][1] * p[1] + m[0][2] * p[2] + m[0][3];
    let y = m[1][0] * p[0] + m[1][1] * p[1] + m[1][2] * p[2] + m[1][3];
    [x, y]
}

/// A direction under the transform (no translation).
fn apply_vector(m: &Matrix, v: [f64; 3]) -> [f64; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

/// The proxy graphics' bytes as curves.
pub fn decode(bytes: &[u8]) -> Vec<Curve2> {
    let mut out = Vec::new();
    let mut head = Data { bytes, at: 0 };
    let (Some(_size), Some(count)) = (head.rl(), head.rl()) else {
        return out;
    };
    let mut stack: Vec<Matrix> = vec![IDENTITY];
    let mut at = 8usize;
    for _ in 0..count {
        let mut d = Data { bytes, at };
        let (Some(size), Some(kind)) = (d.rl(), d.rl()) else {
            break;
        };
        let size = size as usize;
        let Some(end) = at
            .checked_add(size)
            .filter(|e| size >= 8 && *e <= bytes.len())
        else {
            break;
        };
        let mut d = Data {
            bytes: &bytes[..end],
            at: at + 8,
        };
        let m = *stack.last().unwrap_or(&IDENTITY);
        match kind {
            29 | 30 => {
                let mut pushed = IDENTITY;
                let mut whole = true;
                for row in pushed.iter_mut() {
                    for v in row.iter_mut() {
                        match d.rd() {
                            Some(x) => *v = x,
                            None => whole = false,
                        }
                    }
                }
                stack.push(if whole { multiply(&m, &pushed) } else { m });
            }
            31 => {
                if stack.len() > 1 {
                    stack.pop();
                }
            }
            kind => {
                if let Some(curves) = primitive(kind, &mut d, &m) {
                    out.extend(curves);
                }
            }
        }
        at = end;
    }
    out
}

/// One primitive's curves; None for a kind not read or data that does not
/// read.
fn primitive(kind: u32, d: &mut Data<'_>, m: &Matrix) -> Option<Vec<Curve2>> {
    Some(match kind {
        2 => {
            let center = d.p3()?;
            let radius = d.rd()?;
            // Its normal: a circle is the same seen from either side.
            d.p3()?;
            vec![Curve2::Circle {
                center: apply(m, center),
                radius: radius * scale_of(m),
                start: 0.0,
            }]
        }
        3 => {
            let (a, b, c) = (apply(m, d.p3()?), apply(m, d.p3()?), apply(m, d.p3()?));
            let (center, radius) = circle_through(a, b, c)?;
            vec![Curve2::Circle {
                center,
                radius,
                start: 0.0,
            }]
        }
        4 => {
            let center = d.p3()?;
            let radius = d.rd()?;
            let normal = apply_vector(m, d.p3()?);
            let start = apply_vector(m, d.p3()?);
            let sweep = d.rd()?;
            let start_angle = start[1].atan2(start[0]);
            // Seen from below, the sweep turns the other way.
            let (from, to) = if normal[2] < 0.0 {
                (start_angle - sweep, start_angle)
            } else {
                (start_angle, start_angle + sweep)
            };
            vec![arc(apply(m, center), radius * scale_of(m), from, to)]
        }
        5 => {
            let (a, b, c) = (apply(m, d.p3()?), apply(m, d.p3()?), apply(m, d.p3()?));
            let (center, radius) = circle_through(a, b, c)?;
            let angle = |p: P2| (p[1] - center[1]).atan2(p[0] - center[0]);
            let turn = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            let (from, to) = if turn > 0.0 { (a, c) } else { (c, a) };
            let (from, mut to) = (angle(from), angle(to));
            if to <= from {
                to += std::f64::consts::TAU;
            }
            vec![arc(center, radius, from, to)]
        }
        6 | 7 | 32 => {
            let n = d.count(24)?;
            let mut points = Vec::with_capacity(n);
            for _ in 0..n {
                points.push(apply(m, d.p3()?));
            }
            if kind == 7 && n > 2 {
                points.push(points[0]);
            }
            points
                .windows(2)
                .filter(|w| w[0] != w[1])
                .map(|w| Curve2::Line { a: w[0], b: w[1] })
                .collect()
        }
        _ => return None,
    })
}

/// How the transform scales lengths in the plane (its X axis's length).
fn scale_of(m: &Matrix) -> f64 {
    let s = m[0][0].hypot(m[1][0]);
    if s.is_finite() && s > 0.0 { s } else { 1.0 }
}

/// The arc from `from` to `to` (radians, counter-clockwise; the other way
/// round when `to` is before `from`), a whole circle when it turns once
/// or more.
fn arc(center: P2, radius: f64, from: f64, to: f64) -> Curve2 {
    let (from, to) = if to < from { (to, from) } else { (from, to) };
    if to - from >= std::f64::consts::TAU - 1e-12 {
        Curve2::Circle {
            center,
            radius,
            start: from,
        }
    } else {
        Curve2::Arc {
            center,
            radius,
            start: from,
            end: to,
        }
    }
}

/// The circle through three points; None when they are in a line.
fn circle_through(a: P2, b: P2, c: P2) -> Option<(P2, f64)> {
    let d = 2.0 * (a[0] * (b[1] - c[1]) + b[0] * (c[1] - a[1]) + c[0] * (a[1] - b[1]));
    if d.abs() < 1e-12 {
        return None;
    }
    let sq = |p: P2| p[0] * p[0] + p[1] * p[1];
    let x = (sq(a) * (b[1] - c[1]) + sq(b) * (c[1] - a[1]) + sq(c) * (a[1] - b[1])) / d;
    let y = (sq(a) * (c[0] - b[0]) + sq(b) * (a[0] - c[0]) + sq(c) * (b[0] - a[0])) / d;
    let center = [x, y];
    let radius = (a[0] - x).hypot(a[1] - y);
    (radius.is_finite() && radius > 0.0).then_some((center, radius))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raw::RawGroup;

    fn primitive_bytes(kind: u32, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend(((data.len() + 8) as u32).to_le_bytes());
        out.extend(kind.to_le_bytes());
        out.extend_from_slice(data);
        out
    }

    fn doubles(values: &[f64]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    fn graphics_of(prims: &[Vec<u8>]) -> Vec<u8> {
        let body: Vec<u8> = prims.concat();
        let mut out = Vec::new();
        out.extend(((body.len() + 8) as u32).to_le_bytes());
        out.extend((prims.len() as u32).to_le_bytes());
        out.extend(body);
        out
    }

    fn hex_of(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02X}")).collect()
    }

    #[test]
    fn a_polyline_and_a_circle_read_from_a_proxy_s_groups() {
        let mut polyline = 2u32.to_le_bytes().to_vec();
        polyline.extend(doubles(&[90.0, 0.0, 0.0, 100.0, 10.0, 0.0]));
        let circle = doubles(&[95.0, 5.0, 0.0, 2.0, 0.0, 0.0, 1.0]);
        // A text primitive between them, passed over by its size.
        let text = vec![0u8; 40];
        let bytes = graphics_of(&[
            primitive_bytes(6, &polyline),
            primitive_bytes(10, &text),
            primitive_bytes(2, &circle),
        ]);
        let (first, second) = bytes.split_at(50);
        let raw = RawEntity {
            dxf_type: "ACAD_PROXY_ENTITY".to_string(),
            groups: vec![
                RawGroup::new(100, "AcDbProxyEntity"),
                RawGroup::new(90, "498"),
                RawGroup::new(91, "500"),
                RawGroup::new(92, bytes.len().to_string()),
                RawGroup::new(310, hex_of(first)),
                RawGroup::new(310, hex_of(second)),
                RawGroup::new(93, "0"),
                RawGroup::new(310, "FFFF"),
            ],
            followers: Vec::new(),
        };
        assert_eq!(
            curves(&raw),
            vec![
                Curve2::Line {
                    a: [90.0, 0.0],
                    b: [100.0, 10.0]
                },
                Curve2::Circle {
                    center: [95.0, 5.0],
                    radius: 2.0,
                    start: 0.0
                },
            ]
        );
        // Another entity kept as stored has no proxy graphics.
        let other = RawEntity {
            dxf_type: "MITCADTHING".to_string(),
            ..raw
        };
        assert!(curves(&other).is_empty());
    }

    #[test]
    fn arcs_polygons_and_transforms_read() {
        // A quarter arc about (10, 0) of radius 5 from the X axis.
        let mut quarter = doubles(&[10.0, 0.0, 0.0, 5.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0]);
        quarter.extend(doubles(&[std::f64::consts::FRAC_PI_2]));
        quarter.extend(0u32.to_le_bytes());
        // A triangle moved 100 along X by the transform pushed for it.
        let mut moved = IDENTITY;
        moved[0][3] = 100.0;
        let matrix: Vec<f64> = moved.iter().flatten().copied().collect();
        let mut triangle = 3u32.to_le_bytes().to_vec();
        triangle.extend(doubles(&[0.0, 0.0, 0.0, 4.0, 0.0, 0.0, 0.0, 3.0, 0.0]));
        let bytes = graphics_of(&[
            primitive_bytes(4, &quarter),
            primitive_bytes(29, &doubles(&matrix)),
            primitive_bytes(7, &triangle),
            primitive_bytes(31, &[]),
            primitive_bytes(5, &doubles(&[1.0, 0.0, 0.0, 0.0, 1.0, 0.0, -1.0, 0.0, 0.0])),
        ]);
        let got = decode(&bytes);
        assert_eq!(got.len(), 5, "{got:?}");
        assert_eq!(
            got[0],
            Curve2::Arc {
                center: [10.0, 0.0],
                radius: 5.0,
                start: 0.0,
                end: std::f64::consts::FRAC_PI_2
            }
        );
        assert_eq!(
            got[1..4].to_vec(),
            vec![
                Curve2::Line {
                    a: [100.0, 0.0],
                    b: [104.0, 0.0]
                },
                Curve2::Line {
                    a: [104.0, 0.0],
                    b: [100.0, 3.0]
                },
                Curve2::Line {
                    a: [100.0, 3.0],
                    b: [100.0, 0.0]
                },
            ]
        );
        // The half circle through (0, 1) above the origin, after the pop.
        let Curve2::Arc {
            center,
            radius,
            start,
            end,
        } = &got[4]
        else {
            panic!("{:?}", got[4]);
        };
        assert!(center[0].abs() < 1e-12 && center[1].abs() < 1e-12);
        assert!((radius - 1.0).abs() < 1e-12);
        assert!(start.abs() < 1e-12, "{start}");
        assert!((end - std::f64::consts::PI).abs() < 1e-12, "{end}");
    }

    #[test]
    fn graphics_that_do_not_read_give_nothing() {
        assert!(decode(&[]).is_empty());
        assert!(decode(&[1, 2, 3]).is_empty());
        // A primitive whose size runs past the bytes.
        let mut bytes = graphics_of(&[primitive_bytes(6, &[0; 4])]);
        bytes[8] = 200;
        assert!(decode(&bytes).is_empty());
    }
}
