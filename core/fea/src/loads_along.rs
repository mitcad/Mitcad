// SPDX-License-Identifier: MIT
//! Two loads of a body that turns or flies (mitcad#6074).
//!
//! - **Along lines** ([`LoadLine`]): what the air does to a blade or a
//!   wing, known strip by strip along its length: each strip's force, the
//!   place it acts at and its moment. Every strip's part of the faces gets
//!   a traction that is uniform for the force and linear about the part's
//!   centroid for the moment, as a remote load's faces do, so that force
//!   and moment are kept exactly on any mesh. The part is found among the
//!   faces' integration points, not among whole triangles: the strips need
//!   not follow the mesh. Strips finer than the mesh are taken together
//!   with their neighbors, their forces and moments added.
//! - **Rotation**: the centrifugal force of a body turning steadily, a
//!   body force `ρ ω² r` away from the axis, seen from the body.

use mitcad_vec3::{self as v3, Vec3};

use crate::element;
use crate::error::FeaError;
use crate::mesh::Mesh;
use crate::setup::Axis;

/// What acts along one blade or half-wing.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadLine {
    /// Where the strips' distances are measured from.
    pub origin: Vec3,
    /// The way the line goes (any length but zero).
    pub direction: Vec3,
    /// The axis the line turns about, through the origin (any length but
    /// zero): the strips are then rings about it, their distances radii.
    /// Without it they are slabs across the direction.
    pub about: Option<Vec3>,
    /// By rising distance, without gaps.
    pub strips: Vec<LineStrip>,
}

/// A strip of a [`LoadLine`] and what acts on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineStrip {
    /// Its near and far distance.
    pub from: f64,
    /// See [`Self::from`].
    pub to: f64,
    /// Where the force acts.
    pub point: Vec3,
    /// The force.
    pub force: Vec3,
    /// The moment about the point.
    pub moment: Vec3,
}

/// The lines of a [`crate::LoadKind::Along`] on the faces that carry them: a
/// propeller's blades, or the halves of one wing.
#[derive(Clone, Debug, PartialEq)]
pub struct AlongPart {
    /// Face tags.
    pub faces: Vec<u32>,
    /// The blades or half-wings. Each place of the faces belongs to one of
    /// them: about an axis to the line that goes most nearly toward it, else
    /// to the line with the nearest strip.
    pub lines: Vec<LoadLine>,
}

/// A strip's part of the faces needs this many integration points (two
/// quadratic triangles' worth); one with fewer is taken together with its
/// neighbor.
const LEAST_POINTS: usize = 12;

/// The least determinant of a part's area tensor against the cube of its
/// mean: below it the part is a sliver that would carry a moment only by
/// a traction far beyond the load's own.
const LEAST_SPREAD: f64 = 1e-6;

/// The integration points of a strip: their count and area moments about
/// the line's origin, and the strip's force and moment about it.
#[derive(Clone, Copy, Default)]
struct Part {
    points: usize,
    area: f64,
    first: Vec3,
    second: [[f64; 3]; 3],
    force: Vec3,
    moment: Vec3,
}

impl Part {
    fn of(strip: &LineStrip, origin: Vec3) -> Self {
        Self {
            force: strip.force,
            moment: v3::add(
                strip.moment,
                v3::cross(v3::sub(strip.point, origin), strip.force),
            ),
            ..Self::default()
        }
    }

    fn take(&mut self, place: Vec3, area: f64) {
        self.points += 1;
        self.area += area;
        self.first = v3::add_scaled(self.first, place, area);
        for (row, x) in self.second.iter_mut().zip(place) {
            *row = v3::add_scaled(*row, place, x * area);
        }
    }

    fn join(&mut self, other: &Self) {
        self.points += other.points;
        self.area += other.area;
        self.first = v3::add(self.first, other.first);
        for (row, more) in self.second.iter_mut().zip(other.second) {
            *row = v3::add(*row, more);
        }
        self.force = v3::add(self.force, other.force);
        self.moment = v3::add(self.moment, other.moment);
    }

    /// The part's traction; `None` when it has too few points or too
    /// little spread to carry it.
    fn traction(&self) -> Option<Traction> {
        if self.points < LEAST_POINTS || self.area <= 0.0 {
            return None;
        }
        let centroid = v3::scale(self.first, 1.0 / self.area);
        let mut spread = self.second;
        for (row, c) in spread.iter_mut().zip(centroid) {
            *row = v3::add_scaled(*row, centroid, -c * self.area);
        }
        let trace = spread[0][0] + spread[1][1] + spread[2][2];
        let mut inertia = [[0.0; 3]; 3];
        for (i, row) in inertia.iter_mut().enumerate() {
            for (j, value) in row.iter_mut().enumerate() {
                *value = if i == j { trace } else { 0.0 } - spread[i][j];
            }
        }
        let (inverse, det) = element::inverse3(inertia)?;
        // The tensor's own trace is twice the spread's.
        if det <= LEAST_SPREAD * (2.0 * trace / 3.0).powi(3) {
            return None;
        }
        let moment = v3::sub(self.moment, v3::cross(centroid, self.force));
        Some(Traction {
            centroid,
            uniform: v3::scale(self.force, 1.0 / self.area),
            turning: inverse.map(|row| v3::dot(row, moment)),
        })
    }
}

/// `uniform + turning × (x − centroid)`, places from the line's origin.
#[derive(Clone, Copy)]
struct Traction {
    centroid: Vec3,
    uniform: Vec3,
    turning: Vec3,
}

/// A line ready to find the strips of points.
struct Line<'a> {
    origin: Vec3,
    direction: Vec3,
    about: Option<Vec3>,
    strips: &'a [LineStrip],
}

impl<'a> Line<'a> {
    fn of(name: &str, line: &'a LoadLine) -> Result<Self, FeaError> {
        let setup = |text: String| Err(FeaError::Setup(text));
        let Some(direction) = v3::unit(line.direction) else {
            return setup(format!("load {name}: a line of it has no direction"));
        };
        let about = match line.about.map(v3::unit) {
            Some(None) => {
                return setup(format!("the axis of load {name} has no direction"));
            }
            about => about.flatten(),
        };
        let finite = |v: Vec3| v.iter().all(|x| x.is_finite());
        let rising = line
            .strips
            .iter()
            .all(|s| s.from < s.to && finite(s.point) && finite(s.force) && finite(s.moment))
            && line
                .strips
                .windows(2)
                .all(|pair| (pair[0].to - pair[1].from).abs() <= 1e-9 * pair[1].to.abs());
        if line.strips.is_empty() || !rising {
            return setup(format!(
                "load {name}: the strips of a line must follow one another"
            ));
        }
        Ok(Self {
            origin: line.origin,
            direction,
            about,
            strips: &line.strips,
        })
    }

    /// The place from the line's origin, square to the axis when it turns
    /// about one.
    fn across(&self, place: Vec3) -> Vec3 {
        let from = v3::sub(place, self.origin);
        match self.about {
            Some(axis) => v3::add_scaled(from, axis, -v3::dot(from, axis)),
            None => from,
        }
    }

    /// The strip at a place; `None` before the first. Beyond the last it
    /// is the last: a mesh's tip may lie a little outside it.
    fn strip(&self, place: Vec3) -> Option<usize> {
        let across = self.across(place);
        let distance = match self.about {
            Some(_) => v3::norm(across),
            None => v3::dot(across, self.direction),
        };
        if distance < self.strips[0].from {
            return None;
        }
        let beyond = self.strips.partition_point(|s| s.to <= distance);
        Some(beyond.min(self.strips.len() - 1))
    }
}

/// The line a place of the faces belongs to: about an axis the one that goes
/// most nearly toward it, else the one with the nearest strip.
fn nearest(lines: &[Line<'_>], place: Vec3) -> usize {
    let mut best = (0, f64::NEG_INFINITY);
    for (index, line) in lines.iter().enumerate() {
        let toward = match line.about {
            Some(_) => v3::dot(line.across(place), line.direction),
            None => -line
                .strips
                .iter()
                .map(|strip| v3::distance(strip.point, place))
                .fold(f64::INFINITY, f64::min),
        };
        if toward > best.1 {
            best = (index, toward);
        }
    }
    best.0
}

/// Adds the load along `lines` on the faces tagged `tags` to the nodal
/// `forces`. A line none of whose strips has a face (another blade than
/// the one analysed) carries nothing.
pub(crate) fn along(
    mesh: &Mesh,
    name: &str,
    tags: &[u32],
    lines: &[LoadLine],
    forces: &mut [Vec3],
) -> Result<(), FeaError> {
    let lines: Vec<Line> = lines
        .iter()
        .map(|line| Line::of(name, line))
        .collect::<Result<_, _>>()?;
    if lines.is_empty() {
        return Err(FeaError::Setup(format!("load {name} has nothing to apply")));
    }
    let mut parts: Vec<Vec<Part>> = lines
        .iter()
        .map(|line| {
            line.strips
                .iter()
                .map(|strip| Part::of(strip, line.origin))
                .collect()
        })
        .collect();
    let strip_at = |place: Vec3| {
        let line = nearest(&lines, place);
        lines[line].strip(place).map(|strip| (line, strip))
    };
    for face in mesh.faces_tagged(tags) {
        let x = mesh.face_nodes(face).map(|node| mesh.nodes[node]);
        for point in element::surface_points(&x) {
            if let Some((line, strip)) = strip_at(point.point) {
                let place = v3::sub(point.point, lines[line].origin);
                parts[line][strip].take(place, point.area);
            }
        }
    }
    let bare = |strips: &[Part]| strips.iter().all(|part| part.points == 0);
    if parts.iter().all(|strips| bare(strips)) {
        return Err(FeaError::Setup(format!(
            "load {name}: none of its strips has a face"
        )));
    }
    let mut tractions: Vec<Vec<Traction>> = Vec::with_capacity(lines.len());
    for strips in &parts {
        // Never looked up: no point lies in it.
        if bare(strips) {
            tractions.push(Vec::new());
            continue;
        }
        let joined = joined(strips).ok_or_else(|| {
            FeaError::Setup(format!(
                "load {name}: the mesh has too few triangles where it acts"
            ))
        })?;
        tractions.push(joined);
    }
    for face in mesh.faces_tagged(tags) {
        let nodes = mesh.face_nodes(face);
        let x = nodes.map(|node| mesh.nodes[node]);
        for point in element::surface_points(&x) {
            let Some((line, strip)) = strip_at(point.point) else {
                continue;
            };
            let t = &tractions[line][strip];
            let arm = v3::sub(v3::sub(point.point, lines[line].origin), t.centroid);
            let traction = v3::add(t.uniform, v3::cross(t.turning, arm));
            for (node, n) in nodes.iter().zip(point.shape) {
                forces[*node] = v3::add_scaled(forces[*node], traction, n * point.area);
            }
        }
    }
    Ok(())
}

/// Each strip's traction, neighbors taken together until every part can
/// carry its load; `None` when the whole line cannot.
fn joined(strips: &[Part]) -> Option<Vec<Traction>> {
    // The parts, each with the count of its strips.
    let mut groups: Vec<(Part, usize)> = Vec::new();
    let mut open: Option<(Part, usize)> = None;
    for strip in strips {
        let (part, count) = match open.take() {
            Some((mut part, count)) => {
                part.join(strip);
                (part, count + 1)
            }
            None => (*strip, 1),
        };
        if part.traction().is_some() {
            groups.push((part, count));
        } else {
            open = Some((part, count));
        }
    }
    // What is left at the far end goes with the last part.
    if let Some((rest, count)) = open {
        let (part, strips) = groups.last_mut()?;
        part.join(&rest);
        *strips += count;
    }
    let mut out = Vec::with_capacity(strips.len());
    for (part, count) in &groups {
        let traction = part.traction()?;
        out.extend(std::iter::repeat_n(traction, *count));
    }
    Some(out)
}

/// Adds the centrifugal force of every body turning about `axis` at
/// `speed` (radians per unit of time) to the nodal `forces`.
pub(crate) fn rotation(
    mesh: &Mesh,
    name: &str,
    axis: &Axis,
    speed: f64,
    density: &dyn Fn(usize) -> Result<f64, FeaError>,
    forces: &mut [Vec3],
) -> Result<(), FeaError> {
    let direction = v3::unit(axis.direction)
        .ok_or_else(|| FeaError::Setup(format!("the axis of load {name} has no direction")))?;
    if !speed.is_finite() {
        return Err(FeaError::Setup(format!(
            "load {name}: the rotation speed must be a number"
        )));
    }
    for (index, tet) in mesh.elements.iter().enumerate() {
        let rho = density(tet.body)?;
        let points = mesh.element_points(index);
        let pull = |place: Vec3| {
            let from = v3::sub(place, axis.origin);
            let radial = v3::add_scaled(from, direction, -v3::dot(from, direction));
            v3::scale(radial, rho * speed * speed)
        };
        let element_forces = crate::dynamics::varying_body_force(&points, pull)
            .ok_or_else(|| FeaError::InvalidMesh(format!("element {index} is flat")))?;
        for (node, force) in tet.nodes.iter().zip(element_forces) {
            forces[*node] = v3::add(forces[*node], force);
        }
    }
    Ok(())
}
