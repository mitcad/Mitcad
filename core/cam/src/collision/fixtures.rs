// SPDX-License-Identifier: MIT
//! The whole tool against what holds the stock (FX2, docs/cam.md
//! "Fixtures"): the cutter, the shank, the holder and the spindle of each
//! operation along every move of a program, at any speed, against the
//! fixtures' meshes. It is the collision check's exact distance
//! ([`super::check_collisions`]) asked only for the triangles near the
//! move (a tree of their boxes), so that a fixture of many triangles costs
//! little; it tells the first hit of each part in each fixture, and no
//! clearance.
//!
//! The tool is taken [`ALLOWANCE`] smaller all round: a cut that ends
//! exactly on a fixture's face (a facing level with the jaws' top, a cut
//! through stock that lies on a plate) only touches it and is no hit.

use super::{
    Collision, Leg, LegAt, ObstacleKind, Piece, PreparedPart, TriMesh, Triangle, aabb_gap,
    default_arc_tolerance, first_touch, inside, legs, points_aabb, prepare_part, touches,
};
use crate::machine::Bounds;
use crate::program::{Program, ProgramOp};
use crate::spindle::{Frustum, PartShape, SpindleAssembly, SpindleModel, SpindlePart};
use crate::tool::Tool;
use crate::toolpath::{Move, P3};
use mitcad_vec3::add;

/// How much smaller the tool is taken (mm): what only touches is no hit.
pub const ALLOWANCE: f64 = 0.01;

/// The triangles of a leaf of the boxes' tree.
const LEAF: usize = 8;

/// A fixture in the work coordinates, named in words for the messages.
#[derive(Clone, Debug, PartialEq)]
pub struct Fixture {
    pub name: String,
    pub mesh: TriMesh,
}

/// A node of the tree: its box, then its leaf's triangles or its two
/// halves.
struct Node {
    bounds: Bounds,
    /// The triangles `from..to` of a leaf.
    leaf: Option<(usize, usize)>,
    /// The second half's node; the first is the next one.
    second: usize,
}

struct Prepared {
    pieces: Vec<(Piece, Bounds)>,
    nodes: Vec<Node>,
    /// The triangles of a closed mesh, for the inside test.
    closed: Option<Vec<[P3; 3]>>,
}

fn around(pieces: &[(Piece, Bounds)]) -> Bounds {
    let mut b = pieces[0].1;
    for (_, p) in &pieces[1..] {
        for k in 0..3 {
            b.min[k] = b.min[k].min(p.min[k]);
            b.max[k] = b.max[k].max(p.max[k]);
        }
    }
    b
}

impl Prepared {
    fn of(mesh: &TriMesh) -> Prepared {
        let faces = mesh.faces();
        let mut pieces: Vec<(Piece, Bounds)> = faces
            .iter()
            .map(|t| {
                let piece = Piece::Triangle(Triangle(*t));
                (piece, piece.aabb())
            })
            .collect();
        let mut nodes = Vec::new();
        if !pieces.is_empty() {
            let n = pieces.len();
            Self::split(&mut pieces, 0, n, &mut nodes);
        }
        Prepared {
            pieces,
            nodes,
            closed: mesh.closed().then_some(faces),
        }
    }

    /// The tree of the pieces `from..to`, halved across their box's
    /// longest side.
    fn split(pieces: &mut [(Piece, Bounds)], from: usize, to: usize, nodes: &mut Vec<Node>) {
        let bounds = around(&pieces[from..to]);
        let at = nodes.len();
        nodes.push(Node {
            bounds,
            leaf: (to - from <= LEAF).then_some((from, to)),
            second: 0,
        });
        if to - from <= LEAF {
            return;
        }
        let side = |k: usize| bounds.max[k] - bounds.min[k];
        let axis = (0..3)
            .max_by(|&a, &b| side(a).total_cmp(&side(b)))
            .unwrap_or(0);
        let half = (to - from) / 2;
        pieces[from..to].select_nth_unstable_by(half, |a, b| {
            (a.1.min[axis] + a.1.max[axis]).total_cmp(&(b.1.min[axis] + b.1.max[axis]))
        });
        Self::split(pieces, from, from + half, nodes);
        nodes[at].second = nodes.len();
        Self::split(pieces, from + half, to, nodes);
    }

    /// Calls `visit` with each triangle whose box comes within `reach` of
    /// `near`.
    fn near(&self, near: &Bounds, reach: f64, mut visit: impl FnMut(&Piece)) {
        if self.nodes.is_empty() {
            return;
        }
        let mut stack = vec![0usize];
        while let Some(i) = stack.pop() {
            let node = &self.nodes[i];
            if aabb_gap(near, &node.bounds) > reach {
                continue;
            }
            match node.leaf {
                Some((from, to)) => {
                    for (piece, bounds) in &self.pieces[from..to] {
                        if aabb_gap(near, bounds) <= reach {
                            visit(piece);
                        }
                    }
                }
                None => {
                    stack.push(node.second);
                    stack.push(i + 1);
                }
            }
        }
    }
}

/// A part of the spindle assembly [`ALLOWANCE`] smaller all round.
fn smaller(part: &SpindlePart) -> SpindlePart {
    let shape = match &part.shape {
        PartShape::Revolved { sections } => {
            let low = sections.iter().map(|s| s.z0).fold(f64::INFINITY, f64::min);
            PartShape::Revolved {
                sections: sections
                    .iter()
                    .map(|s| Frustum {
                        // The lowest end up: what is above it is inside
                        // the part over it, or the holder's nose.
                        z0: if s.z0 <= low + 1e-9 {
                            (s.z0 + ALLOWANCE).min(s.z1)
                        } else {
                            s.z0
                        },
                        z1: s.z1,
                        r0: (s.r0 - ALLOWANCE).max(0.0),
                        r1: (s.r1 - ALLOWANCE).max(0.0),
                    })
                    .collect(),
            }
        }
        mesh => mesh.clone(),
    };
    SpindlePart {
        shape,
        ..part.clone()
    }
}

/// The parts of one operation on their way: which have hit what.
struct Check<'a> {
    op: &'a ProgramOp,
    parts: &'a [PreparedPart],
    fixtures: &'a [Fixture],
    prepared: &'a [Prepared],
    done: Vec<Vec<bool>>,
    tolerance: f64,
}

impl Check<'_> {
    /// The hits of one leg, in their order along it.
    fn leg(&mut self, at: &LegAt, start: bool, hits: &mut Vec<Collision>) {
        let hull_box = points_aabb(&at.leg.hull());
        let mut contacts: Vec<(f64, usize, usize)> = Vec::new();
        for (pi, part) in self.parts.iter().enumerate() {
            for (bi, obstacle) in self.prepared.iter().enumerate() {
                if self.done[pi][bi] {
                    continue;
                }
                let mut contact: Option<f64> = None;
                if start
                    && let Some(faces) = &obstacle.closed
                    && inside(add(part.anchor, at.leg.point(0.0)), faces)
                {
                    contact = Some(0.0);
                }
                for pp in &part.pieces {
                    let swept = Bounds {
                        min: add(pp.aabb.min, hull_box.min),
                        max: add(pp.aabb.max, hull_box.max),
                    };
                    obstacle.near(&swept, part.margin + super::TOUCH, |piece| {
                        if contact == Some(0.0)
                            || !touches(&at.leg, &pp.piece, part.margin, piece, self.tolerance)
                        {
                            return;
                        }
                        let s = first_touch(&at.leg, &pp.piece, part.margin, piece, self.tolerance);
                        contact = Some(contact.map_or(s, |c| c.min(s)));
                    });
                }
                if let Some(s) = contact {
                    contacts.push((s, pi, bi));
                }
            }
        }
        contacts.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        for (s, pi, bi) in contacts {
            self.done[pi][bi] = true;
            let part = &self.parts[pi];
            hits.push(Collision {
                message: format!(
                    "{}: {} runs into the fixture {}.",
                    self.op.name,
                    part.kind.words(),
                    self.fixtures[bi].name
                ),
                operation: at.operation,
                move_index: at.move_index,
                leg: at.line,
                line: None,
                part: part.kind,
                part_name: part.name.clone(),
                obstacle: ObstacleKind::Fixture,
                obstacle_index: bi,
                rapid: at.rapid,
                at: at.leg.point(s),
                change: None,
            });
        }
    }
}

/// Where the program's tools run into the fixtures (the module's
/// documentation), with a spindle model for each operation as
/// [`super::check_collisions_per_operation`] takes them: per operation the
/// first hit of each part in each fixture, in the program's order.
pub fn fixture_collisions(
    program: &Program,
    models: &[SpindleModel],
    fixtures: &[Fixture],
) -> Vec<Collision> {
    let mut hits = Vec::new();
    if fixtures.is_empty() {
        return hits;
    }
    let prepared: Vec<Prepared> = fixtures.iter().map(|f| Prepared::of(&f.mesh)).collect();
    let none = SpindleModel::default();
    let mut previous: Option<(u32, P3)> = None;
    for (oi, op) in program.operations.iter().enumerate() {
        let Some(first) = op.toolpath.moves.first() else {
            continue;
        };
        let model = models.get(oi).or(models.last()).unwrap_or(&none);
        // As wide as it is: a thread mill with its teeth, which the program
        // has without them.
        let tool = Tool {
            diameter: program.printed_diameter(&op.tool).max(op.tool.diameter),
            ..op.tool.clone()
        };
        let parts: Vec<PreparedPart> = SpindleAssembly::new(model, &tool)
            .parts
            .iter()
            .map(|p| prepare_part(&smaller(p)))
            .collect();
        let mut check = Check {
            op,
            parts: &parts,
            fixtures,
            prepared: &prepared,
            done: vec![vec![false; fixtures.len()]; parts.len()],
            tolerance: default_arc_tolerance(),
        };
        let mut at = match previous {
            // The same tool goes on from where the last operation left it.
            Some((tool, end)) if tool == op.tool.number => end,
            // After a tool change: above the first point at the safe
            // height.
            _ => {
                let to = first.to();
                let above = [to[0], to[1], to[2].max(program.safe_z)];
                let start = LegAt {
                    operation: oi,
                    move_index: 0,
                    line: 0,
                    rapid: true,
                    leg: Leg::Line { a: above, b: above },
                };
                check.leg(&start, true, &mut hits);
                above
            }
        };
        for (mi, m) in op.toolpath.moves.iter().enumerate() {
            for (leg, line) in legs(at, m) {
                let leg_at = LegAt {
                    operation: oi,
                    move_index: mi,
                    line,
                    rapid: matches!(m, Move::Rapid { .. }),
                    leg,
                };
                check.leg(&leg_at, false, &mut hits);
            }
            at = m.to();
        }
        previous = Some((op.tool.number, at));
    }
    hits
}

#[cfg(test)]
#[path = "fixtures_tests.rs"]
mod tests;
