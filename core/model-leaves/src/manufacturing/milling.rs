// SPDX-License-Identifier: MIT
//! The Manufacturing Check's milling (mitcad#7292): from which directions
//! straight tools reach a body, what none of them reaches, how many setups
//! the rest needs, and the inside corners, holes and floors an end mill
//! cannot make. On the body's triangle mesh with its cylinders, in one set
//! of coordinates.
//!
//! What is reached is Accessibility Analysis'
//! ([`accessibility::reach_of_no_width`]) with a ball far smaller than any
//! tool: a wall along the tool counts as reached, as an end mill's side cuts
//! it, and a floor up to its walls. How wide the tool really is, the
//! corners and the holes say on their own.

use std::collections::{BTreeMap, HashMap};

use mitcad_vec3::{Vec3, add, cross, dot, norm, scale, sub, unit};

use super::{ALONG, Patch, Round, Surface};
use crate::accessibility;
use crate::monitor::Cancelled;

/// The ball that stands for a straight tool of no width, mm.
const BALL: f64 = 0.05;
/// What it may cut into a facet: more than the mesh is off its surface.
const BALL_CUT: f64 = 0.02;
/// A piece of the surface smaller than this (mm²) is the mesh's own noise.
const SPECK: f64 = 0.2;
/// A setup that reaches less than this share of the surface more is none.
const LEFT: f64 = 1e-3;
/// Faces that meet more bluntly than this are no corner.
const CORNER_SINE: f64 = 0.342; // sin 20°
/// The most directions tried.
pub const MAX_DIRECTIONS: usize = 26;

/// The mesh the checks above are true for: off the surface by no more, mm.
pub const DEVIATION: f64 = 0.01;

/// The directions a part is tried from: both ways along each axis given,
/// each once, the first ones kept when there are too many.
pub fn directions(axes: &[Vec3]) -> Vec<Vec3> {
    let mut out: Vec<Vec3> = Vec::new();
    for axis in axes {
        let Some(axis) = unit(*axis) else { continue };
        if out.iter().any(|d| dot(*d, axis).abs() > ALONG) {
            continue;
        }
        if out.len() + 2 > MAX_DIRECTIONS {
            break;
        }
        // Negative zeros and noise from the kernel make no other direction.
        let clean = axis.map(|x| if x.abs() < 1e-12 { 0.0 } else { x });
        out.push(clean);
        out.push(clean.map(|x| if x == 0.0 { 0.0 } else { -x }));
    }
    out
}

/// What each direction reaches of each triangle: 0 none of its samples, 1
/// some, 2 every one.
pub struct Reached {
    pub directions: Vec<Vec3>,
    of: Vec<Vec<u8>>,
    /// The triangles with a sample no direction reaches.
    pub hidden: Vec<usize>,
}

impl Reached {
    /// Tries the body from every direction. `progress` is told how many are
    /// done.
    pub fn new(
        surface: &Surface<'_>,
        directions: Vec<Vec3>,
        cancelled: &(dyn Fn() -> bool + Sync),
        progress: &mut dyn FnMut(usize, usize),
    ) -> Result<Self, Cancelled> {
        let count = surface.len();
        let mut of = Vec::with_capacity(directions.len());
        let mut samples = vec![0u32; count];
        let mut sum = vec![0u32; count];
        for (i, direction) in directions.iter().enumerate() {
            progress(i, directions.len());
            let found = accessibility::reach_of_no_width(
                surface.mesh,
                *direction,
                BALL,
                BALL_CUT,
                cancelled,
            )?;
            of.push(
                found
                    .iter()
                    .enumerate()
                    .map(|(t, r)| {
                        samples[t] = r.samples;
                        sum[t] = sum[t].saturating_add(r.reached);
                        match r.reached {
                            0 => 0,
                            n if n < r.samples => 1,
                            _ => 2,
                        }
                    })
                    .collect(),
            );
        }
        // Every direction together reaches fewer samples than there are:
        // one of them none reaches.
        let hidden = (0..count).filter(|&t| sum[t] < samples[t]).collect();
        Ok(Self {
            directions,
            of,
            hidden,
        })
    }

    /// Whether a direction reaches some of a triangle.
    pub fn reaches(&self, direction: usize, triangle: usize) -> bool {
        self.of[direction][triangle] > 0
    }

    /// The pieces of the surface no direction reaches, the largest first.
    /// `held`: a direction the part is held against (a setup's down): what
    /// lies on its lowest plane there is the stock's, not the tool's.
    pub fn hidden_patches(&self, surface: &Surface<'_>, held: Option<Vec3>) -> Vec<Patch> {
        let level = held.map(|down| (down, surface.extent(down).1));
        let hidden: Vec<usize> = self
            .hidden
            .iter()
            .copied()
            .filter(|&t| {
                level.is_none_or(|(down, lowest)| {
                    surface.corners[t]
                        .iter()
                        .any(|v| lowest - dot(surface.places[*v], down) > DEVIATION)
                })
            })
            .collect();
        surface
            .groups(&hidden)
            .into_iter()
            .filter(|patch| patch.area > SPECK)
            .collect()
    }

    /// The directions, fewest first, that together reach all that any
    /// reaches: the setups the part needs.
    pub fn setups(&self, surface: &Surface<'_>) -> Vec<Vec3> {
        let count = surface.len();
        let mut open: Vec<bool> = (0..count)
            .map(|t| surface.areas[t] > 0.0 && self.of.iter().any(|of| of[t] == 2))
            .collect();
        let whole: f64 = surface.areas.iter().sum();
        let mut out = Vec::new();
        loop {
            let gain = |of: &Vec<u8>| -> f64 {
                (0..count)
                    .filter(|&t| open[t] && of[t] == 2)
                    .map(|t| surface.areas[t])
                    .sum()
            };
            let mut best: Option<(usize, f64)> = None;
            for (i, of) in self.of.iter().enumerate() {
                let gained = gain(of);
                if best.is_none_or(|(_, most)| gained > most * (1.0 + 1e-9)) {
                    best = Some((i, gained));
                }
            }
            let Some((i, gained)) = best else { break };
            if gained <= whole * LEFT {
                break;
            }
            for (open, of) in open.iter_mut().zip(&self.of[i]) {
                *open &= *of != 2;
            }
            out.push(self.directions[i]);
        }
        out
    }
}

/// A sharp inside corner no end mill makes: two faces that meet along the
/// tool.
#[derive(Debug, Clone, PartialEq)]
pub struct Corner {
    /// The two faces.
    pub faces: [usize; 2],
    pub from: Vec3,
    pub to: Vec3,
    /// How long it is.
    pub length: f64,
}

/// The inside corners along the tool that are sharp: every direction that
/// reaches both faces is along the corner, so the round end mill leaves a
/// radius there.
pub fn sharp_corners(surface: &Surface<'_>, reached: &Reached) -> Vec<Corner> {
    let mut beside: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    for (t, corners) in surface.corners.iter().enumerate() {
        if surface.normals[t].is_none() {
            continue;
        }
        for i in 0..3 {
            let (a, b) = (corners[i], corners[(i + 1) % 3]);
            beside.entry((a.min(b), a.max(b))).or_default().push(t);
        }
    }
    let mut runs: BTreeMap<[usize; 2], Vec<(usize, usize)>> = BTreeMap::new();
    for (&edge, triangles) in &beside {
        let &[s, t] = triangles.as_slice() else {
            continue;
        };
        let (f, g) = (surface.face(s), surface.face(t));
        if f == g {
            continue;
        }
        let (Some(n), Some(m)) = (surface.normals[s], surface.normals[t]) else {
            continue;
        };
        if norm(cross(n, m)) < CORNER_SINE {
            continue;
        }
        // An inside corner: the other face's triangle lies on the open side.
        let apex = surface.corners[t]
            .iter()
            .copied()
            .find(|v| *v != edge.0 && *v != edge.1);
        let Some(apex) = apex else { continue };
        let rise = sub(surface.places[apex], surface.places[edge.0]);
        if dot(rise, n) <= 1e-9 * (1.0 + norm(rise)) {
            continue;
        }
        let Some(run) = unit(sub(surface.places[edge.1], surface.places[edge.0])) else {
            continue;
        };
        let (mut along, mut across) = (false, false);
        for (d, direction) in reached.directions.iter().enumerate() {
            if reached.reaches(d, s) && reached.reaches(d, t) {
                if dot(*direction, run).abs() > ALONG {
                    along = true;
                } else {
                    across = true;
                }
            }
        }
        // A tool across the corner makes it with its end; faces nothing
        // reaches are said to be out of reach already.
        if across || !along {
            continue;
        }
        runs.entry([f.min(g), f.max(g)]).or_default().push(edge);
    }
    let mut out = Vec::new();
    for (faces, mut edges) in runs {
        edges.sort_unstable();
        for chain in chains(&edges) {
            let points: Vec<Vec3> = chain.iter().map(|v| surface.places[*v]).collect();
            // The two ends: the corners farthest apart.
            let from = points[0];
            let far = |p: Vec3| {
                points
                    .iter()
                    .copied()
                    .max_by(|a, b| norm(sub(*a, p)).total_cmp(&norm(sub(*b, p))))
                    .unwrap_or(p)
            };
            let from = far(from);
            let to = far(from);
            let length = edges
                .iter()
                .filter(|(a, _)| chain.contains(a))
                .map(|(a, b)| norm(sub(surface.places[*b], surface.places[*a])))
                .sum::<f64>();
            if length > DEVIATION {
                out.push(Corner {
                    faces,
                    from,
                    to,
                    length,
                });
            }
        }
    }
    out
}

/// Edges in connected runs: each run's corners.
fn chains(edges: &[(usize, usize)]) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = Vec::new();
    for &(a, b) in edges {
        let touching: Vec<usize> = (0..out.len())
            .filter(|&i| out[i].contains(&a) || out[i].contains(&b))
            .collect();
        let mut merged = vec![a, b];
        for i in touching.into_iter().rev() {
            merged.extend(out.swap_remove(i));
        }
        merged.sort_unstable();
        merged.dedup();
        out.push(merged);
    }
    out.sort();
    out
}

/// The end mills a part may be milled with.
#[derive(Debug, Clone, PartialEq)]
pub enum Cutters {
    /// Each its diameter and how deep it reaches, mm.
    Tools(Vec<(f64, f64)>),
    /// Without a tool library: the smallest diameter, and how many
    /// diameters deep a tool reaches.
    Rule { smallest: f64, depth_ratio: f64 },
}

impl Cutters {
    /// The narrowest end mill that reaches a depth; none reaches it.
    pub fn narrowest(&self, depth: f64) -> Option<f64> {
        match self {
            Self::Tools(tools) => tools
                .iter()
                .filter(|(_, reach)| *reach >= depth - 1e-6)
                .map(|(diameter, _)| *diameter)
                .min_by(f64::total_cmp),
            Self::Rule {
                smallest,
                depth_ratio,
            } => Some(smallest.max(depth / depth_ratio)),
        }
    }
}

/// Whether a round is cut along its axis alone: some direction along it
/// reaches it, and none across it does.
fn cut_along(round: &Round, reached: &Reached) -> bool {
    let reaches = |d: usize| round.triangles.iter().any(|&t| reached.reaches(d, t));
    let mut along = false;
    for (d, direction) in reached.directions.iter().enumerate() {
        if dot(*direction, round.axis).abs() > ALONG {
            along |= reaches(d);
        } else if reaches(d) {
            return false;
        }
    }
    along
}

/// A rounded inside corner too tight for every end mill that reaches its
/// depth.
#[derive(Debug, Clone, PartialEq)]
pub struct TightCorner {
    /// The round's place among those given.
    pub round: usize,
    /// The least radius needed, mm; none when no tool reaches the depth.
    pub needed: Option<f64>,
}

/// The rounded inside corners no end mill makes.
pub fn tight_corners(rounds: &[Round], reached: &Reached, cutters: &Cutters) -> Vec<TightCorner> {
    let mut out = Vec::new();
    for (i, round) in rounds.iter().enumerate() {
        if round.is_hole() || !cut_along(round, reached) {
            continue;
        }
        let needed = cutters.narrowest(round.depth()).map(|d| d / 2.0);
        if needed.is_none_or(|needed| round.radius < needed - 1e-3) {
            out.push(TightCorner { round: i, needed });
        }
    }
    out
}

/// A hole's floor: a flat face square to it at one of its ends, meeting it
/// all round in an inside corner.
pub fn flat_floors(surface: &Surface<'_>, rounds: &[Round]) -> Vec<Option<usize>> {
    let mut at: HashMap<usize, Vec<usize>> = HashMap::new();
    for (t, corners) in surface.corners.iter().enumerate() {
        for v in corners {
            at.entry(*v).or_default().push(t);
        }
    }
    rounds
        .iter()
        .map(|round| {
            if !round.is_hole() {
                return None;
            }
            round.triangles.iter().find_map(|&t| {
                let inside = surface.normals[t]?;
                for i in 0..3 {
                    let (a, b) = (surface.corners[t][i], surface.corners[t][(i + 1) % 3]);
                    for &other in at.get(&a).into_iter().flatten() {
                        if !surface.corners[other].contains(&b)
                            || round.faces.contains(&surface.face(other))
                        {
                            continue;
                        }
                        let Some(floor) = surface.normals[other] else {
                            continue;
                        };
                        if dot(floor, round.axis).abs() < ALONG {
                            continue;
                        }
                        // The floor goes on into the hole.
                        let middle = scale(
                            surface.corners[other]
                                .iter()
                                .map(|v| surface.places[*v])
                                .fold([0.0; 3], add),
                            1.0 / 3.0,
                        );
                        if dot(sub(middle, surface.places[a]), inside) > 1e-9 {
                            return Some(surface.face(other));
                        }
                    }
                }
                None
            })
        })
        .collect()
}

/// The axes a part's holes and flat faces give, the largest faces first:
/// `flats` are the flat faces' normals with their areas.
pub fn axes_of(rounds: &[Round], flats: &[(Vec3, f64)]) -> Vec<Vec3> {
    let mut flats = flats.to_vec();
    flats.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut out = vec![[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    out.extend(rounds.iter().filter(|r| r.is_hole()).map(|r| r.axis));
    out.extend(flats.iter().map(|f| f.0));
    out
}
