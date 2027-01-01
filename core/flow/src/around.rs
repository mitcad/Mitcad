// SPDX-License-Identifier: MIT
//! The pressure around the outline of each body that a plane cuts
//! (mitcad#8145), as a wing's section is drawn: the coefficient over the place
//! along the flow, from the body's front (0) to its end (1), on its two sides.

use std::collections::HashMap;

use mitcad_vec3::{self as v3, Vec3};

use crate::field::{Field, When};
use crate::problem::Frame;
use crate::surface::Surface;

/// A plane whose steepest line leans less than this toward the flow (the sine
/// of the angle between them) has no front and no end.
const LEAST_ALONG: f64 = 0.1;
/// Points of an outline this near to its front or its end, in its length
/// along the flow, are all there: a blunt face.
const BLUNT: f64 = 1e-5;

/// A place on an outline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// Along the flow, 0 at the body's front and 1 at its end.
    pub along: f64,
    /// In the design.
    pub point: Vec3,
    /// The pressure coefficient of the body's color there; none in a gap that
    /// the cells do not see.
    pub pressure: Option<f64>,
}

/// One side of a body's outline, front to end; more than one run where the
/// plane cuts the body into pieces.
#[derive(Clone, Debug, PartialEq)]
pub struct Side {
    /// `upper` and `lower`, or in a plane that lies flat `+x` and `-x` or
    /// `+y` and `-y`: the way of the design this side looks.
    pub name: &'static str,
    pub runs: Vec<Vec<Place>>,
}

/// A body that the plane cuts.
#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    /// Its number in the study.
    pub body: u32,
    pub sides: [Side; 2],
}

/// A corner of an outline: where the plane cuts an edge of the surface.
struct Corner {
    point: Vec3,
    pressure: Option<f64>,
    /// Along the flow, and across it in the plane.
    at: [f64; 2],
}

/// The outer outlines of the bodies in the plane through `origin` with
/// `normal`, in the design; none at all when the plane stands square to the
/// flow. A body the plane misses is left out.
pub fn around(
    surface: &Surface,
    field: &Field,
    frame: &Frame,
    when: When,
    origin: Vec3,
    normal: Vec3,
) -> Option<Vec<Outline>> {
    let origin = frame.point(origin);
    let normal = v3::unit(frame.vector(normal))?;
    let flow = [1.0, 0.0, 0.0];
    let along = v3::add_scaled(flow, normal, -v3::dot(flow, normal));
    if v3::norm(along) < LEAST_ALONG {
        return None;
    }
    let mut across = v3::cross(normal, v3::unit(along)?);
    let (names, turned) = side_names(frame.vector_back(across));
    if turned {
        across = v3::scale(across, -1.0);
    }
    let off: Vec<f64> = surface
        .points
        .iter()
        .map(|p| v3::dot(v3::sub(*p, origin), normal))
        .collect();
    let above = |i: u32| off[i as usize] >= 0.0;

    // The outlines' pieces: in each triangle that the plane cuts, from the
    // edge that goes under it to the one that comes back over it, so that
    // neighbours follow each other.
    let mut corners: Vec<Corner> = Vec::new();
    let mut known: HashMap<(u32, u32, u32), usize> = HashMap::new();
    let mut beside: HashMap<u32, Option<f64>> = HashMap::new();
    let mut next: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut starts: Vec<(u32, usize)> = Vec::new();
    for (t, body) in surface.triangles.iter().zip(&surface.bodies) {
        let mut ends = [None; 2];
        for k in 0..3 {
            let (from, to) = (t[k], t[(k + 1) % 3]);
            if above(from) == above(to) {
                continue;
            }
            let (a, b) = (from.min(to), from.max(to));
            let corner = *known.entry((*body, a, b)).or_insert_with(|| {
                let (da, db) = (off[a as usize], off[b as usize]);
                let share = da / (da - db);
                let mut read = |i: u32| {
                    *beside.entry(i).or_insert_with(|| {
                        surface
                            .beside_point(field, when, i as usize)
                            .map(|at| at.pressure)
                    })
                };
                let pressure = read(a).zip(read(b)).map(|(pa, pb)| pa + share * (pb - pa));
                let (pa, pb) = (surface.points[a as usize], surface.points[b as usize]);
                let point = v3::add_scaled(pa, v3::sub(pb, pa), share);
                corners.push(Corner {
                    point: frame.point_back(point),
                    pressure,
                    at: [point[0], v3::dot(point, across)],
                });
                corners.len() - 1
            });
            ends[usize::from(!above(from))] = Some(corner);
        }
        if let [Some(down), Some(up)] = ends {
            next.entry(down).or_default().push(up);
            starts.push((*body, down));
        }
    }

    let mut loops: Vec<(u32, Vec<usize>)> = Vec::new();
    for (body, start) in starts {
        let mut turn = Vec::new();
        let mut here = start;
        while let Some(to) = next.get_mut(&here).and_then(Vec::pop) {
            turn.push(here);
            here = to;
            if here == start {
                break;
            }
        }
        if turn.len() > 2 && here == start {
            loops.push((body, turn));
        }
    }

    let mut bodies: Vec<u32> = loops.iter().map(|(body, _)| *body).collect();
    bodies.sort_unstable();
    bodies.dedup();
    let at = |corner: usize| corners[corner].at;
    let outlines = bodies
        .into_iter()
        .filter_map(|body| {
            let own: Vec<&Vec<usize>> = loops
                .iter()
                .filter(|(b, _)| *b == body)
                .map(|(_, turn)| turn)
                .collect();
            // What lies inside another outline of the body is a cavity's.
            let outer: Vec<&Vec<usize>> = own
                .iter()
                .enumerate()
                .filter(|(i, turn)| {
                    !own.iter()
                        .enumerate()
                        .any(|(j, other)| *i != j && inside(at(turn[0]), other, &at))
                })
                .map(|(_, turn)| *turn)
                .collect();
            let (low, high) = span(outer.iter().flat_map(|turn| turn.iter()).map(|c| at(*c)[0]));
            // A plane that only touches the body cuts nothing off it.
            if high - low <= 1e-9 * (1.0 + low.abs().max(high.abs())) {
                return None;
            }
            let place = |corner: usize| {
                let corner = &corners[corner];
                Place {
                    along: ((corner.at[0] - low) / (high - low)).clamp(0.0, 1.0),
                    point: corner.point,
                    pressure: corner.pressure,
                }
            };
            let mut sides = names.map(|name| Side {
                name,
                runs: Vec::new(),
            });
            for turn in outer {
                for (side, run) in sides.iter_mut().zip(halves(turn, &at)) {
                    side.runs.push(run.into_iter().map(place).collect());
                }
            }
            for side in &mut sides {
                side.runs.sort_by(|a, b| a[0].along.total_cmp(&b[0].along));
            }
            Some(Outline { body, sides })
        })
        .collect();
    Some(outlines)
}

/// The names of the side that looks along `way` in the design and of the
/// other, and whether they are the other way round.
fn side_names(way: Vec3) -> ([&'static str; 2], bool) {
    if way[2].abs() >= 0.5 {
        (["upper", "lower"], way[2] < 0.0)
    } else if way[0].abs() >= way[1].abs() {
        (["+x", "-x"], way[0] < 0.0)
    } else {
        (["+y", "-y"], way[1] < 0.0)
    }
}

fn span(values: impl Iterator<Item = f64>) -> (f64, f64) {
    values.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), v| {
        (low.min(v), high.max(v))
    })
}

/// Whether a point lies inside a closed outline.
fn inside(p: [f64; 2], turn: &[usize], at: &impl Fn(usize) -> [f64; 2]) -> bool {
    let mut odd = false;
    for (i, corner) in turn.iter().enumerate() {
        let (a, b) = (at(*corner), at(turn[(i + 1) % turn.len()]));
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
        {
            odd = !odd;
        }
    }
    odd
}

/// An outline parted at its front and its end: the side across the flow and
/// the other, both front to end. The middle of a blunt face parts it.
fn halves(turn: &[usize], at: &impl Fn(usize) -> [f64; 2]) -> [Vec<usize>; 2] {
    let n = turn.len();
    let (low, high) = span(turn.iter().map(|c| at(*c)[0]));
    let tip = |x: f64| -> usize {
        let there = |c: &usize| (at(*c)[0] - x).abs() <= BLUNT * (high - low);
        let (a, b) = span(turn.iter().filter(|c| there(c)).map(|c| at(*c)[1]));
        let middle = 0.5 * (a + b);
        let away = |c: usize| (at(c)[1] - middle).abs();
        (0..n)
            .filter(|i| there(&turn[*i]))
            .min_by(|i, j| away(turn[*i]).total_cmp(&away(turn[*j])))
            .unwrap_or(0)
    };
    let (front, end) = (tip(low), tip(high));
    let walk = |from: usize, to: usize| -> Vec<usize> {
        let count = (to + n - from) % n;
        (0..=count).map(|k| turn[(from + k) % n]).collect()
    };
    let there = walk(front, end);
    let mut back = walk(end, front);
    back.reverse();
    let area: f64 = (0..n)
        .map(|i| {
            let (a, b) = (at(turn[i]), at(turn[(i + 1) % n]));
            a[0] * b[1] - b[0] * a[1]
        })
        .sum();
    // Counter-clockwise the way from the front to the end is the far side.
    if area > 0.0 {
        [back, there]
    } else {
        [there, back]
    }
}
