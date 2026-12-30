// SPDX-License-Identifier: MIT
//! Horizontal finishing (docs/cam.md, "3-axis machining"; mitcad#6015):
//! the level areas of the bodies, found by themselves, each finished at
//! its own height by offset passes, after 3D roughing.
//!
//! - **The level areas** are the mesh's level triangles that face up,
//!   those that share edges one area ([`Surface::level_areas`]), between
//!   the top and the bottom; with `floors` only those under them, with a
//!   boundary only those with a part inside it. Areas at the same height
//!   (within a micrometre) are finished together.
//! - **Where the tool may go:** its center may be where the tool, grown to
//!   the sides by the walls' stock to leave, rests no higher than the area
//!   (the exact drop-cutter, a bull nose with its corner), inside the
//!   boundary, and where the flat of its end reaches the area. So the tool
//!   keeps the stock to leave off walls and stops where a fillet at the
//!   floor's edge begins to rise, and runs out over an open edge until its
//!   flat has left the floor. The edges of that are found as 3D roughing
//!   finds a level's ([`super::zlevel`]), and the center is kept the
//!   tolerance and a half inside them.
//! - **The passes** are a pocket's loops ([`super::pocket`]) in that area,
//!   from the middle outwards, spaced for the flat of the tool's end, at
//!   the area's height raised by the floors' stock to leave.
//! - **Between passes** the tool goes straight at the floor where that way
//!   stays inside the area, else up to the retract height, over, and down
//!   at the plunge feed. The highest areas come first, at a height the
//!   nearest next.
//! - An area the tool does not fit onto is left as it is and reported
//!   ([`HorizontalPath::left`]).

use cavalier_contours::polyline::Polyline;
use cavalier_contours::shape_algorithms::Shape;
use serde::{Deserialize, Serialize};

use super::path::{Area, region_distance};
use super::pocket::{
    PocketLoop, PocketOp, Room, check_flat_end, is_empty, link_inside, loops_in, region_shape,
    shape_offset,
};
use super::roughing::{along_boundary, outline, regions_of};
use super::surface::{LevelArea, Surface, SurfaceCutter};
use super::zlevel::{
    Grid, TOLERANCE, check_surface_op, free_chains, grid_step, simplified_loop, travel,
};
use super::{Depths, Direction, Entry, Heights, check_mill};
use crate::CamError;
use crate::geom::{Region, Segment};
use crate::tool::{Cutting, Tool};
use crate::toolpath::{PathBuilder, Toolpath};

/// A floor picked to finish: its area and its height.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Floor {
    pub region: Region,
    pub z: f64,
}

/// A horizontal finishing operation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HorizontalOp {
    /// Where the tool's center goes; anywhere when none.
    #[serde(default)]
    pub boundary: Option<Region>,
    /// Only the level areas under these are finished; all when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub floors: Vec<Floor>,
    /// The distance between passes (mm), at most the width the tool's end
    /// cuts flat; 40 % of that width when none.
    #[serde(default)]
    pub stepover: Option<f64>,
    #[serde(default)]
    pub direction: Direction,
    /// The stock's top: areas at it or above are not cut.
    pub top: f64,
    /// Areas below it are not cut.
    pub bottom: f64,
    pub heights: Heights,
    /// Material left on the walls (mm).
    #[serde(default)]
    pub stock_to_leave: f64,
    /// Material left on the floors (mm).
    #[serde(default)]
    pub floor_stock: f64,
    pub cutting: Cutting,
    /// How far the passes' edges may be from the exact ones between their
    /// points (mm); 0.01 when none.
    #[serde(default)]
    pub tolerance: Option<f64>,
}

/// A horizontal finishing's toolpath, and whether it left level areas the
/// tool does not fit onto.
#[derive(Clone, Debug, PartialEq)]
pub struct HorizontalPath {
    pub toolpath: Toolpath,
    pub left: bool,
}

/// Level areas closer in height than this are finished together (mm).
const SAME_HEIGHT: f64 = 1e-3;

/// How much higher than an area the tool may rest and still be on it (mm).
const ON_FLOOR: f64 = 1e-6;

/// How near a picked floor's outline or height an area's triangle may lie
/// outside it and still be the floor's (mm): the mesh's chords.
const PICK_NEAR: f64 = 0.01;

fn centroid(p: &[[f64; 3]; 3]) -> [f64; 3] {
    std::array::from_fn(|k| (p[0][k] + p[1][k] + p[2][k]) / 3.0)
}

/// The level areas the operation finishes, highest first.
fn areas_of(op: &HorizontalOp, surface: &Surface) -> Vec<LevelArea> {
    let mut areas = surface.level_areas();
    areas.retain(|a| {
        let z = a.z + op.floor_stock;
        z < op.top - 1e-6 && z >= op.bottom - 1e-6
    });
    if op.floors.is_empty() {
        return areas;
    }
    let floors: Vec<(Area, &Floor)> = op
        .floors
        .iter()
        .map(|f| (Area::of_region(&f.region), f))
        .collect();
    for a in &mut areas {
        a.facets.retain(|&i| {
            let c = centroid(surface.facet(i));
            floors.iter().any(|(inside, f)| {
                (f.z - c[2]).abs() <= PICK_NEAR
                    && (inside.contains([c[0], c[1]])
                        || region_distance(&f.region, [c[0], c[1]]) <= PICK_NEAR)
            })
        });
    }
    areas.retain(|a| !a.facets.is_empty());
    areas
}

/// The passes of one area the tool's center goes in, and that area as the
/// straight ways between them must keep inside it.
struct Piece {
    loops: Vec<PocketLoop>,
    allowed: Shape<f64>,
}

/// What the passes at every height share.
struct Finish<'a> {
    op: &'a HorizontalOp,
    surface: &'a Surface,
    tool: &'a Tool,
    /// The tool grown to the sides by the walls' stock to leave.
    envelope: SurfaceCutter,
    /// How far from an area the tool's center may be and its flat still
    /// reach it.
    reach: f64,
    tolerance: f64,
    boundary: Option<(&'a Region, Area)>,
    /// The boundary's outlines as their segments.
    outlines: Vec<Vec<Segment>>,
}

impl Finish<'_> {
    fn in_boundary(&self, p: [f64; 2]) -> bool {
        self.boundary.as_ref().is_none_or(|(_, a)| a.contains(p))
    }

    /// Whether `p` is inside the boundary and not just on its edge.
    fn well_inside(&self, p: [f64; 2]) -> bool {
        self.boundary
            .as_ref()
            .is_none_or(|(region, a)| a.contains(p) && region_distance(region, p) > 1e-3)
    }

    fn marks(&self, areas: &[LevelArea]) -> Vec<bool> {
        let mut marked = vec![false; self.surface.facet_count()];
        for &i in areas.iter().flat_map(|a| &a.facets) {
            marked[i as usize] = true;
        }
        marked
    }

    /// The box round the areas' triangles grown by the reach, as far as the
    /// boundary goes.
    fn bounds(&self, areas: &[LevelArea]) -> Option<([f64; 2], [f64; 2])> {
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for &i in areas.iter().flat_map(|a| &a.facets) {
            for p in self.surface.facet(i) {
                for k in 0..2 {
                    lo[k] = lo[k].min(p[k] - self.reach);
                    hi[k] = hi[k].max(p[k] + self.reach);
                }
            }
        }
        if let Some((_, area)) = &self.boundary {
            let (blo, bhi) = area.bounds()?;
            for k in 0..2 {
                lo[k] = lo[k].max(blo[k]);
                hi[k] = hi[k].min(bhi[k]);
            }
        }
        (lo[0] < hi[0] && lo[1] < hi[1]).then_some((lo, hi))
    }

    /// Where the tool's center goes to finish `areas`, all at `floor`: the
    /// regions the center keeps the margin inside.
    fn regions(&self, areas: &[LevelArea], floor: f64, grid: &Grid) -> Vec<Region> {
        let marked = self.marks(areas);
        let free = |p: [f64; 2]| {
            self.in_boundary(p)
                && self.surface.near(&marked, p, self.reach)
                && self
                    .surface
                    .drop_cutter(&self.envelope, p)
                    .is_none_or(|c| c.z <= floor + ON_FLOOR)
        };
        let blocked: Vec<bool> = grid.nodes().into_iter().map(|p| !free(p)).collect();
        if blocked.iter().all(|&b| b) {
            return Vec::new();
        }
        let loops: Vec<Polyline<f64>> = free_chains(grid, &blocked, &|p| !free(p), 1e-6)
            .iter()
            .filter(|c| c.closed)
            .map(|c| along_boundary(&c.points, &self.outlines, &free, 3.0 * grid.h))
            .filter_map(|points| outline(&points, &simplified_loop(&points, self.tolerance / 2.0)))
            .map(|c| c.to_pline())
            .collect();
        if loops.is_empty() {
            return Vec::new();
        }
        let margin = self.margin();
        regions_of(&Shape::from_plines(loops))
            .into_iter()
            .filter(|r| !is_empty(&shape_offset(&region_shape(r), margin)))
            .collect()
    }

    fn margin(&self) -> f64 {
        1.5 * self.tolerance
    }

    /// The passes in a region the tool's center goes in.
    fn piece(&self, region: &Region) -> Result<Piece, CamError> {
        let margin = self.margin();
        let pocket = PocketOp {
            region: region.clone(),
            stepover: self.op.stepover,
            direction: self.op.direction,
            depths: Depths {
                top: self.op.top,
                bottom: self.op.bottom,
                step_down: self.tool.flute_length,
            },
            heights: self.op.heights,
            // The region keeps it.
            stock_to_leave: 0.0,
            cutting: self.op.cutting,
            entry: Entry::Plunge,
            adaptive: None,
            finish: Default::default(),
        };
        let room = Room {
            region,
            clear: margin,
            width: self.tool.flat_width(),
            rest: None,
            left: None,
            unmeasured: None,
        };
        Ok(Piece {
            loops: loops_in(&pocket, self.tool, room)?,
            allowed: shape_offset(&region_shape(region), (margin - 1e-4).max(0.0)),
        })
    }

    /// Whether the tool finishes some of `area` from the regions its center
    /// goes in: a triangle of it lies in one, or one's outline comes within
    /// the flat's reach of it.
    fn reached(&self, area: &LevelArea, regions: &[(Area, &Region)]) -> bool {
        let inside = |q: [f64; 2]| regions.iter().any(|(a, _)| a.contains(q));
        area.facets.iter().any(|&i| {
            let c = centroid(self.surface.facet(i));
            inside([c[0], c[1]])
        }) || {
            let marked = self.marks(std::slice::from_ref(area));
            let reach = self.reach + 2.0 * self.tolerance;
            regions.iter().any(|(_, r)| {
                std::iter::once(&r.outer)
                    .chain(&r.islands)
                    .flat_map(|c| &c.vertices)
                    .any(|v| self.surface.near(&marked, v.pos(), reach))
            })
        }
    }

    /// Whether some of `area` lies open inside the boundary: not all of it
    /// under another body standing on it.
    fn open(&self, area: &LevelArea) -> bool {
        let point = SurfaceCutter::flat(1e-3);
        area.facets.iter().any(|&i| {
            let c = centroid(self.surface.facet(i));
            self.in_boundary([c[0], c[1]])
                && self
                    .surface
                    .drop_cutter(&point, [c[0], c[1]])
                    .is_none_or(|rest| rest.z <= area.z + ON_FLOOR)
        })
    }

    /// Cuts the pieces at `z`, the nearest next.
    fn cut(&self, b: &mut PathBuilder, mut pieces: Vec<Piece>, z: f64) {
        let op = self.op;
        while !pieces.is_empty() {
            let at = b.at().map(|p| [p[0], p[1]]);
            let far = |p: &Piece| {
                at.map_or(0.0, |at| {
                    p.loops
                        .first()
                        .map_or(f64::INFINITY, |l| l.contour.distance_to(at))
                })
            };
            let next = (0..pieces.len())
                .min_by(|&i, &j| far(&pieces[i]).total_cmp(&far(&pieces[j])))
                .unwrap_or(0);
            let piece = pieces.remove(next);
            for (k, l) in piece.loops.iter().enumerate() {
                let here = b.at();
                let from = here.map_or(l.contour.vertices[0].pos(), |p| [p[0], p[1]]);
                let c = l.contour.started_near(from);
                let start = c.vertices[0].pos();
                if k > 0 && here.is_some() && link_inside(&piece.allowed, from, start) {
                    b.line([start[0], start[1], z], op.cutting.feed);
                } else {
                    let hop = if here.is_some() {
                        op.heights.retract
                    } else {
                        op.heights.clearance
                    };
                    travel(b, start, hop);
                    b.rapid([start[0], start[1], op.heights.approach()]);
                    b.line([start[0], start[1], z], op.cutting.plunge_feed);
                }
                b.follow(&c, z, op.cutting.feed);
            }
        }
    }
}

/// The toolpath of a horizontal finishing.
pub fn horizontal(
    op: &HorizontalOp,
    surface: &Surface,
    tool: &Tool,
) -> Result<HorizontalPath, CamError> {
    check_flat_end(tool)?;
    op.heights.validate(op.top)?;
    if !(op.bottom.is_finite() && op.bottom < op.top) {
        return Err(CamError::new("The bottom must be below the top."));
    }
    let tolerance = op.tolerance.unwrap_or(TOLERANCE);
    for stock in [op.stock_to_leave, op.floor_stock] {
        check_surface_op(surface, tolerance, stock, op.heights.retract)?;
    }
    if let Some(region) = &op.boundary {
        region.validate().map_err(CamError::new)?;
    }
    for floor in &op.floors {
        floor.region.validate().map_err(CamError::new)?;
    }
    let envelope = SurfaceCutter::of_tool(tool)?
        .under_shank_of(tool)
        .wider(op.stock_to_leave);
    let flat = tool.flat_width() / 2.0;
    let finish = Finish {
        op,
        surface,
        tool,
        envelope,
        // Its flat a little over the edge: beside a wall that stands on the
        // area the tool is just as far from what is under the wall.
        reach: (flat - 2.0 * tolerance).max(flat / 2.0),
        tolerance,
        boundary: op.boundary.as_ref().map(|r| (r, Area::of_region(r))),
        outlines: op
            .boundary
            .iter()
            .flat_map(|r| std::iter::once(&r.outer).chain(&r.islands))
            .map(|c| c.segments())
            .collect(),
    };
    let mut areas = areas_of(op, surface);
    let Some(lowest) = areas.last().map(|a| a.z + op.floor_stock) else {
        return Err(CamError::new(
            "The bodies have no level areas between the top and the bottom.",
        ));
    };
    check_mill(
        tool,
        &op.cutting,
        &Depths {
            top: op.top,
            bottom: lowest,
            // The tool cuts only what is left over the floors.
            step_down: tool.flute_length.min(op.top - lowest),
        },
    )?;
    let step = grid_step(envelope.radius, tolerance);
    let mut b = PathBuilder::new();
    let mut left = false;
    while !areas.is_empty() {
        crate::stop::check()?;
        let floor = areas[0].z;
        let same = areas
            .iter()
            .take_while(|a| floor - a.z <= SAME_HEIGHT)
            .count();
        let mut group: Vec<LevelArea> = areas.drain(..same).collect();
        let Some((lo, hi)) = finish.bounds(&group) else {
            continue;
        };
        let grid = Grid::covering(lo, hi, step)?;
        if finish.boundary.is_some() {
            // An area beside the boundary, which the tool would only brush
            // from inside it, is not finished.
            let nodes: Vec<[f64; 2]> = grid
                .nodes()
                .into_iter()
                .filter(|&p| finish.well_inside(p))
                .collect();
            group.retain(|a| {
                let marked = finish.marks(std::slice::from_ref(a));
                a.facets.iter().any(|&i| {
                    let c = centroid(surface.facet(i));
                    finish.well_inside([c[0], c[1]])
                }) || nodes.iter().any(|&p| surface.near(&marked, p, 0.0))
            });
            if group.is_empty() {
                continue;
            }
        }
        let regions = finish.regions(&group, floor, &grid);
        let placed: Vec<(Area, &Region)> =
            regions.iter().map(|r| (Area::of_region(r), r)).collect();
        left |= group
            .iter()
            .any(|a| finish.open(a) && !finish.reached(a, &placed));
        let pieces = regions
            .iter()
            .map(|r| {
                crate::stop::check()?;
                finish.piece(r)
            })
            .collect::<Result<Vec<Piece>, CamError>>()?;
        finish.cut(&mut b, pieces, floor + op.floor_stock);
    }
    let Some(end) = b.at() else {
        return Err(CamError::new(if left {
            "The tool does not fit onto any of the level areas: choose a smaller tool."
        } else {
            "The horizontal finishing has no level area to cut within its boundary."
        }));
    };
    b.rapid([end[0], end[1], op.heights.clearance]);
    Ok(HorizontalPath {
        toolpath: b.finish(),
        left,
    })
}

#[cfg(test)]
#[path = "horizontal_tests.rs"]
mod tests;
