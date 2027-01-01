// SPDX-License-Identifier: MIT
//! A Deburr with a lollipop or a dovetail mill cuts from below, so it goes
//! down through the part's holes and beside it. Whether there is room is the
//! setup's to say: the engine is given the stock before anything is cut
//! (stock under an edge is not cut by anything from above), and each way
//! down is run against the stock as the setup's earlier operations leave it.
//! A way that would cut anything there is left out, and told: the neck and
//! the shank by the stock's own map, the head, which cuts from below, by
//! [`under::head_meets`].

#[allow(unused_imports)]
use crate::ops::*;

use super::super::drilled_first::{self, Window};
use super::super::{SetupFrame, table};
use super::DeburrSetup;
use crate::Document;
use crate::cam::engine::Program;
use crate::cam::engine::collision::TriMesh;
use crate::cam::engine::machine::Bounds;
use crate::cam::engine::ops::{Deburred, Way};
use crate::cam::engine::stock::{Cutter, Grid, HeightMap, under};
use crate::cam::engine::tool::Tool;
use crate::cam::engine::toolpath::Move;
use crate::cam::{CamOperation, CamSetup};
use crate::fingerprint::Fingerprint;
use crate::kernel::Kernel;

/// How far apart the stock about a way is looked at (mm), and with at most
/// how many nodes: a way round 100 x 100 mm as closely as a hole's.
const STEP: f64 = 0.1;
const NODES: usize = 1_000_000;

/// What a way may lower the stock by (mm): the grid's and the meshes' own
/// rounding.
const CUTS: f64 = 0.05;

/// How closely the stock body or the round bar is meshed (mm).
const DEVIATION: f64 = 0.01;

/// The box `b` as a mesh that faces out.
fn box_mesh(b: &Bounds) -> TriMesh {
    let corner = |k: usize| [0, 1, 2].map(|i| if k >> i & 1 == 0 { b.min[i] } else { b.max[i] });
    TriMesh {
        vertices: (0..8).map(corner).collect(),
        triangles: [
            [0, 2, 1],
            [1, 2, 3],
            [4, 5, 6],
            [5, 7, 6],
            [0, 1, 4],
            [1, 5, 4],
            [2, 6, 3],
            [3, 6, 7],
            [0, 4, 2],
            [2, 4, 6],
            [1, 3, 5],
            [3, 7, 5],
        ]
        .into(),
    }
}

fn stock_box(sf: &SetupFrame) -> Bounds {
    Bounds {
        min: sf.stock_min,
        max: sf.stock_max,
    }
}

/// `v` to the hundredth, without zeros at its end.
fn short(v: f64) -> f64 {
    let v = (v * 100.0).round() / 100.0;
    if v == 0.0 { 0.0 } else { v }
}

/// `m` as the shank `by` over the tip goes it.
fn lifted(m: &Move, by: f64) -> Move {
    let mut m = *m;
    match &mut m {
        Move::Rapid { to } | Move::Line { to, .. } | Move::Arc { to, .. } => to[2] += by,
    }
    m
}

/// Takes the ways that are not `open` out of the path.
fn without(found: &mut Deburred, open: &[bool]) {
    let (mut moves, mut ways): (Vec<Move>, Vec<Way>) = Default::default();
    for (way, _) in found.ways.iter().zip(open).filter(|(_, open)| **open) {
        let first = moves.len();
        moves.extend_from_slice(&found.path.moves[way.first..way.end]);
        ways.push(Way {
            first,
            end: moves.len(),
            ..*way
        });
    }
    found.path.moves = moves;
    found.length = ways.iter().map(|w| w.length).sum();
    found.chains = ways.len();
    found.ways = ways;
}

/// What the ways left out are told as; `first` says what to do before.
fn closed_in_words(closed: &[Way], first: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut holes: Vec<f64> = closed.iter().filter_map(|w| w.hole).map(short).collect();
    holes.sort_by(f64::total_cmp);
    if !holes.is_empty() {
        let many = holes.len();
        holes.dedup();
        let sizes: Vec<String> = holes.iter().map(|d| format!("Ø{d}")).collect();
        out.push(format!(
            "{} left ({}): there is still stock in the tool's way down. Drill through {first}",
            if many == 1 {
                "1 hole is".to_owned()
            } else {
                format!("{many} holes are")
            },
            sizes.join(", "),
        ));
    }
    let beside: f64 = closed
        .iter()
        .filter(|w| w.hole.is_none())
        .map(|w| w.length)
        .sum();
    if beside > 0.0 {
        out.push(format!(
            "{} of edge is left: there is still stock in the tool's way down beside it. Cut that away {first}",
            super::mm(beside)
        ));
    }
    out
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamDeburrBelowOps<K: Kernel> {
    /// The setup's stock before anything is cut.
    fn cam_deburr_uncut(&self, setup: &CamSetup, sf: &SetupFrame) -> Result<TriMesh, String>;

    /// Takes the ways out of `found` that would cut into the stock as the
    /// earlier operations leave it; what to tell of them. `part` is all of
    /// the part, `stock` [`Self::cam_deburr_uncut`]'s.
    fn cam_deburr_open(
        &self,
        on: &DeburrSetup,
        op: &CamOperation,
        tool: &Tool,
        part: &[&TriMesh],
        stock: &TriMesh,
        found: &mut Deburred,
    ) -> Result<Vec<String>, String>;

    /// How far the tool goes under the part, and whether it goes into the
    /// machine's table where the place of that is known.
    fn cam_deburr_under(
        &self,
        on: &DeburrSetup,
        tool: &Tool,
        part: &TriMesh,
        found: &Deburred,
    ) -> Vec<String>;

    /// Follows the stock body's place in the fingerprint of a Deburr from
    /// below.
    fn cam_deburr_stock_fingerprint(&self, setup: &CamSetup, f: &mut Fingerprint);
}

impl<K: Kernel> CamDeburrBelowOps<K> for Document<K> {
    fn cam_deburr_uncut(&self, setup: &CamSetup, sf: &SetupFrame) -> Result<TriMesh, String> {
        match setup.stock.body() {
            Some(stock) if sf.nest.is_none() => {
                self.cam_work_mesh(&[self.cam_body_placed(&stock)?], sf, DEVIATION)
            }
            _ => Ok(match sf.round_bar() {
                Some(bar) => bar.mesh(DEVIATION),
                None => box_mesh(&stock_box(sf)),
            }),
        }
    }

    fn cam_deburr_open(
        &self,
        on: &DeburrSetup,
        op: &CamOperation,
        tool: &Tool,
        part: &[&TriMesh],
        stock: &TriMesh,
        found: &mut Deburred,
    ) -> Result<Vec<String>, String> {
        let (Some(head), sf) = (tool.undercut(), on.sf) else {
            return Ok(Vec::new());
        };
        if found.ways.is_empty() {
            return Ok(Vec::new());
        }
        let before = |only: Option<&[u32]>| {
            self.cam_program_before(on.setup, sf, on.machine, op, only, on.done)
                .map_err(|name| {
                    format!(
                        "The earlier operation {name} fails, so it can't be told whether the \
                         holes are drilled. Fix it first."
                    )
                })
        };
        // The stock at the first copy of a pattern, and at the others: only
        // the pattern's own operations cut there.
        let mut programs = vec![before(None)?];
        let pattern = on.setup.copied_with(op.id);
        if let Some(pattern) = pattern {
            programs.push(before(Some(&pattern.operations))?);
        }
        let wide = head.radius.max(head.shank) + 1.0;
        let cutter = Cutter::of(tool);
        // (The map knows a shank as far out as the head goes.)
        let shank = (head.shank > head.radius)
            .then(|| Cutter::of(&Tool::flat_end_mill(tool.number, 2.0 * head.shank)));
        let mut open: Vec<Vec<bool>> = Vec::new();
        for way in &found.ways {
            crate::cam::engine::stop::check().map_err(|e| e.to_string())?;
            // (Beside the stock there is nothing to cut.)
            let lo = [0, 1].map(|k| (way.min[k] - wide).max(sf.stock_min[k]));
            let hi = [0, 1].map(|k| (way.max[k] + wide).min(sf.stock_max[k]));
            if lo[0] >= hi[0] || lo[1] >= hi[1] {
                open.push(vec![true; programs.len()]);
                continue;
            }
            let grid = Grid::for_stock(lo, hi, STEP, NODES);
            let uncut = Window {
                hole: lo,
                map: HeightMap::top_of_mesh(grid, sf.stock_min[2], stock),
                lo,
                hi,
            };
            let moves = &found.path.moves[way.first..way.end];
            let part = under::wider_top(grid, under::BESIDE, part);
            let clear = |program: &Program| -> Result<bool, String> {
                let mut window = [uncut.clone()];
                drilled_first::cut(program, &mut window);
                let [Window { mut map, .. }] = window;
                // The head comes in from below, beside what stands there.
                if under::head_meets(&map, &part, &head, moves).map_err(|e| e.to_string())? {
                    return Ok(false);
                }
                let before = map.z.clone();
                let mut at = moves[0].to();
                for m in moves {
                    map.cut_move(&cutter, at, m);
                    if let Some(shank) = &shank {
                        let over = [at[0], at[1], at[2] + head.shank_from];
                        map.cut_move(shank, over, &lifted(m, head.shank_from));
                    }
                    at = m.to();
                }
                Ok(before.iter().zip(&map.z).all(|(a, b)| a - b <= CUTS))
            };
            open.push(programs.iter().map(clear).collect::<Result<_, _>>()?);
        }
        let closed = |by: &dyn Fn(&[bool]) -> bool| -> Vec<Way> {
            let ways = found.ways.iter().zip(&open);
            ways.filter(|(_, open)| by(open)).map(|(w, _)| *w).collect()
        };
        let mut told = closed_in_words(
            &closed(&|open| !open[0]),
            "first, in an earlier operation of this setup. If it is cut already, pick the \
             finished part as the setup's Stock.",
        );
        if let Some(pattern) = pattern {
            let first = format!(
                "in the pattern {} too: its other copies would go down into stock.",
                pattern.name
            );
            told.extend(closed_in_words(
                &closed(&|open| open[0] && !open[1]),
                &first,
            ));
        }
        let open: Vec<bool> = open.iter().map(|o| o.iter().all(|&o| o)).collect();
        if open.contains(&false) {
            without(found, &open);
        }
        Ok(told)
    }

    fn cam_deburr_under(
        &self,
        on: &DeburrSetup,
        tool: &Tool,
        part: &TriMesh,
        found: &Deburred,
    ) -> Vec<String> {
        let lowest = found.ways.iter().map(|w| w.lowest);
        let lowest = lowest.fold(f64::INFINITY, f64::min);
        let bottom = part.vertices.iter().map(|p| p[2]);
        let bottom = bottom.fold(f64::INFINITY, f64::min);
        if !(lowest.is_finite() && bottom.is_finite()) {
            return Vec::new();
        }
        let mut out = vec![if lowest < bottom {
            format!(
                "The tool goes down to Z{}, {} below the part: keep the table, the vise and the parallels clear of it there. Simulate does not show a cut from below.",
                short(lowest),
                super::mm(bottom - lowest)
            )
        } else {
            format!(
                "The tool cuts from below, down to Z{}. Simulate does not show a cut from below.",
                short(lowest)
            )
        }];
        let boxes = table::known_boxes(on.machine, on.setup, &stock_box(on.sf));
        if table::first_into(&boxes, tool.radius(), &found.path.moves).is_some() {
            out.push(
                "The tool goes into the machine's table as it is placed: raise the part."
                    .to_owned(),
            );
        }
        out
    }

    fn cam_deburr_stock_fingerprint(&self, setup: &CamSetup, f: &mut Fingerprint) {
        let Some(stock) = setup.stock.body() else {
            return;
        };
        match self.cam_body_placed(&stock) {
            Ok((_, placed)) => {
                for c in placed.linear.iter().flatten().chain(&placed.translation) {
                    f.f64(*c);
                }
            }
            Err(e) => {
                f.str(&e);
            }
        }
    }
}
