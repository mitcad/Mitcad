// SPDX-License-Identifier: MIT
//! Extract Contours and Terrain Volume of a point cloud (mitcad#3363;
//! reference/import-export.md "Survey point clouds"; the algorithms in
//! `crate::point_cloud_tools::terrain`).
//!
//! Both work from every point the cloud keeps: a full import's points are
//! read from its point data file a chunk at a time (only the chunks whose
//! box meets the boundary), an embedded cloud's from the design, each taken
//! into the design's coordinates at the marker (Z up) and collected into a
//! height grid whose cell is the analysis' resolution, given by the user
//! and independent of the points the view shows. So a feature of the
//! ground that the display sample misses still counts.
//!
//! - [`Document::extract_contours`]: for each elevation `base + k *
//!   interval` between the ground's lowest and highest heights, a sketch on
//!   a horizontal plane at that elevation in the root component, named
//!   `Contour <elevation> mm`, with the contour's lines as its own lines
//!   (editable as any sketch's; not linked to the cloud), thinned within a
//!   tolerance (a quarter of the cell unless given). One undo step for all
//!   (`Extract Contours`); a refusal or a cancel leaves the design as it
//!   was.
//! - [`Document::terrain_volume`]: the volumes above and below a datum
//!   elevation inside a boundary (a polygon of the design's XY plane; the
//!   whole cloud without one), the area measured and the cells without
//!   points. It changes nothing in the design.
//!
//! The boundary of either may also be closed sketch profiles
//! (mitcad#3434): each profile's loops, its holes too, taken through its
//! sketch's frame and its component's first placement into the design and
//! seen from above (Z left out), curves followed within a twentieth of the
//! cell. A reference takes every region it means now: a whole sketch text
//! each of its letters, their openings left out (mitcad#7533). A profile
//! that is not found, one on a plane seen edge-on from
//! above or with a closed spline is refused in words.

#[allow(unused_imports)]
use crate::ops::*;
use serde_json::{Value, json};

use super::point_clouds::rigid_inverse;
use super::{Document, ModelError, invalid};
use crate::features::{FeatureDef, FrameDef, ProfileRef, SketchDef, SketchPlane, ValueInput};
use crate::ids::{ComponentUid, EntityUid, FeatureUid};
use crate::kernel::Kernel;
use crate::point_cloud_tools::terrain::{self, Boundary, ContourLine, Grid, Heights, Surface};
use crate::profile::{ProfileLoop, SegmentGeometry};
use crate::sketch::edit::SketchEdit;
use crate::sketch::geometry::Nurbs;
use crate::sketch::{Entity, EntityKind};
use crate::transform::Transform;

pub(crate) type Vec3 = [f64; 3];

/// Points between two progress reports of an embedded cloud.
const PROGRESS_POINTS: usize = 1 << 16;

/// The ground of a cloud to analyze: its cloud, the analysis cell (mm) and
/// the boundary: a polygon of the design's XY plane, or closed profiles of
/// sketches seen from above (mitcad#3434; not both); neither: the whole
/// cloud.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TerrainRequest {
    pub cloud: String,
    pub cell: f64,
    pub boundary: Vec<[f64; 2]>,
    pub profiles: Vec<ProfileRef>,
}

/// What [`Document::extract_contours`] does.
#[derive(Debug, Clone, PartialEq)]
pub struct ContourRequest {
    pub terrain: TerrainRequest,
    /// Between neighbouring elevations (mm).
    pub interval: f64,
    /// An elevation the levels pass through (mm; 0: the design's XY plane).
    pub base: f64,
    /// How far a thinned line may stray from the contour (mm); a quarter
    /// of the cell when none.
    pub tolerance: Option<f64>,
}

/// The contours made.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ContoursMade {
    /// Each sketch made and its elevation, the lowest first.
    pub sketches: Vec<(FeatureUid, f64)>,
    /// Lines (polylines) and line segments put into the sketches.
    pub lines: usize,
    pub segments: usize,
    /// The ground's lowest and highest height measured.
    pub low: f64,
    pub high: f64,
    /// The points read inside the grid, the grid's cells with a height and
    /// those filled from their neighbours.
    pub points: u64,
    pub cells: usize,
    pub filled: usize,
}

impl ContoursMade {
    pub fn json(&self) -> Value {
        json!({
            "sketches": self.sketches.iter().map(|(uid, level)| json!({
                "sketch": uid.to_string(),
                "elevation_mm": level,
            })).collect::<Vec<_>>(),
            "lines": self.lines,
            "segments": self.segments,
            "low_mm": self.low,
            "high_mm": self.high,
            "points": self.points,
            "cells": self.cells,
            "filled": self.filled,
        })
    }
}

/// What [`Document::terrain_volume`] measured (mm, mm², mm³).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TerrainVolume {
    pub datum: f64,
    pub cell: f64,
    /// Above the datum (cut) and below it (fill).
    pub above: f64,
    pub below: f64,
    pub area: f64,
    /// Cells measured, and cells inside the boundary without points.
    pub cells: usize,
    pub empty: usize,
    /// Cells without points that took their neighbours' mean height.
    pub filled: usize,
    pub low: f64,
    pub high: f64,
    /// The points read inside the grid.
    pub points: u64,
}

impl TerrainVolume {
    pub fn json(&self) -> Value {
        json!({
            "datum_mm": self.datum,
            "cell_mm": self.cell,
            "above_mm3": self.above,
            "below_mm3": self.below,
            "net_mm3": self.above - self.below,
            "area_mm2": self.area,
            "cells": self.cells,
            "empty_cells": self.empty,
            "filled_cells": self.filled,
            "low_mm": self.low,
            "high_mm": self.high,
            "points": self.points,
        })
    }
}

/// "1500", "12.5": an elevation for a sketch's name, to a micrometre.
fn elevation_text(level: f64) -> String {
    let rounded = (level * 1000.0).round() / 1000.0;
    let text = format!("{rounded:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

/// Points along a profile segment in its own direction, at most
/// `tolerance` (mm) from the curve; None for a periodic spline.
fn segment_points(geometry: &SegmentGeometry, tolerance: f64) -> Option<Vec<[f64; 2]>> {
    let on_ellipse = |center: [f64; 2], a: f64, b: f64, rotation: f64, t: f64| {
        let (x, y) = (a * t.cos(), b * t.sin());
        [
            center[0] + x * rotation.cos() - y * rotation.sin(),
            center[1] + x * rotation.sin() + y * rotation.cos(),
        ]
    };
    // Steps over `sweep` (radians) of a curve of `radius` at most: each
    // chord within the tolerance.
    let steps = |radius: f64, sweep: f64| -> usize {
        let step = if radius > tolerance {
            2.0 * (1.0 - tolerance / radius).acos()
        } else {
            sweep
        };
        // Within 2..=65536: the cast is exact.
        (sweep / step.max(1e-4)).ceil().clamp(2.0, 65536.0) as usize
    };
    let sweep_of = |start: f64, end: f64| {
        let sweep = end - start;
        if sweep <= 0.0 {
            sweep + std::f64::consts::TAU
        } else {
            sweep
        }
    };
    let along = |center: [f64; 2], a: f64, b: f64, rotation: f64, start: f64, sweep: f64| {
        let n = steps(a.max(b), sweep);
        (0..=n)
            .map(|k| on_ellipse(center, a, b, rotation, start + sweep * k as f64 / n as f64))
            .collect::<Vec<_>>()
    };
    Some(match geometry {
        SegmentGeometry::Line { start, end } => vec![*start, *end],
        SegmentGeometry::Arc {
            center,
            radius,
            start_angle,
            end_angle,
        } => along(
            *center,
            *radius,
            *radius,
            0.0,
            *start_angle,
            sweep_of(*start_angle, *end_angle),
        ),
        SegmentGeometry::Circle {
            center,
            radius,
            start,
        } => along(
            *center,
            *radius,
            *radius,
            0.0,
            *start,
            std::f64::consts::TAU,
        ),
        SegmentGeometry::Ellipse {
            center,
            major_radius,
            minor_radius,
            rotation,
        } => along(
            *center,
            *major_radius,
            *minor_radius,
            *rotation,
            0.0,
            std::f64::consts::TAU,
        ),
        SegmentGeometry::EllipseArc {
            center,
            major_radius,
            minor_radius,
            rotation,
            start_angle,
            end_angle,
        } => along(
            *center,
            *major_radius,
            *minor_radius,
            *rotation,
            *start_angle,
            sweep_of(*start_angle, *end_angle),
        ),
        SegmentGeometry::BSpline { periodic: true, .. } => return None,
        SegmentGeometry::BSpline {
            degree,
            poles,
            weights,
            knots,
            multiplicities,
            ..
        } => {
            let degree = *degree as usize;
            let knots: Vec<f64> = knots
                .iter()
                .zip(multiplicities)
                .flat_map(|(k, m)| std::iter::repeat_n(*k, *m as usize))
                .collect();
            if degree == 0 || poles.len() <= degree || knots.len() != poles.len() + degree + 1 {
                return None;
            }
            let curve = Nurbs {
                degree,
                control: poles.clone(),
                weights: weights.clone(),
                knots,
            };
            let (t0, t1) = curve.domain();
            // Sixteen steps per pole at least, and steps no longer than
            // the tolerance allows over the control polygon's length.
            let length: f64 = poles
                .windows(2)
                .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
                .sum();
            let n = ((length / tolerance.max(1e-6)).sqrt().ceil() as usize)
                .max(16 * poles.len())
                .min(65536);
            (0..=n)
                .map(|k| curve.point(t0 + (t1 - t0) * k as f64 / n as f64))
                .collect()
        }
    })
}

/// A profile loop as a closed polygon of points along its segments (each
/// turned round where it runs against the loop, as
/// `ProfileRegion::polygons` turns them); None for a periodic spline.
fn loop_polygon(profile_loop: &ProfileLoop, tolerance: f64) -> Option<Vec<[f64; 2]>> {
    let distance = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let sampled: Vec<Vec<[f64; 2]>> = profile_loop
        .segments
        .iter()
        .map(|s| segment_points(&s.geometry, tolerance))
        .collect::<Option<_>>()?;
    let mut points: Vec<[f64; 2]> = Vec::new();
    for (i, segment) in sampled.iter().enumerate() {
        let (Some(&first), Some(&last)) = (segment.first(), segment.last()) else {
            continue;
        };
        let reverse = match points.last() {
            Some(&end) => distance(end, last) < distance(end, first),
            None => sampled.get(i + 1).is_some_and(|next| {
                let near = |p: [f64; 2]| {
                    next.first()
                        .zip(next.last())
                        .map_or(f64::INFINITY, |(a, b)| distance(p, *a).min(distance(p, *b)))
                };
                near(first) < near(last)
            }),
        };
        let mut segment = segment.clone();
        if reverse {
            segment.reverse();
        }
        // The point it shares with the one before once.
        let skip = usize::from(
            points
                .last()
                .is_some_and(|&end| distance(end, segment[0]) < 1e-9),
        );
        points.extend(segment.into_iter().skip(skip));
    }
    Some(points)
}

/// The area a polygon encloses (mm², either way round).
fn polygon_area(polygon: &[[f64; 2]]) -> f64 {
    let n = polygon.len();
    let twice: f64 = (0..n)
        .map(|i| {
            let (a, b) = (polygon[i], polygon[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum();
    (twice / 2.0).abs()
}

/// The document's methods of this file, an extension trait: the commands live above the model.
pub trait PointCloudTerrainCommands<K: Kernel> {
    /// The volumes of a cloud's ground above and below `datum` (mm) inside
    /// the request's boundary (see the module).
    fn terrain_volume(
        &self,
        request: &TerrainRequest,
        datum: f64,
    ) -> Result<TerrainVolume, ModelError>;

    /// Contours of a cloud's ground as sketches (see the module).
    fn extract_contours(&mut self, request: &ContourRequest) -> Result<ContoursMade, ModelError>;
}

impl<K: Kernel> PointCloudTerrainCommands<K> for Document<K> {
    fn terrain_volume(
        &self,
        request: &TerrainRequest,
        datum: f64,
    ) -> Result<TerrainVolume, ModelError> {
        if !datum.is_finite() {
            return Err(invalid("the datum elevation must be a number"));
        }
        let (surface, points, boundary) = self.terrain_surface(request)?;
        let measured = terrain::volumes(&surface, datum, boundary.as_ref());
        if measured.cells == 0 {
            return Err(invalid(
                "no cell inside the boundary has points: the boundary misses the scanned ground",
            ));
        }
        Ok(TerrainVolume {
            datum,
            cell: request.cell,
            above: measured.above,
            below: measured.below,
            area: measured.area,
            cells: measured.cells,
            empty: measured.empty,
            filled: surface.filled,
            low: measured.low,
            high: measured.high,
            points,
        })
    }

    fn extract_contours(&mut self, request: &ContourRequest) -> Result<ContoursMade, ModelError> {
        let tolerance = request.tolerance.unwrap_or(request.terrain.cell / 4.0);
        if !(tolerance >= 0.0 && tolerance.is_finite()) {
            return Err(invalid(format!(
                "the contours' tolerance must be zero or more, got {tolerance} mm"
            )));
        }
        let (surface, points, boundary) = self.terrain_surface(&request.terrain)?;
        let boundary = boundary.as_ref();
        let (low, high) = surface
            .range(boundary)
            .ok_or_else(|| invalid("no cell inside the boundary has points"))?;
        let levels =
            terrain::contour_levels(low, high, request.interval, request.base).map_err(invalid)?;
        let mut made = ContoursMade {
            low,
            high,
            points,
            cells: surface.z.iter().filter(|z| z.is_finite()).count(),
            filled: surface.filled,
            ..ContoursMade::default()
        };
        let lines: Vec<(f64, Vec<ContourLine>)> = levels
            .iter()
            .map(|&level| {
                let lines = terrain::contour(&surface, level, boundary)
                    .iter()
                    .map(|line| terrain::simplify(line, tolerance))
                    .filter(|line| line.points.len() >= 2)
                    .collect::<Vec<_>>();
                (level, lines)
            })
            .filter(|(_, lines)| !lines.is_empty())
            .collect();
        if lines.is_empty() {
            return Err(invalid(
                "no contour elevation falls between the ground's lowest and highest heights: \
                 choose a smaller interval",
            ));
        }
        self.all_or_nothing(|doc| {
            let depth = doc.undo_depth();
            doc.contour_sketches(&lines, &mut made)?;
            doc.merge_undo(depth, "Extract Contours");
            Ok(made)
        })
    }
}

/// This crate's own part of the methods above.
pub(crate) trait PointCloudTerrainOps<K: Kernel> {
    /// The request's boundary in the design's XY plane: its polygon, or its
    /// sketch profiles seen from above (each profile's loops through its
    /// sketch's frame and its component's first placement, Z left out);
    /// None for the whole cloud. Refused in words when it cannot be one.
    fn terrain_boundary(&self, request: &TerrainRequest) -> Result<Option<Boundary>, ModelError>;

    /// The height grid of a cloud's ground (see the module), and the
    /// request's boundary.
    fn terrain_surface(
        &self,
        request: &TerrainRequest,
    ) -> Result<(Surface, u64, Option<Boundary>), ModelError>;

    fn contour_sketches(
        &mut self,
        levels: &[(f64, Vec<ContourLine>)],
        made: &mut ContoursMade,
    ) -> Result<(), ModelError>;
}

impl<K: Kernel> PointCloudTerrainOps<K> for Document<K> {
    fn terrain_boundary(&self, request: &TerrainRequest) -> Result<Option<Boundary>, ModelError> {
        let polygon = &request.boundary;
        if !polygon.is_empty() && !request.profiles.is_empty() {
            return Err(invalid(
                "give the boundary as points or as sketch profiles, not both",
            ));
        }
        if !polygon.is_empty() {
            if polygon.len() < 3 {
                return Err(invalid(format!(
                    "a boundary needs at least three points, got {}",
                    polygon.len()
                )));
            }
            if !polygon.iter().flatten().all(|c| c.is_finite()) {
                return Err(invalid("the boundary's points must be numbers"));
            }
            return Ok(Some(Boundary::polygon(polygon.clone())));
        }
        if request.profiles.is_empty() {
            return Ok(None);
        }
        // Within a twentieth of the cell: the boundary decides which cells'
        // middles are inside.
        let tolerance = (request.cell / 20.0).max(1e-3);
        let mut regions = Vec::new();
        for profile in &request.profiles {
            let entry = self
                .feature(profile.sketch)
                .filter(|e| matches!(e.def, FeatureDef::Sketch(_)))
                .ok_or_else(|| invalid("the boundary's sketch is not in the design"))?;
            let (frame, found, _) = self
                .profile_pieces(profile.sketch, &profile.region)
                .ok_or_else(|| {
                    invalid(
                        "the boundary's sketch profile is not found: its sketch no longer has \
                         that closed profile, or the sketch is suppressed or after the timeline \
                         marker",
                    )
                })?;
            let placement = self
                .component_cloud_occurrence(entry.component)
                .map(|o| self.path_transform(&o.0))
                .unwrap_or(Transform::IDENTITY);
            for region in found {
                let mut loops = Vec::new();
                for profile_loop in &region.loops {
                    let points = loop_polygon(profile_loop, tolerance).ok_or_else(|| {
                        invalid(
                            "the boundary's profile has a closed spline, which a boundary does \
                             not take: draw the boundary with lines, arcs or open splines",
                        )
                    })?;
                    let seen: Vec<[f64; 2]> = points
                        .iter()
                        .map(|p| {
                            let q = placement.apply_point(frame.point(*p));
                            [q[0], q[1]]
                        })
                        .collect();
                    loops.push(seen);
                }
                let encloses = loops
                    .first()
                    .is_some_and(|outer| outer.len() >= 3 && polygon_area(outer) > 1e-6);
                if !encloses {
                    return Err(invalid(
                        "the boundary's sketch profile encloses no area seen from above: draw \
                         the boundary on a plane that faces up",
                    ));
                }
                regions.push(loops);
            }
        }
        Ok(Some(Boundary { regions }))
    }

    fn terrain_surface(
        &self,
        request: &TerrainRequest,
    ) -> Result<(Surface, u64, Option<Boundary>), ModelError> {
        let cloud = self
            .state
            .point_clouds
            .iter()
            .find(|c| c.name == request.cloud)
            .ok_or_else(|| invalid(format!("there is no point cloud {}", request.cloud)))?;
        let boundary = self.terrain_boundary(request)?;
        let (min, max) = self.point_cloud_bounds(cloud);
        let (mut low, mut high) = ([min[0], min[1]], [max[0], max[1]]);
        if let Some(boundary) = &boundary {
            // The cells stay where the whole cloud's are (from its box's
            // lowest corner), so a boundary only chooses among them.
            let cell = request.cell;
            for k in 0..2 {
                let lo = boundary
                    .points()
                    .map(|p| p[k])
                    .fold(f64::INFINITY, f64::min);
                let hi = boundary
                    .points()
                    .map(|p| p[k])
                    .fold(f64::NEG_INFINITY, f64::max);
                if lo > low[k] && cell > 0.0 && cell.is_finite() {
                    low[k] += ((lo - low[k]) / cell).floor() * cell;
                }
                high[k] = high[k].min(hi);
            }
            if (0..2).any(|k| low[k] > high[k]) {
                return Err(invalid("the boundary does not meet the point cloud"));
            }
        }
        let grid = Grid::new(low, high, request.cell).map_err(invalid)?;
        let mut heights = Heights::new(grid);
        let transform = self.point_cloud_transform(cloud);
        let monitor = self.monitor();
        if cloud.is_stored() {
            // Only the chunks whose box meets the grid's prism, in the
            // cloud's own coordinates: the box of its corners there.
            let back = rigid_inverse(&transform);
            let mut local_low = [f64::INFINITY; 3];
            let mut local_high = [f64::NEG_INFINITY; 3];
            for corner in 0..8 {
                let p: Vec3 = [
                    if corner & 1 == 0 { low[0] } else { high[0] },
                    if corner & 2 == 0 { low[1] } else { high[1] },
                    if corner & 4 == 0 { min[2] } else { max[2] },
                ];
                let q = back.apply_point(p);
                for k in 0..3 {
                    local_low[k] = local_low[k].min(q[k]);
                    local_high[k] = local_high[k].max(q[k]);
                }
            }
            let mut reader = cloud.open_data().map_err(invalid)?;
            let chunks = usize::try_from(reader.info().chunks).unwrap_or(usize::MAX);
            let mut done = 0usize;
            reader
                .for_each_chunk(
                    Some((local_low, local_high)),
                    |_, chunk| -> Result<bool, ModelError> {
                        if let Some(monitor) = monitor {
                            monitor
                                .enter(done.min(chunks), chunks)
                                .map_err(|_| ModelError::Cancelled)?;
                        }
                        done += 1;
                        for p in &chunk.points {
                            heights.add(transform.apply_point(*p));
                        }
                        Ok(true)
                    },
                )
                .map_err(|e| {
                    e.into_stop(|io| {
                        invalid(format!(
                            "the points of point cloud {} cannot be read: {io}",
                            cloud.name
                        ))
                    })
                })?;
        } else {
            let count = cloud.points.len();
            for i in 0..count {
                if i % PROGRESS_POINTS == 0
                    && let Some(monitor) = monitor
                {
                    monitor.enter(i, count).map_err(|_| ModelError::Cancelled)?;
                }
                heights.add(transform.apply_point(cloud.local_point(i)));
            }
        }
        if heights.points() == 0 {
            return Err(invalid(
                "no point of the cloud lies inside the boundary to analyze",
            ));
        }
        Ok((heights.surface(), heights.points(), boundary))
    }

    fn contour_sketches(
        &mut self,
        levels: &[(f64, Vec<ContourLine>)],
        made: &mut ContoursMade,
    ) -> Result<(), ModelError> {
        let monitor = self.monitor().cloned();
        for (k, (level, lines)) in levels.iter().enumerate() {
            if let Some(monitor) = &monitor {
                monitor
                    .enter(k, levels.len())
                    .map_err(|_| ModelError::Cancelled)?;
            }
            let mut def = SketchDef::<ValueInput>::new(SketchPlane::Xy);
            def.frame = Some(Box::new(FrameDef {
                origin: [0.0, 0.0, *level],
                x_axis: [1.0, 0.0, 0.0],
                y_axis: [0.0, 1.0, 0.0],
            }));
            let name = format!("Contour {} mm", elevation_text(*level));
            let sketch = self
                .add_feature_to(
                    &FeatureDef::Sketch(def),
                    Some(&name),
                    Some(ComponentUid::ROOT),
                )?
                .uid;
            let (segments, _) = self.edit_sketch(sketch, "Extract Contours", |edit| {
                Ok(insert_lines(edit, lines))
            })?;
            made.lines += lines.len();
            made.segments += segments;
            made.sketches.push((sketch, *level));
        }
        Ok(())
    }
}

/// The lines put into the sketch as line segments sharing their end
/// points (a closed line's last joins its first); the segments added.
fn insert_lines(edit: &mut SketchEdit<'_>, lines: &[ContourLine]) -> usize {
    let mut segments = 0;
    for line in lines {
        let ids: Vec<EntityUid> = line.points.iter().map(|p| edit.add_point(*p)).collect();
        let mut pairs: Vec<(EntityUid, EntityUid)> = ids.windows(2).map(|w| (w[0], w[1])).collect();
        if line.closed && ids.len() >= 3 {
            pairs.push((ids[ids.len() - 1], ids[0]));
        }
        for (start, end) in pairs {
            let id = edit.id();
            edit.push(Entity::new(
                id,
                EntityKind::Line {
                    start,
                    end,
                    centerline: false,
                },
            ));
            segments += 1;
        }
    }
    segments
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::point_cloud_files::CloudFile;
    use crate::test_support::PointDataFolder;
    use crate::testing::MockKernel;
    use crate::{CloudInsert, CloudSource};

    /// A survey of known heights: ground at 0 mm over 10 m by 10 m, a
    /// mound 2 m by 2 m and 1 m high, a pit 1 m by 1 m and 0.5 m deep, and
    /// a stockpile 0.5 m by 0.5 m and 2 m high, points every 100 mm, as
    /// coloured binary PLY. The stockpile's points come at places in the
    /// file that a display sample of every 128th point misses.
    fn survey_ply() -> (Vec<u8>, usize) {
        let mut rows = Vec::new();
        for iy in 0..100 {
            for ix in 0..100 {
                let (x, y) = (f64::from(ix) * 100.0, f64::from(iy) * 100.0);
                let inside = |lo: f64, hi: f64| x >= lo && x < hi && y >= lo && y < hi;
                let z = if inside(4000.0, 6000.0) {
                    1000.0
                } else if inside(1000.0, 2000.0) {
                    -500.0
                } else if inside(7000.0, 7500.0) {
                    2000.0
                } else {
                    0.0
                };
                rows.push([x, y, z]);
            }
        }
        let mut bytes = format!(
            "ply\nformat binary_little_endian 1.0\nelement vertex {}\nproperty double x\nproperty double y\nproperty double z\nproperty uchar red\nproperty uchar green\nproperty uchar blue\nend_header\n",
            rows.len()
        )
        .into_bytes();
        for p in &rows {
            for c in p {
                bytes.extend_from_slice(&c.to_le_bytes());
            }
            bytes.extend_from_slice(&[10, 200, 30]);
        }
        (bytes, rows.len())
    }

    /// The survey inserted with All Points: its points are kept in `_folder`,
    /// the test's own.
    fn surveyed(_folder: &PointDataFolder, display_points: usize) -> Document<MockKernel> {
        let mut doc = Document::new(MockKernel::default());
        let (bytes, count) = survey_ply();
        let (name, _) = doc
            .insert_point_cloud(
                CloudSource {
                    file: CloudFile::Bytes(bytes),
                    file_name: "survey.ply".to_owned(),
                },
                CloudInsert {
                    name: Some("Survey".to_owned()),
                    all_points: true,
                    display_points,
                    ..CloudInsert::default()
                },
            )
            .unwrap();
        assert_eq!(name, "Survey");
        let cloud = &doc.point_clouds()[0];
        assert!(cloud.is_stored());
        assert_eq!(cloud.count(), count);
        assert!(cloud.is_colored());
        doc
    }

    fn request(cell: f64, boundary: Vec<[f64; 2]>) -> TerrainRequest {
        TerrainRequest {
            cloud: "Survey".to_owned(),
            cell,
            boundary,
            profiles: Vec::new(),
        }
    }

    /// The reference volumes of the survey within a micrometre per cubic
    /// metre: cells of 500 mm meet the features' edges, so each cell's mean
    /// is its feature's height and the volumes are exact.
    #[test]
    fn terrain_volume_of_a_survey_with_known_volumes() {
        let folder = PointDataFolder::new("terrain-volume");
        let doc = surveyed(&folder, 100);
        // The display sample misses the stockpile: none of its points is
        // higher than 1.5 m.
        let shown = doc.point_clouds()[0].working().unwrap();
        assert!(shown.points.len() <= 100);
        assert!(
            (0..shown.points.len()).all(|i| shown.local_point(i)[2] < 1500.0),
            "the display sample shows the stockpile"
        );
        let volume = doc
            .terrain_volume(&request(500.0, Vec::new()), 0.0)
            .unwrap();
        let m3 = 1e9;
        // Mound 4 m³ and stockpile 0.5 m³ above, pit 0.5 m³ below.
        assert!((volume.above - 4.5 * m3).abs() < 1e-6 * m3, "{volume:?}");
        assert!((volume.below - 0.5 * m3).abs() < 1e-6 * m3, "{volume:?}");
        assert!((volume.area - 100.0e6).abs() < 1e-3, "{volume:?}");
        assert_eq!(volume.points, 10_000);
        assert_eq!((volume.empty, volume.filled), (0, 0));
        assert!((volume.high - 2000.0).abs() < 1e-9);
        // A datum of 500 mm inside a boundary round the mound only.
        let mound = vec![
            [3900.0, 3900.0],
            [6100.0, 3900.0],
            [6100.0, 6100.0],
            [3900.0, 6100.0],
        ];
        let volume = doc.terrain_volume(&request(500.0, mound), 500.0).unwrap();
        assert!((volume.above - 2.0 * m3).abs() < 1e-6 * m3, "{volume:?}");
        assert!(volume.below.abs() < 1e-6 * m3, "{volume:?}");
        assert!((volume.area - 4.0e6).abs() < 1e-3, "{volume:?}");
        // Refused in words.
        let error = doc
            .terrain_volume(&request(0.0, Vec::new()), 0.0)
            .unwrap_err();
        assert!(error.to_string().contains("greater than zero"), "{error}");
        let far = vec![[1e7, 1e7], [1.1e7, 1e7], [1.1e7, 1.1e7]];
        assert!(doc.terrain_volume(&request(500.0, far), 0.0).is_err());
    }

    #[test]
    fn contours_of_a_survey_are_editable_sketches_at_the_interval() {
        let folder = PointDataFolder::new("terrain-contours");
        let mut doc = surveyed(&folder, 100);
        let depth = doc.undo_depth();
        let made = doc
            .extract_contours(&ContourRequest {
                terrain: request(500.0, Vec::new()),
                interval: 500.0,
                base: 0.0,
                tolerance: None,
            })
            .unwrap();
        // One undo step for all.
        assert_eq!(doc.undo_depth(), depth + 1);
        let levels: Vec<f64> = made.sketches.iter().map(|(_, level)| *level).collect();
        assert_eq!(levels, vec![0.0, 500.0, 1000.0, 1500.0]);
        assert!((made.low + 500.0).abs() < 1e-9 && (made.high - 2000.0).abs() < 1e-9);
        // The 1.5 m contour is the stockpile's alone, which the display
        // sample does not show: a closed line round it, in a sketch on a
        // horizontal plane 1.5 m up.
        let (uid, _) = made.sketches[3];
        let entry = doc.state().entry(uid).unwrap();
        assert_eq!(entry.name, "Contour 1500 mm");
        let FeatureDef::Sketch(def) = &entry.def else {
            panic!("not a sketch");
        };
        assert_eq!(def.frame.as_ref().unwrap().origin, [0.0, 0.0, 1500.0]);
        let points: Vec<[f64; 2]> = def
            .entities
            .iter()
            .filter_map(|e| match e.kind {
                EntityKind::Point { at } => Some(at),
                _ => None,
            })
            .collect();
        let lines = def
            .entities
            .iter()
            .filter(|e| matches!(e.kind, EntityKind::Line { .. }))
            .count();
        assert!(points.len() >= 3);
        assert_eq!(
            lines,
            points.len(),
            "a closed line: as many segments as points"
        );
        assert!(
            points
                .iter()
                .all(|p| p.iter().all(|c| (6750.0..=7750.0).contains(c))),
            "{points:?}"
        );
        // Undone as one step.
        doc.undo();
        assert_eq!(doc.undo_depth(), depth);
        assert!(doc.state().entry(uid).is_none());
        // No elevation of the interval between the lowest and highest
        // heights (-2.5 m and 2.5 m are beyond them): none made.
        let error = doc
            .extract_contours(&ContourRequest {
                terrain: request(500.0, Vec::new()),
                interval: 5000.0,
                base: 2500.0,
                tolerance: None,
            })
            .unwrap_err();
        assert!(error.to_string().contains("smaller interval"), "{error}");
        assert_eq!(doc.undo_depth(), depth);
    }

    /// Cancelled when the first contour's sketch is made: it goes, though
    /// the monitor is cancelled, and Redo offers the user's step
    /// (mitcad#6778).
    #[test]
    fn contours_that_are_cancelled_leave_redo() {
        let folder = PointDataFolder::new("terrain-cancelled");
        let mut doc = surveyed(&folder, 100);
        crate::test_support::undo_a_step(&mut doc);
        let error = crate::test_support::fails_and_leaves_redo(&mut doc, |doc| {
            let monitor = std::sync::Arc::new(crate::RecomputeMonitor::new());
            monitor.cancel_after(1);
            doc.set_monitor(Some(monitor));
            doc.extract_contours(&ContourRequest {
                terrain: request(500.0, Vec::new()),
                interval: 500.0,
                base: 0.0,
                tolerance: None,
            })
        });
        assert_eq!(error, ModelError::Cancelled.to_string());
    }

    #[test]
    fn elevations_name_their_sketches() {
        assert_eq!(elevation_text(1500.0), "1500");
        assert_eq!(elevation_text(-12.5), "-12.5");
        assert_eq!(elevation_text(-0.0001), "0");
    }
}
