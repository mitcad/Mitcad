// SPDX-License-Identifier: MIT
//! Terrain from survey points (mitcad#3363): the ground's height on a grid
//! of square cells, the volumes above and below a datum elevation and the
//! contour lines of elevations, worked out of points given one at a time,
//! so that a scan read a chunk at a time from disk is never held whole.
//!
//! - [`Grid`]: square cells of the analysis' size over an area of the
//!   design's XY plane. The cell size is the analysis' resolution, chosen
//!   by the user and independent of how many points the view shows; at most
//!   [`MAX_CELLS`] cells. A point a rounding step outside the cells (the
//!   box's corners are worked out apart from the points) is in the edge
//!   cell, so the scan's outermost points are never dropped.
//! - [`Heights`]: each cell's height is the mean elevation (design Z) of
//!   the points that fall in it. A cell without points that has points in
//!   at least half its eight neighbours takes their mean ([`FILL_PASSES`]
//!   rounds), so small gaps in the scan do not count as holes, while the
//!   area beyond the scan's edge stays empty.
//! - [`volumes`]: over the cells whose middle is inside the boundary (every
//!   cell with a height when there is none), the volume above the datum
//!   (cut: the cells' heights above it times their area) and below it
//!   (fill), each exact for a ground flat within each cell. Cells inside
//!   the boundary without a height are counted, not guessed.
//! - [`contour`]: the lines where the heights cross an elevation, by
//!   marching squares between the cells' middles (a saddle split by the
//!   mean of its four corners), joined into polylines, closed where they
//!   come round; [`simplify`] thins them within a tolerance.

use std::collections::HashMap;

use super::filter::inside;

/// The most cells of a terrain's grid.
pub const MAX_CELLS: usize = 8_000_000;
/// The most contour levels made at once.
pub const MAX_LEVELS: usize = 200;
/// Rounds that give a cell without points its neighbours' mean height.
pub const FILL_PASSES: usize = 3;
/// How far (mm) outside the grid's cells a point still counts as in its
/// edge cell: rounding of the box's corners, not a place beyond the scan.
pub const EDGE_SLACK: f64 = 1e-6;
/// The same slack relative to the coordinates' size, for survey
/// coordinates far from the origin, whose rounding steps are larger.
pub const EDGE_RELATIVE: f64 = 1e-12;

/// Square cells over an area of the design's XY plane: cell `(i, j)` spans
/// `low + (i, j) * cell` to `low + (i + 1, j + 1) * cell`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grid {
    pub low: [f64; 2],
    pub cell: f64,
    pub nx: usize,
    pub ny: usize,
}

impl Grid {
    /// The cells of size `cell` (mm) that cover `low` to `high`; refused in
    /// words for a size that is none or one that makes too many cells.
    pub fn new(low: [f64; 2], high: [f64; 2], cell: f64) -> Result<Self, String> {
        if !(cell > 0.0 && cell.is_finite()) {
            return Err(format!(
                "the analysis cell must be greater than zero, got {cell} mm"
            ));
        }
        if !(0..2).all(|k| low[k].is_finite() && high[k].is_finite() && low[k] <= high[k]) {
            return Err("the area to analyze has no size".to_owned());
        }
        let span = |k: usize| ((high[k] - low[k]) / cell).floor() + 1.0;
        let (sx, sy) = (span(0), span(1));
        if sx * sy > MAX_CELLS as f64 {
            return Err(format!(
                "an analysis cell of {cell} mm makes about {} cells over the area, more than the \
                 {MAX_CELLS} worked on: choose a larger cell",
                (sx * sy).round()
            ));
        }
        // Both at most MAX_CELLS: the casts are exact.
        Ok(Self {
            low,
            cell,
            nx: sx as usize,
            ny: sy as usize,
        })
    }

    pub fn cells(&self) -> usize {
        self.nx * self.ny
    }

    /// The cell a place falls in, as `j * nx + i`; None outside the grid.
    /// A place outside the grid's cells by no more than rounding
    /// ([`EDGE_SLACK`], [`EDGE_RELATIVE`]) is in the edge cell: the grid's
    /// box comes from the cloud's box, worked out apart from its points,
    /// so its lowest or highest point may lie a rounding step outside it
    /// (mitcad#3719).
    pub fn cell_of(&self, x: f64, y: f64) -> Option<usize> {
        let i = self.index(x, self.low[0], self.nx)?;
        let j = self.index(y, self.low[1], self.ny)?;
        Some(j * self.nx + i)
    }

    /// The column (or row) of `at` among `n` cells from `low`.
    fn index(&self, at: f64, low: f64, n: usize) -> Option<usize> {
        let offset = at - low;
        if !offset.is_finite() || n == 0 {
            return None;
        }
        let f = (offset / self.cell).floor();
        if f >= 0.0 && f < n as f64 {
            // Within the grid: the cast is exact.
            return Some(f as usize);
        }
        let end = n as f64 * self.cell;
        let slack = EDGE_SLACK.max(EDGE_RELATIVE * at.abs().max(low.abs()).max(end.abs()));
        if f < 0.0 && offset >= -slack {
            Some(0)
        } else if f >= n as f64 && offset - end <= slack {
            Some(n - 1)
        } else {
            None
        }
    }

    /// The middle of cell `(i, j)`.
    pub fn middle(&self, i: usize, j: usize) -> [f64; 2] {
        [
            self.low[0] + (i as f64 + 0.5) * self.cell,
            self.low[1] + (j as f64 + 0.5) * self.cell,
        ]
    }

    pub fn cell_area(&self) -> f64 {
        self.cell * self.cell
    }
}

/// The points' elevations collected by cell.
#[derive(Debug, Clone)]
pub struct Heights {
    grid: Grid,
    sum: Vec<f64>,
    count: Vec<u32>,
    points: u64,
}

impl Heights {
    pub fn new(grid: Grid) -> Self {
        Self {
            grid,
            sum: vec![0.0; grid.cells()],
            count: vec![0; grid.cells()],
            points: 0,
        }
    }

    /// Adds a point (design coordinates, Z up); false when it is outside
    /// the grid.
    pub fn add(&mut self, p: [f64; 3]) -> bool {
        let Some(k) = self.grid.cell_of(p[0], p[1]) else {
            return false;
        };
        if !p[2].is_finite() {
            return false;
        }
        self.sum[k] += p[2];
        self.count[k] = self.count[k].saturating_add(1);
        self.points += 1;
        true
    }

    /// The points added within the grid.
    pub fn points(&self) -> u64 {
        self.points
    }

    /// Each cell's mean height (NaN without points), small gaps filled.
    pub fn surface(&self) -> Surface {
        let grid = self.grid;
        let mut z: Vec<f64> = self
            .sum
            .iter()
            .zip(&self.count)
            .map(|(s, &n)| if n == 0 { f64::NAN } else { s / f64::from(n) })
            .collect();
        let mut filled = 0usize;
        for _ in 0..FILL_PASSES {
            let mut updates = Vec::new();
            for j in 0..grid.ny {
                for i in 0..grid.nx {
                    let k = j * grid.nx + i;
                    if z[k].is_finite() {
                        continue;
                    }
                    let (mut sum, mut n) = (0.0, 0u32);
                    for (di, dj) in NEIGHBOURS {
                        let (Some(a), Some(b)) =
                            (i.checked_add_signed(di), j.checked_add_signed(dj))
                        else {
                            continue;
                        };
                        if a < grid.nx && b < grid.ny && z[b * grid.nx + a].is_finite() {
                            sum += z[b * grid.nx + a];
                            n += 1;
                        }
                    }
                    if n >= 4 {
                        updates.push((k, sum / f64::from(n)));
                    }
                }
            }
            if updates.is_empty() {
                break;
            }
            filled += updates.len();
            for (k, h) in updates {
                z[k] = h;
            }
        }
        Surface { grid, z, filled }
    }
}

const NEIGHBOURS: [(isize, isize); 8] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];

/// The area of the design's XY plane an analysis keeps to (mitcad#3434):
/// regions, each its outer loop and its holes as closed polygons. A point
/// is inside when it lies in a region, inside an odd number of the
/// region's loops: a polygon given by its points is one region of one
/// loop, a sketch profile one region with its holes, several profiles
/// several regions.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Boundary {
    pub regions: Vec<Vec<Vec<[f64; 2]>>>,
}

impl Boundary {
    /// One polygon.
    pub fn polygon(points: Vec<[f64; 2]>) -> Self {
        Boundary {
            regions: vec![vec![points]],
        }
    }

    /// Whether `p` lies inside (see the type).
    pub fn contains(&self, p: [f64; 2]) -> bool {
        self.regions
            .iter()
            .any(|loops| loops.iter().filter(|polygon| inside(polygon, p)).count() % 2 == 1)
    }

    /// Every point of its loops.
    pub fn points(&self) -> impl Iterator<Item = &[f64; 2]> {
        self.regions.iter().flatten().flatten()
    }
}

/// The ground's height per cell (NaN where it is not known).
#[derive(Debug, Clone)]
pub struct Surface {
    pub grid: Grid,
    pub z: Vec<f64>,
    /// Cells without points that took their neighbours' mean.
    pub filled: usize,
}

impl Surface {
    /// Whether cell `(i, j)`'s middle is inside the boundary (any cell
    /// without one).
    fn within(&self, i: usize, j: usize, boundary: Option<&Boundary>) -> bool {
        boundary.is_none_or(|b| b.contains(self.grid.middle(i, j)))
    }

    /// The lowest and highest height of the cells inside the boundary;
    /// None when none has one.
    pub fn range(&self, boundary: Option<&Boundary>) -> Option<(f64, f64)> {
        let mut out: Option<(f64, f64)> = None;
        for j in 0..self.grid.ny {
            for i in 0..self.grid.nx {
                let z = self.z[j * self.grid.nx + i];
                if z.is_finite() && self.within(i, j, boundary) {
                    out = Some(out.map_or((z, z), |(lo, hi)| (lo.min(z), hi.max(z))));
                }
            }
        }
        out
    }
}

/// Volumes of a terrain against a datum elevation (mm, mm², mm³).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Volumes {
    /// Above the datum (cut).
    pub above: f64,
    /// Below the datum (fill).
    pub below: f64,
    /// The area measured: the cells with a height inside the boundary.
    pub area: f64,
    pub cells: usize,
    /// Cells inside the boundary without a height (left out).
    pub empty: usize,
    /// The lowest and highest cell height measured.
    pub low: f64,
    pub high: f64,
}

/// The volumes above and below `datum` over the cells whose middle is
/// inside `boundary` ([`Boundary`]; every cell with a height without one).
pub fn volumes(surface: &Surface, datum: f64, boundary: Option<&Boundary>) -> Volumes {
    let grid = &surface.grid;
    let area = grid.cell_area();
    let mut out = Volumes {
        low: f64::INFINITY,
        high: f64::NEG_INFINITY,
        ..Volumes::default()
    };
    for j in 0..grid.ny {
        for i in 0..grid.nx {
            if !surface.within(i, j, boundary) {
                continue;
            }
            let z = surface.z[j * grid.nx + i];
            if !z.is_finite() {
                if boundary.is_some() {
                    out.empty += 1;
                }
                continue;
            }
            out.cells += 1;
            out.area += area;
            out.above += (z - datum).max(0.0) * area;
            out.below += (datum - z).max(0.0) * area;
            out.low = out.low.min(z);
            out.high = out.high.max(z);
        }
    }
    if out.cells == 0 {
        out.low = 0.0;
        out.high = 0.0;
    }
    out
}

/// The contour levels `base + k * interval` strictly between `low` and
/// `high`; refused in words for an interval that is none or makes too many.
pub fn contour_levels(low: f64, high: f64, interval: f64, base: f64) -> Result<Vec<f64>, String> {
    if !(interval > 0.0 && interval.is_finite()) {
        return Err(format!(
            "the contour interval must be greater than zero, got {interval} mm"
        ));
    }
    if !base.is_finite() {
        return Err("the contours' base elevation must be a number".to_owned());
    }
    let first = ((low - base) / interval).floor() + 1.0;
    let last = ((high - base) / interval).ceil() - 1.0;
    if !(first.is_finite() && last.is_finite()) || last < first {
        return Ok(Vec::new());
    }
    if last - first + 1.0 > MAX_LEVELS as f64 {
        return Err(format!(
            "a contour interval of {interval} mm makes {} levels, more than the {MAX_LEVELS} made \
             at once: choose a larger interval",
            (last - first + 1.0).round()
        ));
    }
    // At most MAX_LEVELS steps.
    let steps = (last - first) as usize;
    Ok((0..=steps)
        .map(|s| base + (first + s as f64) * interval)
        .filter(|level| *level > low && *level < high)
        .collect())
}

/// A contour line in the XY plane.
#[derive(Debug, Clone, PartialEq)]
pub struct ContourLine {
    pub points: Vec<[f64; 2]>,
    /// The last point joins the first.
    pub closed: bool,
}

/// An edge between two cells' middles: horizontal (from `(i, j)` to
/// `(i + 1, j)`) or vertical (to `(i, j + 1)`), as one number.
fn edge(vertical: bool, i: usize, j: usize) -> u64 {
    ((i as u64) << 33) | ((j as u64) << 1) | u64::from(vertical)
}

/// The lines where the heights cross `level` between the middles of the
/// cells inside `boundary` (squares with a corner outside it or without a
/// height are passed over), joined into polylines.
pub fn contour(surface: &Surface, level: f64, boundary: Option<&Boundary>) -> Vec<ContourLine> {
    let grid = &surface.grid;
    let z = |i: usize, j: usize| surface.z[j * grid.nx + i];
    let mut places: HashMap<u64, [f64; 2]> = HashMap::new();
    let mut segments: Vec<(u64, u64)> = Vec::new();
    // The place on an edge where the height is the level.
    let cross =
        |places: &mut HashMap<u64, [f64; 2]>, key: u64, a: (usize, usize), b: (usize, usize)| {
            places.entry(key).or_insert_with(|| {
                let (za, zb) = (z(a.0, a.1), z(b.0, b.1));
                let t = ((level - za) / (zb - za)).clamp(0.0, 1.0);
                let (pa, pb) = (grid.middle(a.0, a.1), grid.middle(b.0, b.1));
                [pa[0] + t * (pb[0] - pa[0]), pa[1] + t * (pb[1] - pa[1])]
            });
            key
        };
    let inside_cell = |i: usize, j: usize| z(i, j).is_finite() && surface.within(i, j, boundary);
    for j in 0..grid.ny.saturating_sub(1) {
        for i in 0..grid.nx.saturating_sub(1) {
            if !(inside_cell(i, j)
                && inside_cell(i + 1, j)
                && inside_cell(i + 1, j + 1)
                && inside_cell(i, j + 1))
            {
                continue;
            }
            let corners = [z(i, j), z(i + 1, j), z(i + 1, j + 1), z(i, j + 1)];
            let case = corners
                .iter()
                .enumerate()
                .fold(0u8, |c, (k, h)| c | (u8::from(*h >= level) << k));
            if case == 0 || case == 15 {
                continue;
            }
            let bottom = || edge(false, i, j);
            let right = || edge(true, i + 1, j);
            let top = || edge(false, i, j + 1);
            let left = || edge(true, i, j);
            let middle_above = corners.iter().sum::<f64>() / 4.0 >= level;
            let pairs: Vec<(u64, u64)> = match case {
                1 | 14 => vec![(left(), bottom())],
                2 | 13 => vec![(bottom(), right())],
                3 | 12 => vec![(left(), right())],
                4 | 11 => vec![(right(), top())],
                6 | 9 => vec![(bottom(), top())],
                7 | 8 => vec![(left(), top())],
                // Saddles: a and c above.
                5 if middle_above => vec![(bottom(), right()), (top(), left())],
                5 => vec![(left(), bottom()), (right(), top())],
                // b and d above.
                10 if middle_above => vec![(left(), bottom()), (right(), top())],
                _ => vec![(bottom(), right()), (top(), left())],
            };
            for (a, b) in pairs {
                let place = |places: &mut HashMap<u64, [f64; 2]>, key: u64| {
                    let vertical = key & 1 == 1;
                    // Within the grid: the casts are exact.
                    let (ki, kj) = ((key >> 33) as usize, ((key >> 1) & 0xffff_ffff) as usize);
                    let other = if vertical { (ki, kj + 1) } else { (ki + 1, kj) };
                    cross(places, key, (ki, kj), other)
                };
                let a = place(&mut places, a);
                let b = place(&mut places, b);
                segments.push((a, b));
            }
        }
    }
    join(&segments, &places)
}

/// Segments sharing their ends joined into polylines: open ones from an
/// end that only one segment has, then the loops.
fn join(segments: &[(u64, u64)], places: &HashMap<u64, [f64; 2]>) -> Vec<ContourLine> {
    let mut ends: HashMap<u64, Vec<usize>> = HashMap::new();
    for (s, (a, b)) in segments.iter().enumerate() {
        ends.entry(*a).or_default().push(s);
        ends.entry(*b).or_default().push(s);
    }
    let mut used = vec![false; segments.len()];
    let mut lines = Vec::new();
    let follow = |start: u64, first: usize, used: &mut Vec<bool>| {
        let mut keys = vec![start];
        let (mut key, mut segment) = (start, first);
        loop {
            used[segment] = true;
            let (a, b) = segments[segment];
            key = if a == key { b } else { a };
            keys.push(key);
            match ends[&key].iter().find(|&&s| !used[s]) {
                Some(&next) => segment = next,
                None => break,
            }
        }
        let closed = keys.len() > 3 && keys.first() == keys.last();
        if closed {
            keys.pop();
        }
        ContourLine {
            points: keys.iter().map(|k| places[k]).collect(),
            closed,
        }
    };
    for s in 0..segments.len() {
        if used[s] {
            continue;
        }
        let (a, b) = segments[s];
        let start = if ends[&a].len() == 1 {
            a
        } else if ends[&b].len() == 1 {
            b
        } else {
            continue;
        };
        lines.push(follow(start, s, &mut used));
    }
    for s in 0..segments.len() {
        if !used[s] {
            let start = segments[s].0;
            lines.push(follow(start, s, &mut used));
        }
    }
    lines
}

/// A polyline thinned so that no point left out is farther than
/// `tolerance` from the line kept (Douglas-Peucker); a closed one keeps at
/// least three points, an open one its ends.
pub fn simplify(line: &ContourLine, tolerance: f64) -> ContourLine {
    // Points at the same place (a contour through cells' middles) once.
    let same = |a: &[f64; 2], b: &[f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) <= 1e-9;
    let mut points: Vec<[f64; 2]> = Vec::with_capacity(line.points.len());
    for p in &line.points {
        if !points.last().is_some_and(|q| same(p, q)) {
            points.push(*p);
        }
    }
    while line.closed && points.len() > 1 && same(&points[0], &points[points.len() - 1]) {
        points.pop();
    }
    let line = &ContourLine {
        points,
        closed: line.closed,
    };
    if line.closed && line.points.len() < 3 {
        return ContourLine {
            points: line.points.clone(),
            closed: false,
        };
    }
    let mut points = line.points.clone();
    if line.closed
        && let Some(first) = points.first().copied()
    {
        points.push(first);
    }
    let n = points.len();
    if n <= 2 {
        return line.clone();
    }
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[n - 1] = true;
    let mut stack = vec![(0usize, n - 1)];
    while let Some((a, b)) = stack.pop() {
        if b <= a + 1 {
            continue;
        }
        let (pa, pb) = (points[a], points[b]);
        let (dx, dy) = (pb[0] - pa[0], pb[1] - pa[1]);
        let length = dx.hypot(dy);
        let distance = |p: [f64; 2]| {
            if length <= f64::EPSILON {
                (p[0] - pa[0]).hypot(p[1] - pa[1])
            } else {
                ((p[0] - pa[0]) * dy - (p[1] - pa[1]) * dx).abs() / length
            }
        };
        let (far, d) = (a + 1..b)
            .map(|k| (k, distance(points[k])))
            .fold((a, -1.0), |best, c| if c.1 > best.1 { c } else { best });
        if d > tolerance {
            keep[far] = true;
            stack.push((a, far));
            stack.push((far, b));
        }
    }
    let mut kept: Vec<[f64; 2]> = points
        .iter()
        .zip(&keep)
        .filter(|(_, k)| **k)
        .map(|(p, _)| *p)
        .collect();
    if line.closed {
        kept.pop();
        if kept.len() < 3 {
            return line.clone();
        }
    }
    ContourLine {
        points: kept,
        closed: line.closed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A surface of the heights given row by row (j), cells of 1.
    fn surface(rows: &[&[f64]]) -> Surface {
        let grid = Grid {
            low: [0.0, 0.0],
            cell: 1.0,
            nx: rows[0].len(),
            ny: rows.len(),
        };
        Surface {
            grid,
            z: rows.iter().flat_map(|r| r.iter().copied()).collect(),
            filled: 0,
        }
    }

    #[test]
    fn a_grid_takes_its_cells_and_refuses_too_many() {
        let grid = Grid::new([0.0, 0.0], [9.9, 4.0], 1.0).unwrap();
        assert_eq!((grid.nx, grid.ny), (10, 5));
        assert_eq!(grid.cell_of(9.9, 4.0), Some(4 * 10 + 9));
        assert_eq!(grid.cell_of(-0.1, 0.0), None);
        assert_eq!(grid.middle(1, 2), [1.5, 2.5]);
        assert!(Grid::new([0.0, 0.0], [1e6, 1e6], 1.0).is_err());
        assert!(Grid::new([0.0, 0.0], [1.0, 1.0], 0.0).is_err());
    }

    /// mitcad#3719: points exactly on each edge of the grid's box and 1e-9
    /// mm outside it (rounding of the box's corners) fall in the edge
    /// cell; points clearly outside still fall in none.
    #[test]
    fn points_on_and_a_rounding_step_outside_the_box_edges_are_in_the_edge_cells() {
        // The far edges just short of a whole number of cells, so the
        // cells end right at the box and not a part cell beyond it.
        let high = [10.0 - 1e-12, 4.0 - 1e-12];
        let grid = Grid::new([0.0, 0.0], high, 1.0).unwrap();
        assert_eq!((grid.nx, grid.ny), (10, 4));
        let cell = |i: usize, j: usize| Some(j * 10 + i);
        // On each edge.
        assert_eq!(grid.cell_of(0.0, 2.5), cell(0, 2));
        assert_eq!(grid.cell_of(high[0], 2.5), cell(9, 2));
        assert_eq!(grid.cell_of(5.5, 0.0), cell(5, 0));
        assert_eq!(grid.cell_of(5.5, high[1]), cell(5, 3));
        assert_eq!(grid.cell_of(0.0, 0.0), cell(0, 0));
        assert_eq!(grid.cell_of(high[0], high[1]), cell(9, 3));
        // 1e-9 mm outside each edge.
        assert_eq!(grid.cell_of(-1e-9, 2.5), cell(0, 2));
        assert_eq!(grid.cell_of(high[0] + 1e-9, 2.5), cell(9, 2));
        assert_eq!(grid.cell_of(5.5, -1e-9), cell(5, 0));
        assert_eq!(grid.cell_of(5.5, high[1] + 1e-9), cell(5, 3));
        assert_eq!(grid.cell_of(-1e-9, -1e-9), cell(0, 0));
        assert_eq!(grid.cell_of(high[0] + 1e-9, high[1] + 1e-9), cell(9, 3));
        // Clearly outside, or no place at all.
        assert_eq!(grid.cell_of(-1e-3, 2.5), None);
        assert_eq!(grid.cell_of(10.001, 2.5), None);
        assert_eq!(grid.cell_of(5.5, -1e-3), None);
        assert_eq!(grid.cell_of(5.5, 4.001), None);
        assert_eq!(grid.cell_of(f64::NAN, 2.5), None);
        assert_eq!(grid.cell_of(f64::INFINITY, 2.5), None);
        assert_eq!(grid.cell_of(5.5, f64::NEG_INFINITY), None);

        // Survey coordinates far from the origin, whose rounding steps are
        // larger.
        let low = [2.5e6, 6.7e6];
        let grid = Grid::new(low, [low[0] + 100.0, low[1] + 50.0], 1.0).unwrap();
        assert_eq!((grid.nx, grid.ny), (101, 51));
        assert_eq!(grid.cell_of(low[0], low[1]), Some(0));
        assert_eq!(grid.cell_of(low[0] - 1e-9, low[1] - 1e-9), Some(0));
        assert_eq!(grid.cell_of(low[0] - 1e-3, low[1]), None);

        // Terrain Volume's heights keep such a point.
        let mut heights = Heights::new(Grid::new([0.0, 0.0], high, 1.0).unwrap());
        assert!(heights.add([-1e-9, -1e-9, 2.0]));
        assert!(heights.add([high[0] + 1e-9, high[1] + 1e-9, 3.0]));
        assert!(!heights.add([-1e-3, 0.0, 4.0]));
        assert_eq!(heights.points(), 2);
    }

    #[test]
    fn heights_are_means_and_small_gaps_are_filled() {
        let grid = Grid::new([0.0, 0.0], [2.5, 2.5], 1.0).unwrap();
        let mut heights = Heights::new(grid);
        for j in 0..3 {
            for i in 0..3 {
                if (i, j) != (1, 1) {
                    let (x, y) = (f64::from(i) + 0.5, f64::from(j) + 0.5);
                    assert!(heights.add([x, y, 2.0]));
                    assert!(heights.add([x, y, 4.0]));
                }
            }
        }
        assert!(!heights.add([10.0, 0.0, 1.0]));
        let surface = heights.surface();
        // The middle cell had no point: its eight neighbours' mean.
        assert_eq!(surface.filled, 1);
        assert!(surface.z.iter().all(|z| (z - 3.0).abs() < 1e-12));
    }

    #[test]
    fn volumes_above_and_below_a_datum_inside_a_boundary() {
        let s = surface(&[&[0.0, 0.0, 0.0], &[0.0, 2.0, 0.0], &[-1.0, f64::NAN, 0.0]]);
        let all = volumes(&s, 0.0, None);
        assert_eq!(all.cells, 8);
        assert!((all.above - 2.0).abs() < 1e-12);
        assert!((all.below - 1.0).abs() < 1e-12);
        // A boundary round the middle column only: its cell without a
        // height is counted as empty.
        let column = [[1.0, -1.0], [2.0, -1.0], [2.0, 4.0], [1.0, 4.0]];
        let some = volumes(&s, 1.0, Some(&Boundary::polygon(column.to_vec())));
        assert_eq!((some.cells, some.empty), (2, 1));
        assert!((some.above - 1.0).abs() < 1e-12);
        assert!((some.below - 1.0).abs() < 1e-12);
    }

    #[test]
    fn a_boundary_with_a_hole_and_a_second_region() {
        // A ring round the middle cell of a 3 x 3 grid (the hole leaves the
        // middle out), and a second region round the top right cell.
        let s = surface(&[&[1.0, 1.0, 1.0], &[1.0, 5.0, 1.0], &[1.0, 1.0, 2.0]]);
        let ring = Boundary {
            regions: vec![vec![
                vec![[-0.5, -0.5], [1.9, -0.5], [1.9, 1.9], [-0.5, 1.9]],
                vec![[1.0, 1.0], [1.8, 1.0], [1.8, 1.8], [1.0, 1.8]],
            ]],
        };
        let measured = volumes(&s, 0.0, Some(&ring));
        // Cells (0,0), (1,0), (0,1) inside; (1,1) in the hole.
        assert_eq!(measured.cells, 3);
        assert!((measured.above - 3.0).abs() < 1e-12, "{measured:?}");
        let mut two = ring.clone();
        two.regions
            .push(vec![vec![[2.1, 2.1], [2.9, 2.1], [2.9, 2.9], [2.1, 2.9]]]);
        let measured = volumes(&s, 0.0, Some(&two));
        assert_eq!(measured.cells, 4);
        assert!((measured.above - 5.0).abs() < 1e-12, "{measured:?}");
        assert!(two.contains([2.5, 2.5]) && !two.contains([1.5, 1.5]));
    }

    #[test]
    fn levels_lie_strictly_between_the_lowest_and_highest() {
        assert_eq!(
            contour_levels(-500.0, 2000.0, 500.0, 0.0).unwrap(),
            vec![0.0, 500.0, 1000.0, 1500.0]
        );
        assert_eq!(contour_levels(0.2, 0.8, 1.0, 0.5).unwrap(), vec![0.5]);
        assert!(contour_levels(0.0, 1.0, 2.0, 0.0).unwrap().is_empty());
        assert!(contour_levels(0.0, 1e6, 1.0, 0.0).is_err());
        assert!(contour_levels(0.0, 1.0, 0.0, 0.0).is_err());
    }

    #[test]
    fn a_peak_gives_a_closed_contour_round_it() {
        let s = surface(&[
            &[0.0, 0.0, 0.0, 0.0],
            &[0.0, 4.0, 4.0, 0.0],
            &[0.0, 4.0, 4.0, 0.0],
            &[0.0, 0.0, 0.0, 0.0],
        ]);
        let lines = contour(&s, 1.0, None);
        assert_eq!(lines.len(), 1);
        let line = &lines[0];
        assert!(line.closed);
        assert_eq!(line.points.len(), 8);
        // A quarter of the way from the outer cells' middles to the inner.
        for p in &line.points {
            assert!(p.iter().all(|c| (0.5..=3.5).contains(c)), "{p:?}");
            let on_ring = p
                .iter()
                .any(|c| (c - 0.75).abs() < 1e-12 || (c - 3.25).abs() < 1e-12);
            assert!(on_ring, "{p:?}");
        }
        // Thinned within a tolerance it keeps the corners' shape.
        let thin = simplify(line, 0.3);
        assert!(thin.closed && thin.points.len() >= 3 && thin.points.len() <= 8);
        // A slope: one open line.
        let slope = surface(&[&[0.0, 1.0, 2.0], &[0.0, 1.0, 2.0], &[0.0, 1.0, 2.0]]);
        let lines = contour(&slope, 1.5, None);
        assert_eq!(lines.len(), 1);
        assert!(!lines[0].closed);
        assert!(lines[0].points.iter().all(|p| (p[0] - 2.0).abs() < 1e-12));
        assert_eq!(simplify(&lines[0], 0.01).points.len(), 2);
    }
}
