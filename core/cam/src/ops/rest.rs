// SPDX-License-Identifier: MIT
//! Rest clean-up: what a bigger tool left in a pocket's corners (and in
//! parts it could not enter), cut by a smaller one along the walls
//! (docs/cam.md, "Rest clean-up").
//!
//! The bigger tool of radius `R`, its center kept `R + stock` from the
//! walls, cleared everything within `R` of where its center could go. The
//! smaller tool of radius `r` runs along its own wall loop; where its
//! center is within `R - r` of where the bigger one's could go it cuts
//! nothing new, so only the stretches farther out are cut: the corners
//! the bigger tool rounded, and whole loops where it never went. Each
//! stretch is lengthened a radius at both ends into what is cleared, so
//! that the tool comes in and leaves there.
//!
//! From the stock as the earlier operations cut it (mitcad#2821,
//! [`rest_from_stock`]): the region's pocket loops for this tool, cut at
//! each level only along the stretches where the tool meets material the
//! simulated stock ([`crate::stock::HeightMap`]) still has above that
//! level inside the region. What the earlier passes left (corners, a
//! smaller area, a shallower floor, material away from the walls) is cut;
//! what they cleared is not cut again.

use cavalier_contours::shape_algorithms::ShapeOffsetOptions;
use serde::{Deserialize, Serialize};

use super::contour::shape_loops;
use super::entry::{Entry, EntrySpace, enter};
use super::path::{Area, Path, dist2};
use super::pocket::{PocketOp, is_empty, pocket_fits, pocket_loops, region_shape};
use super::{Depths, Direction, Heights, check_mill};
use crate::CamError;
use crate::geom::{Contour, Region};
use crate::stock::HeightMap;
use crate::tool::{Cutting, Tool};
use crate::toolpath::{PathBuilder, Toolpath};

/// A rest clean-up after a bigger tool.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RestOp {
    /// The pocket the bigger tool cleared.
    pub region: Region,
    /// The bigger tool's diameter (mm).
    pub previous_diameter: f64,
    /// The stock the bigger tool left on the walls (mm).
    #[serde(default)]
    pub previous_stock_to_leave: f64,
    #[serde(default)]
    pub direction: Direction,
    pub depths: Depths,
    pub heights: Heights,
    /// The stock this tool leaves on the walls (mm).
    #[serde(default)]
    pub stock_to_leave: f64,
    pub cutting: Cutting,
    #[serde(default)]
    pub entry: Entry,
}

/// The stretches `(from, to)` along `cut` where the point is outside
/// `cleared`, found every `step` and pinned down by halving.
fn outside_stretches(cut: &Path, cleared: &Area, step: f64) -> Vec<(f64, f64)> {
    stretches_where(cut, step, |p| !cleared.contains(p))
}

/// The stretches `(from, to)` along `cut` where `wanted` holds, found
/// every `step` and pinned down by halving.
fn stretches_where(cut: &Path, step: f64, wanted: impl Fn([f64; 2]) -> bool) -> Vec<(f64, f64)> {
    let total = cut.length();
    let n = ((total / step).ceil() as usize).max(2);
    let outside = |t: f64| cut.point_at(t).is_some_and(&wanted);
    let mut out = Vec::new();
    let mut prev_t = 0.0;
    let mut prev = outside(0.0);
    let mut from = prev.then_some(0.0);
    for i in 1..=n {
        let t = total * i as f64 / n as f64;
        let now = outside(t);
        if now != prev {
            let (mut lo, mut hi) = (prev_t, t);
            for _ in 0..50 {
                let mid = (lo + hi) / 2.0;
                if outside(mid) == prev {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let x = (lo + hi) / 2.0;
            if now {
                from = Some(x);
            } else if let Some(a) = from.take() {
                out.push((a, x));
            }
        }
        prev_t = t;
        prev = now;
    }
    if let Some(a) = from {
        out.push((a, total));
    }
    out
}

/// The stretches of a closed loop to cut, each lengthened by `ext` at
/// both ends; those closer than that joined, round the start too.
fn pieces_of_loop(cut: &Path, stretches: &[(f64, f64)], ext: f64) -> Vec<Path> {
    let total = cut.length();
    if stretches.is_empty() || total <= 0.0 {
        return Vec::new();
    }
    let mut merged: Vec<(f64, f64)> = Vec::new();
    for &(a, b) in stretches {
        match merged.last_mut() {
            Some(last) if a - last.1 < 2.0 * ext => last.1 = b,
            _ => merged.push((a, b)),
        }
    }
    if merged.len() > 1 {
        let first = merged[0];
        let last = *merged.last().expect("a stretch");
        if first.0 + total - last.1 < 2.0 * ext {
            merged.pop();
            merged[0] = (last.0, first.1 + total);
        }
    }
    let twice = cut.joined(cut);
    merged
        .into_iter()
        .map(|(a, b)| {
            let len = b - a + 2.0 * ext;
            if len >= total - 1e-9 {
                return cut.clone();
            }
            let mut from = a - ext;
            if from < 0.0 {
                from += total;
            }
            twice.slice(from, from + len)
        })
        .filter(|p| !p.is_empty())
        .collect()
}

/// The stretches of the walls the smaller tool cuts, in the operation's
/// direction.
pub fn rest_pieces(op: &RestOp, tool: &Tool) -> Result<Vec<Vec<[f64; 2]>>, CamError> {
    Ok(rest_paths(op, tool)?
        .iter()
        .map(|p| {
            let mut pts = vec![p.start().unwrap_or([0.0, 0.0])];
            pts.extend(p.segs.iter().map(|s| s.end));
            pts
        })
        .collect())
}

fn rest_paths(op: &RestOp, tool: &Tool) -> Result<Vec<Path>, CamError> {
    op.region.validate().map_err(CamError::new)?;
    let r = tool.radius();
    if !(op.previous_diameter.is_finite() && op.previous_diameter > tool.diameter + 1e-9) {
        return Err(CamError::new(
            "The tool for the rest must be smaller than the one before it.",
        ));
    }
    for s in [op.stock_to_leave, op.previous_stock_to_leave] {
        if !(s.is_finite() && s >= 0.0) {
            return Err(CamError::new("The stock to leave must be zero or more."));
        }
    }
    let big = op.previous_diameter / 2.0;
    let options = ShapeOffsetOptions::default();
    let shape = region_shape(&op.region);
    // Where this tool's center cuts nothing new: within `big - r` of where
    // the bigger tool's center could go (a hair more, so that a wall the
    // bigger tool ran along counts as cleared).
    let reach = shape.parallel_offset(big + op.previous_stock_to_leave, &options);
    let cleared = if is_empty(&reach) {
        None
    } else {
        Some(Area::of_shape(
            &reach.parallel_offset(-(big - r) - 1e-3, &options),
        ))
    };
    let walls = shape.parallel_offset(r + op.stock_to_leave, &options);
    if is_empty(&walls) {
        return Err(CamError::new("The tool does not fit into the pocket."));
    }
    let step = (r * 0.05).max(1e-3);
    let mut out = Vec::new();
    for l in shape_loops(&walls, false) {
        let l: Contour = if op.direction == Direction::Conventional {
            l.reversed()
        } else {
            l
        };
        let cut = Path::of(&l);
        let stretches = match &cleared {
            Some(c) => outside_stretches(&cut, c, step),
            None => vec![(0.0, cut.length())],
        };
        out.extend(pieces_of_loop(&cut, &stretches, r));
    }
    Ok(out)
}

/// The toolpath of a rest clean-up: each stretch at every level, nearest
/// first, coming down by the entry and going up to the retract height
/// after it.
pub fn rest(op: &RestOp, tool: &Tool) -> Result<Toolpath, CamError> {
    check_mill(tool, &op.cutting, &op.depths)?;
    op.heights.validate(op.depths.top)?;
    op.entry.validate()?;
    let levels = op.depths.levels()?;
    let ordered = nearest_first(rest_paths(op, tool)?);
    let wall = tool.radius() + op.stock_to_leave;
    let fits = |c: [f64; 2], radius: f64| pocket_fits(&op.region, wall, c, radius);
    let space = EntrySpace {
        helix_fits: &fits,
        min_ramp: tool.radius(),
        max_helix_step: None,
    };
    let levels: Vec<(f64, Vec<Path>)> = levels.iter().map(|&z| (z, ordered.clone())).collect();
    Ok(cut_levels(
        &levels,
        &op.depths,
        &op.heights,
        &op.entry,
        &op.cutting,
        &space,
    ))
}

/// The stretches in cutting order: each the nearest to where the one
/// before ended, from the work zero.
fn nearest_first(mut left: Vec<Path>) -> Vec<Path> {
    let mut ordered = Vec::new();
    let mut at = [0.0, 0.0];
    while !left.is_empty() {
        let i = (0..left.len())
            .min_by(|&a, &b| {
                let da = dist2(left[a].start().unwrap_or(at), at);
                let db = dist2(left[b].start().unwrap_or(at), at);
                da.total_cmp(&db)
            })
            .expect("a stretch");
        let p = left.remove(i);
        at = p.end().unwrap_or(at);
        ordered.push(p);
    }
    ordered
}

/// Cuts each level's stretches in their order at its height: up to the
/// retract height between them, down by the entry from the level above
/// (the top for the first), the clearance at the start and the end.
fn cut_levels(
    levels: &[(f64, Vec<Path>)],
    depths: &Depths,
    heights: &Heights,
    entry: &Entry,
    cutting: &Cutting,
    space: &EntrySpace,
) -> Toolpath {
    let mut b = PathBuilder::new();
    let mut entered = false;
    for (li, (z, pieces)) in levels.iter().enumerate() {
        let z = *z;
        let top = if li == 0 {
            depths.top
        } else {
            levels[li - 1].0
        };
        for p in pieces {
            let Some(start) = p.start() else {
                continue;
            };
            let hop = if entered {
                heights.retract
            } else {
                heights.clearance
            };
            b.retract_to(start, hop);
            b.rapid([start[0], start[1], heights.approach()]);
            enter(&mut b, entry, p, top, z, cutting.plunge_feed, space);
            p.cut(&mut b, z, z, cutting.feed);
            entered = true;
        }
    }
    if let Some(end) = b.at() {
        b.rapid([end[0], end[1], heights.clearance]);
    }
    b.finish()
}

/// A rest clean-up of the material earlier operations left (mitcad#2821):
/// the region to clean up and the levels to cut, the stock as those
/// operations cut it given apart ([`rest_from_stock`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RestStockOp {
    /// The area cleaned up.
    pub region: Region,
    /// The distance between the pocket loops (mm); 40 % of the width the
    /// tool's end cuts flat when none, as a pocket's.
    #[serde(default)]
    pub stepover: Option<f64>,
    #[serde(default)]
    pub direction: Direction,
    pub depths: Depths,
    pub heights: Heights,
    /// The stock this tool leaves on the walls (mm).
    #[serde(default)]
    pub stock_to_leave: f64,
    pub cutting: Cutting,
    #[serde(default)]
    pub entry: Entry,
}

/// Material up to this thick (mm) over a level counts as none.
pub const REST_TOLERANCE: f64 = 0.01;

/// The nodes of a height map's grid that hold material over a level, with
/// their sums from the grid's origin (a summed-area table), so that a box
/// without any is passed over at once.
struct Material<'a> {
    stock: &'a HeightMap,
    here: Vec<bool>,
    sums: Vec<u32>,
}

impl<'a> Material<'a> {
    fn new(stock: &'a HeightMap, here: Vec<bool>) -> Material<'a> {
        let g = stock.grid;
        let w = g.nx + 1;
        let mut sums = vec![0u32; w * (g.ny + 1)];
        for j in 0..g.ny {
            let mut row = 0u32;
            for i in 0..g.nx {
                row += u32::from(here[g.index(i, j)]);
                sums[(j + 1) * w + i + 1] = sums[j * w + i + 1] + row;
            }
        }
        Material { stock, here, sums }
    }

    fn any(&self) -> bool {
        self.sums.last().is_some_and(|&n| n > 0)
    }

    /// Whether a node with material is within `r` of `c`.
    fn within(&self, c: [f64; 2], r: f64) -> bool {
        let g = self.stock.grid;
        let Some((i0, i1)) = g.span(0, c[0] - r, c[0] + r) else {
            return false;
        };
        let Some((j0, j1)) = g.span(1, c[1] - r, c[1] + r) else {
            return false;
        };
        let w = g.nx + 1;
        let count = self.sums[(j1 + 1) * w + i1 + 1] + self.sums[j0 * w + i0]
            - self.sums[j0 * w + i1 + 1]
            - self.sums[(j1 + 1) * w + i0];
        if count == 0 {
            return false;
        }
        let r2 = r * r;
        (j0..=j1).any(|j| {
            let dy = g.y(j) - c[1];
            (i0..=i1).any(|i| {
                let dx = g.x(i) - c[0];
                self.here[g.index(i, j)] && dx * dx + dy * dy <= r2
            })
        })
    }
}

/// The stretches of the region's pocket loops to cut at each level: where
/// the tool meets material the stock has above the level inside the
/// region (less the stock to leave and half the grid's step along the
/// outlines, which the grid does not see).
fn rest_stock_levels(
    op: &RestStockOp,
    stock: &HeightMap,
    tool: &Tool,
) -> Result<Vec<(f64, Vec<Path>)>, CamError> {
    if !(op.stock_to_leave.is_finite() && op.stock_to_leave >= 0.0) {
        return Err(CamError::new("The stock to leave must be zero or more."));
    }
    let pocket = PocketOp {
        region: op.region.clone(),
        stepover: op.stepover,
        direction: op.direction,
        depths: op.depths,
        heights: op.heights,
        stock_to_leave: op.stock_to_leave,
        cutting: op.cutting,
        entry: op.entry,
        adaptive: None,
        finish: Default::default(),
    };
    let loops: Vec<Path> = pocket_loops(&pocket, tool)?
        .iter()
        .map(|l| Path::of(&l.contour))
        .collect();
    let levels = op.depths.levels()?;
    let r = tool.radius();
    let g = stock.grid;
    let fine = g.step[0].min(g.step[1]);
    let inner = region_shape(&op.region).parallel_offset(
        op.stock_to_leave + fine / 2.0,
        &ShapeOffsetOptions::default(),
    );
    let mut inside = vec![false; g.nodes()];
    if !is_empty(&inner) {
        let area = Area::of_shape(&inner);
        if let Some((lo, hi)) = area.bounds()
            && let (Some((i0, i1)), Some((j0, j1))) =
                (g.span(0, lo[0], hi[0]), g.span(1, lo[1], hi[1]))
        {
            for j in j0..=j1 {
                for i in i0..=i1 {
                    inside[g.index(i, j)] = area.contains([g.x(i), g.y(j)]);
                }
            }
        }
    }
    let step = (r * 0.05).min(fine / 2.0).max(1e-3);
    let mut out = Vec::new();
    for z in levels {
        let here: Vec<bool> = inside
            .iter()
            .zip(&stock.z)
            .map(|(&inside, &h)| inside && h > z + REST_TOLERANCE)
            .collect();
        let material = Material::new(stock, here);
        let mut pieces = Vec::new();
        if material.any() {
            for cut in &loops {
                let stretches = stretches_where(cut, step, |c| material.within(c, r));
                pieces.extend(pieces_of_loop(cut, &stretches, r));
            }
        }
        out.push((z, nearest_first(pieces)));
    }
    Ok(out)
}

/// The toolpath of a rest clean-up of what earlier operations left in
/// `stock` (their moves cut into it by [`crate::stock::simulate`], on a
/// grid in the same work coordinates): at each level the stretches of
/// the region's pocket loops where the tool meets material left above
/// it, nearest first, each coming down by the entry and going up to the
/// retract height after it. Nothing left: no moves.
pub fn rest_from_stock(
    op: &RestStockOp,
    stock: &HeightMap,
    tool: &Tool,
) -> Result<Toolpath, CamError> {
    check_mill(tool, &op.cutting, &op.depths)?;
    op.heights.validate(op.depths.top)?;
    op.entry.validate()?;
    let levels = rest_stock_levels(op, stock, tool)?;
    let wall = tool.radius() + op.stock_to_leave;
    let fits = |c: [f64; 2], radius: f64| pocket_fits(&op.region, wall, c, radius);
    let space = EntrySpace {
        helix_fits: &fits,
        min_ramp: tool.radius(),
        max_helix_step: None,
    };
    Ok(cut_levels(
        &levels,
        &op.depths,
        &op.heights,
        &op.entry,
        &op.cutting,
        &space,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::path;
    use crate::ops::pocket::tests::{assert_no_gouge, floor_points};

    fn op(region: Region, previous_diameter: f64) -> RestOp {
        RestOp {
            region,
            previous_diameter,
            previous_stock_to_leave: 0.0,
            direction: Direction::Climb,
            depths: Depths {
                top: 0.0,
                bottom: -3.0,
                step_down: 3.0,
            },
            heights: Heights {
                clearance: 10.0,
                retract: 2.0,
                feed: None,
            },
            stock_to_leave: 0.0,
            cutting: Cutting {
                spindle_rpm: 20000.0,
                feed: 800.0,
                plunge_feed: 200.0,
            },
            entry: Entry::Plunge,
        }
    }

    #[test]
    fn the_corners_a_bigger_tool_rounded_are_cleaned_up() {
        let tool = Tool::flat_end_mill(2, 4.0);
        let region = Region::new(Contour::rectangle([0.0, 0.0], [40.0, 30.0]), vec![]);
        let o = op(region.clone(), 10.0);
        let pieces = rest_paths(&o, &tool).unwrap();
        assert_eq!(pieces.len(), 4, "one stretch per corner");
        for p in &pieces {
            // About 2 x 2.92 round the corner and a radius more at each
            // end.
            assert!(p.length() > 6.0 && p.length() < 14.0, "{}", p.length());
        }
        let t = rest(&o, &tool).unwrap();
        assert_no_gouge(&region, 2.0, &t, 0.0);
        // After both tools, every point the small tool can reach is within
        // reach of one of them: the big tool's cleared area or the rest.
        let big = region_shape(&region).parallel_offset(5.0, &ShapeOffsetOptions::default());
        let big = Area::of_shape(&big.parallel_offset(-5.0, &ShapeOffsetOptions::default()));
        // What the small tool can reach: the pocket with corners of its
        // radius.
        let small = region_shape(&region).parallel_offset(2.0, &ShapeOffsetOptions::default());
        let small = Area::of_shape(&small.parallel_offset(-2.0, &ShapeOffsetOptions::default()));
        let pts = floor_points(&t, -3.0);
        let mut corners = 0;
        let mut x = 0.125;
        while x <= 40.0 {
            let mut y = 0.125;
            while y <= 30.0 {
                let q = [x, y];
                assert!(path::inside_region(&region, q));
                if small.contains(q) && !big.contains(q) {
                    corners += 1;
                    assert!(
                        pts.iter().any(|p| dist2(*p, q) <= 2.0 + 1e-6),
                        "material left at ({x}, {y})"
                    );
                }
                y += 0.25;
            }
            x += 0.25;
        }
        assert!(corners > 0);
        // Nothing is cut away from the corners.
        for p in &pts {
            let to_corner = [[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [0.0, 30.0]]
                .iter()
                .map(|c| dist2(*p, *c))
                .fold(f64::INFINITY, f64::min);
            assert!(to_corner < 12.0, "a cut away from the corners at {p:?}");
        }
    }

    #[test]
    fn a_slot_the_bigger_tool_could_not_enter_is_cut_whole() {
        let tool = Tool::flat_end_mill(2, 4.0);
        // 7 mm wide: a 10 mm tool never went in.
        let region = Region::new(Contour::rectangle([0.0, 0.0], [30.0, 7.0]), vec![]);
        let o = op(region.clone(), 10.0);
        let pieces = rest_paths(&o, &tool).unwrap();
        assert_eq!(pieces.len(), 1);
        let whole = Path::of(&Contour::rectangle([2.0, 2.0], [28.0, 5.0]));
        assert!((pieces[0].length() - whole.length()).abs() < 1e-6);
        assert_no_gouge(&region, 2.0, &rest(&o, &tool).unwrap(), 0.0);
    }

    #[test]
    fn the_rest_tool_must_be_the_smaller() {
        let tool = Tool::flat_end_mill(2, 10.0);
        let region = Region::new(Contour::rectangle([0.0, 0.0], [40.0, 30.0]), vec![]);
        assert!(rest(&op(region, 6.0), &tool).is_err());
    }

    // From the stock as earlier operations cut it (mitcad#2821).

    use crate::ops::pocket::pocket;
    use crate::program::{Coolant, Program, ProgramOp, SpindleDirection};
    use crate::stock::{Grid, simulate};

    fn cutting() -> Cutting {
        Cutting {
            spindle_rpm: 20000.0,
            feed: 800.0,
            plunge_feed: 200.0,
        }
    }

    fn heights() -> Heights {
        Heights {
            clearance: 10.0,
            retract: 2.0,
            feed: None,
        }
    }

    fn rect(min: [f64; 2], max: [f64; 2]) -> Region {
        Region::new(Contour::rectangle(min, max), vec![])
    }

    /// A pocket of `region` down to `bottom` (at most 3 mm deep: one
    /// level, within the 2 mm tool's flutes).
    fn rough(region: Region, tool: &Tool, bottom: f64) -> Toolpath {
        pocket(
            &PocketOp {
                region,
                stepover: None,
                direction: Direction::Climb,
                depths: Depths {
                    top: 0.0,
                    bottom,
                    step_down: 3.0,
                },
                heights: heights(),
                stock_to_leave: 0.0,
                cutting: cutting(),
                entry: Entry::Plunge,
                adaptive: None,
                finish: Default::default(),
            },
            tool,
        )
        .unwrap()
    }

    fn stock_op(region: Region, bottom: f64, step_down: f64) -> RestStockOp {
        RestStockOp {
            region,
            stepover: None,
            direction: Direction::Climb,
            depths: Depths {
                top: 0.0,
                bottom,
                step_down,
            },
            heights: heights(),
            stock_to_leave: 0.0,
            cutting: cutting(),
            entry: Entry::Plunge,
        }
    }

    /// A block from Z -10 to 0 round the 40 x 30 pocket, cut by the
    /// toolpaths in order.
    fn cut(paths: &[(&Tool, &Toolpath)]) -> HeightMap {
        let mut program = Program::new("Test", 10.0);
        for (tool, toolpath) in paths {
            program.operations.push(ProgramOp {
                copy: None,
                name: "Op".into(),
                tool: (*tool).clone(),
                spindle_rpm: 20000.0,
                spindle: SpindleDirection::Cw,
                coolant: Coolant::Off,
                toolpath: (*toolpath).clone(),
                notes: String::new(),
            });
        }
        let block = HeightMap::flat(Grid::covering([-5.0, -5.0], [45.0, 35.0], 0.25), -10.0, 0.0);
        simulate(&program, block, None, |_, _| {}).stock
    }

    /// The nodes of `region` the tool of radius `r` reaches (its corners
    /// rounded by `r`), kept `margin` from that reach, still above `z`.
    fn left_above(
        stock: &HeightMap,
        region: &Region,
        r: f64,
        margin: f64,
        z: f64,
    ) -> Vec<[f64; 2]> {
        let options = ShapeOffsetOptions::default();
        let reach = region_shape(region).parallel_offset(r, &options);
        let reach = Area::of_shape(&reach.parallel_offset(-(r - margin), &options));
        let g = stock.grid;
        let mut out = Vec::new();
        for j in 0..g.ny {
            for i in 0..g.nx {
                let p = [g.x(i), g.y(j)];
                if reach.contains(p) && stock.at(i, j) > z + REST_TOLERANCE {
                    out.push(p);
                }
            }
        }
        out
    }

    #[test]
    fn rest_from_the_stock_cuts_the_corners_a_bigger_pocket_left_and_nothing_else() {
        let big = Tool::flat_end_mill(1, 6.0);
        let small = Tool::flat_end_mill(3, 2.0);
        let region = rect([0.0, 0.0], [40.0, 30.0]);
        let first = rough(region.clone(), &big, -3.0);
        let before = cut(&[(&big, &first)]);
        assert!(!left_above(&before, &region, 1.0, 0.3, -3.0).is_empty());
        let rest = rest_from_stock(&stock_op(region.clone(), -3.0, 3.0), &before, &small).unwrap();
        assert_no_gouge(&region, 1.0, &rest, 0.0);
        let pts = floor_points(&rest, -3.0);
        assert!(!pts.is_empty());
        // Only round the corners the 6 mm tool rounded.
        for p in &pts {
            let to_corner = [[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [0.0, 30.0]]
                .iter()
                .map(|c| dist2(*p, *c))
                .fold(f64::INFINITY, f64::min);
            assert!(
                to_corner < 6.0 * 6.0,
                "a cut away from the corners at {p:?}"
            );
        }
        let after = cut(&[(&big, &first), (&small, &rest)]);
        let left = left_above(&after, &region, 1.0, 0.3, -3.0);
        assert!(
            left.is_empty(),
            "material left at {:?}",
            &left[..left.len().min(5)]
        );
    }

    #[test]
    fn rest_from_the_stock_clears_what_a_smaller_roughing_left_away_from_the_walls() {
        let big = Tool::flat_end_mill(1, 6.0);
        let small = Tool::flat_end_mill(3, 2.0);
        let region = rect([0.0, 0.0], [40.0, 30.0]);
        // The roughing cleared only the middle.
        let first = rough(rect([10.0, 8.0], [30.0, 22.0]), &big, -3.0);
        let before = cut(&[(&big, &first)]);
        let rest = rest_from_stock(&stock_op(region.clone(), -3.0, 3.0), &before, &small).unwrap();
        assert_no_gouge(&region, 1.0, &rest, 0.0);
        let pts = floor_points(&rest, -3.0);
        // Material between the walls and the roughed middle is cut...
        assert!(
            pts.iter().any(|p| path::region_distance(&region, *p) > 4.0
                && !(p[0] > 10.0 && p[0] < 30.0 && p[1] > 8.0 && p[1] < 22.0)),
            "nothing cut away from the walls"
        );
        // ... and the middle it cleared is not cut again.
        for p in &pts {
            assert!(
                !(p[0] > 13.5 && p[0] < 26.5 && p[1] > 11.5 && p[1] < 18.5),
                "the cleared middle cut again at {p:?}"
            );
        }
        let after = cut(&[(&big, &first), (&small, &rest)]);
        let left = left_above(&after, &region, 1.0, 0.3, -3.0);
        assert!(
            left.is_empty(),
            "material left at {:?}",
            &left[..left.len().min(5)]
        );
    }

    #[test]
    fn rest_from_the_stock_goes_below_a_shallower_roughing() {
        let big = Tool::flat_end_mill(1, 6.0);
        let small = Tool::flat_end_mill(3, 2.0);
        let region = rect([0.0, 0.0], [40.0, 30.0]);
        let first = rough(region.clone(), &big, -1.5);
        let before = cut(&[(&big, &first)]);
        let rest = rest_from_stock(&stock_op(region.clone(), -3.0, 1.5), &before, &small).unwrap();
        assert_no_gouge(&region, 1.0, &rest, 0.0);
        // At the roughing's floor only its corners; below it the whole
        // pocket, its middle too.
        for p in &floor_points(&rest, -1.5) {
            assert!(path::region_distance(&region, *p) < 6.0, "{p:?}");
        }
        assert!(
            floor_points(&rest, -3.0)
                .iter()
                .any(|p| dist2(*p, [20.0, 15.0]) < 4.0)
        );
        let after = cut(&[(&big, &first), (&small, &rest)]);
        let left = left_above(&after, &region, 1.0, 0.3, -3.0);
        assert!(
            left.is_empty(),
            "material left at {:?}",
            &left[..left.len().min(5)]
        );
    }

    #[test]
    fn rest_from_the_stock_after_a_pocket_of_its_own_tool_cuts_nothing() {
        let small = Tool::flat_end_mill(3, 2.0);
        let region = rect([0.0, 0.0], [40.0, 30.0]);
        let first = rough(region.clone(), &small, -3.0);
        let before = cut(&[(&small, &first)]);
        let rest = rest_from_stock(&stock_op(region, -3.0, 3.0), &before, &small).unwrap();
        assert!(
            rest.moves.is_empty(),
            "{:?}",
            &rest.moves[..rest.moves.len().min(5)]
        );
    }

    /// A raised cross given as two overlapping islands (mitcad#5747): the
    /// roughing and the rest from its stock keep off both bars, the rest
    /// cleans up the corners where they meet, and nothing is left.
    #[test]
    fn rest_from_the_stock_keeps_off_islands_that_overlap() {
        let big = Tool::flat_end_mill(1, 6.0);
        let small = Tool::flat_end_mill(3, 2.0);
        let across = Contour::rectangle([10.0, 12.0], [30.0, 16.0]);
        let down = Contour::rectangle([18.0, 8.0], [22.0, 22.0]);
        let region = Region::new(
            Contour::rectangle([0.0, 0.0], [40.0, 30.0]),
            vec![across.clone(), down.clone()],
        );
        let first = rough(region.clone(), &big, -3.0);
        assert_no_gouge(&region, 3.0, &first, 0.0);
        let before = cut(&[(&big, &first)]);
        let rest = rest_from_stock(&stock_op(region.clone(), -3.0, 3.0), &before, &small).unwrap();
        assert_no_gouge(&region, 1.0, &rest, 0.0);
        let pts = floor_points(&rest, -3.0);
        assert!(
            !pts.is_empty(),
            "the corners of the cross are not cleaned up"
        );
        for p in &pts {
            for bar in [&across, &down] {
                assert!(!bar.contains(*p), "a cut through the cross at {p:?}");
            }
        }
        let after = cut(&[(&big, &first), (&small, &rest)]);
        let left = left_above(&after, &region, 1.0, 0.3, -3.0);
        assert!(
            left.is_empty(),
            "material left at {:?}",
            &left[..left.len().min(5)]
        );
    }
}
