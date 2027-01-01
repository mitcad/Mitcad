// SPDX-License-Identifier: MIT
//! Where a study's supports, loads and contacts are drawn in the view
//! (mitcad#1335 section 14, mitcad#3881): the glyphs of the Simulate workspace.
//!
//! From each study body's surface triangulation in the design's
//! coordinates (its faces' names per face) this finds the places every
//! support, load and contact names: the triangles of its faces, the
//! segments of its edges (the triangulation's sides between the edge's
//! two faces) and the points of its vertices. On them it puts what the
//! view draws: a support's symbols at places spread over its faces
//! (`glyph_places.rs`) with the surface's outward normal, a load's arrows (a force along its direction, a
//! pressure along the faces' normals pushing in, a moment as a double
//! arrow along its axis, gravity at each body's middle), each arrow's
//! length scaled to its load's value among the study's loads of the same
//! kind; a pressure's faces are hatched and a contact's two sides tinted,
//! each side in its own colour, by the view. Plain data, no kernel: the
//! document gives the triangulations (`document/simulation_glyphs.rs`).

use std::borrow::Borrow;

use mitcad_vec3::{self as v3, Vec3};

use mitcad_fea::LineStrip;

use super::aircraft_load::AppliedAircraft;
use super::glyph_places::{self, Placing};
use super::{Entities, LoadSpec, SimulationStudy, StudyLoad, StudySupport, SupportSpec};
use crate::topo::FaceName;

/// The most arrows along a half of a wing.
const ALONG_SPAN: f64 = 12.0;

/// A study body's surface for the glyphs, in the design's coordinates.
#[derive(Clone, Debug, Default)]
pub struct GlyphBody {
    pub points: Vec<Vec3>,
    /// Counter-clockwise seen from outside.
    pub triangles: Vec<[u32; 3]>,
    /// The face (index into `face_names`) of each triangle.
    pub faces: Vec<u32>,
    /// The names of each face.
    pub face_names: Vec<Vec<FaceName>>,
    /// The points of the vertices the study names, by name.
    pub vertices: Vec<(String, Vec3)>,
}

/// An arrow: its tip `at` (on the body), pointing along `direction` (a
/// unit vector), `length` mm long; a moment's has two heads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlyphArrow {
    pub at: Vec3,
    pub direction: Vec3,
    pub length: f64,
    pub double: bool,
}

/// A support's symbol: on the body at `at`, `normal` pointing out of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlyphAnchor {
    pub at: Vec3,
    pub normal: Vec3,
}

/// What a glyph stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlyphKind {
    Support,
    Load,
    /// One side of a contact (0 or 1).
    Contact(usize),
    /// A body the study models as a beam (its member's line) or a shell
    /// (its mid-surface's outline), mitcad#4809.
    Member,
}

impl GlyphKind {
    /// `support`, `load`, `contact` or `member`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Support => "support",
            Self::Load => "load",
            Self::Contact(_) => "contact",
            Self::Member => "member",
        }
    }
}

/// The glyph of a body the study models as a beam or a shell
/// (mitcad#4809): a beam's member line, a shell's mid-surface outline (its
/// quadrilaterals' sides that only one of them has), named by the body,
/// typed `beam` or `shell`. None when the body is no beam or shell as the
/// study takes it.
pub fn member_glyph(
    name: &str,
    body: &super::mesher::AnalysisBody,
    kind: super::structural::Idealisation,
    sheet: Option<&super::structural::SheetMidSurface>,
) -> Option<Glyph> {
    use super::structural::{Idealisation, beam_shape, shell_shape, shell_thickness};
    let (type_name, segments) = match kind {
        Idealisation::Beam { .. } => {
            let shape = beam_shape(&body.surface.triangulation).ok()?;
            ("beam", vec![[shape.start(), shape.end()]])
        }
        Idealisation::Shell { thickness } => {
            let thickness = shell_thickness(thickness, sheet).ok()?;
            let shape = shell_shape(body, thickness, f64::INFINITY, sheet).ok()?;
            let mut count: std::collections::HashMap<(usize, usize), usize> =
                std::collections::HashMap::new();
            for q in &shape.quads {
                for k in 0..4 {
                    let (a, b) = (q[k], q[(k + 1) % 4]);
                    *count.entry((a.min(b), a.max(b))).or_insert(0) += 1;
                }
            }
            let mut sides: Vec<(usize, usize)> = count
                .into_iter()
                .filter(|(_, n)| *n == 1)
                .map(|(side, _)| side)
                .collect();
            sides.sort_unstable();
            let segments = sides
                .into_iter()
                .map(|(a, b)| [shape.points[a], shape.points[b]])
                .collect();
            ("shell", segments)
        }
    };
    Some(Glyph {
        kind: GlyphKind::Member,
        name: name.to_owned(),
        type_name: type_name.to_owned(),
        triangles: Vec::new(),
        segments,
        points: Vec::new(),
        anchors: Vec::new(),
        arrows: Vec::new(),
        hatched: false,
    })
}

/// One support, load or contact side drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Glyph {
    pub kind: GlyphKind,
    pub name: String,
    /// The support's, load's or contact's type as the file names it
    /// (`fixed`, `pressure`, `bonded`, ...).
    pub type_name: String,
    /// Its faces' triangles (a pressure hatched, a contact's side tinted).
    pub triangles: Vec<[Vec3; 3]>,
    /// Its edges' segments.
    pub segments: Vec<[Vec3; 2]>,
    /// Its vertices' points.
    pub points: Vec<Vec3>,
    pub anchors: Vec<GlyphAnchor>,
    pub arrows: Vec<GlyphArrow>,
    /// Whether the view hatches its triangles: a pressure's faces, and the
    /// area a force or a pressure acts on (mitcad#6151).
    pub hatched: bool,
}

/// At most this many symbols or arrows per face of a support or load, and
/// per body on its edges and on its vertices.
pub const SAMPLES: usize = 12;

/// The longest arrow, as a share of the bodies' box diagonal.
const ARROW_SHARE: f64 = 0.12;

/// The shortest arrow, as a share of the longest of its kind.
const SHORTEST: f64 = 0.35;

/// The places that `at` names on `body`.
fn places(body: &GlyphBody, at: &Entities) -> (Vec<usize>, Vec<[Vec3; 2]>, Vec<Vec3>) {
    // Told once per face, not per triangle (mitcad#8221).
    let named = |texts: &[String]| -> Vec<bool> {
        body.face_names
            .iter()
            .map(|names| names.iter().any(|n| texts.contains(&n.to_string())))
            .collect()
    };
    let is_on = |faces: &[bool], face: u32| faces.get(face as usize).copied().unwrap_or(false);
    let face_texts: Vec<String> = at.faces.iter().map(ToString::to_string).collect();
    let on = named(&face_texts);
    let triangles: Vec<usize> = (0..body.triangles.len())
        .filter(|&t| is_on(&on, body.faces[t]))
        .collect();
    let mut segments = Vec::new();
    for edge in &at.edges {
        let [a, b] = edge.faces();
        let (a, b) = (named(&[a.to_string()]), named(&[b.to_string()]));
        segments.extend(segments_between(body, |f| is_on(&a, f), |f| is_on(&b, f)));
    }
    let vertex_texts: Vec<String> = at.vertices.iter().map(ToString::to_string).collect();
    let points = body
        .vertices
        .iter()
        .filter(|(name, _)| vertex_texts.contains(name))
        .map(|(_, p)| *p)
        .collect();
    (triangles, segments, points)
}

/// The sides of the triangulation with a triangle of a face `a` names on
/// one side and one of a face `b` names on the other.
fn segments_between(
    body: &GlyphBody,
    a: impl Fn(u32) -> bool,
    b: impl Fn(u32) -> bool,
) -> Vec<[Vec3; 2]> {
    use std::collections::HashMap;
    let mut sides: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
    for (t, triangle) in body.triangles.iter().enumerate() {
        for k in 0..3 {
            let (p, q) = (triangle[k], triangle[(k + 1) % 3]);
            sides
                .entry((p.min(q), p.max(q)))
                .or_default()
                .push(body.faces[t]);
        }
    }
    let mut out: Vec<[Vec3; 2]> = sides
        .into_iter()
        .filter(|(_, faces)| {
            faces.len() == 2
                && faces[0] != faces[1]
                && ((a(faces[0]) && b(faces[1])) || (a(faces[1]) && b(faces[0])))
        })
        .map(|((p, q), _)| [body.points[p as usize], body.points[q as usize]])
        .collect();
    out.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
    out
}

fn corners(body: &GlyphBody, t: usize) -> [Vec3; 3] {
    body.triangles[t].map(|v| body.points[v as usize])
}

fn middle(points: &[Vec3]) -> Option<Vec3> {
    if points.is_empty() {
        return None;
    }
    let sum = points.iter().fold([0.0; 3], |s, p| v3::add(s, *p));
    Some(v3::scale(sum, 1.0 / points.len() as f64))
}

/// The box around a body's points: its lowest and its highest corner.
fn body_box(body: &GlyphBody) -> Option<[Vec3; 2]> {
    let first = *body.points.first()?;
    let (mut low, mut high) = (first, first);
    for p in &body.points {
        for k in 0..3 {
            low[k] = low[k].min(p[k]);
            high[k] = high[k].max(p[k]);
        }
    }
    Some([low, high])
}

/// The middle of a body's points (its box's centre).
fn body_middle(body: &GlyphBody) -> Option<Vec3> {
    body_box(body).map(|[low, high]| v3::scale(v3::add(low, high), 0.5))
}

/// The places on what a support or load names, each with the outward normal
/// there: on its faces as `placing` spreads them, its edges' segments'
/// middles and its vertices, the normal of an edge's or a vertex's place
/// pointing away from the body's middle.
fn samples(
    body: &GlyphBody,
    triangles: &[usize],
    segments: &[[Vec3; 2]],
    points: &[Vec3],
    placing: Placing,
) -> Vec<GlyphAnchor> {
    let [low, high] = body_box(body).unwrap_or_default();
    let centre = v3::scale(v3::add(low, high), 0.5);
    let away = |p: Vec3| v3::unit(v3::sub(p, centre)).unwrap_or([0.0, 0.0, 1.0]);
    let mut out = glyph_places::places(body, triangles, v3::distance(low, high), placing);
    let stride = segments.len().div_ceil(SAMPLES).max(1);
    for [a, b] in segments.iter().step_by(stride) {
        let at = v3::scale(v3::add(*a, *b), 0.5);
        out.push(GlyphAnchor {
            at,
            normal: away(at),
        });
    }
    for &at in points.iter().take(SAMPLES) {
        out.push(GlyphAnchor {
            at,
            normal: away(at),
        });
    }
    out
}

fn support_type(spec: &SupportSpec) -> &'static str {
    match spec {
        SupportSpec::Fixed => "fixed",
        SupportSpec::Displacement { .. } => "displacement",
        SupportSpec::Frictionless => "frictionless",
        SupportSpec::Pin { .. } => "pin",
        SupportSpec::Elastic { .. } => "elastic",
    }
}

fn load_type(spec: &LoadSpec) -> &'static str {
    match spec {
        LoadSpec::Force { .. } => "force",
        LoadSpec::Pressure { .. } => "pressure",
        LoadSpec::Moment { .. } => "moment",
        LoadSpec::Gravity { .. } => "gravity",
        LoadSpec::Remote { .. } => "remote",
        LoadSpec::Bearing { .. } => "bearing",
        LoadSpec::Rotation { .. } => "rotation",
        LoadSpec::Propeller { .. } => "propeller",
        LoadSpec::Aircraft { .. } => "aircraft",
        LoadSpec::PointMass { .. } => "point_mass",
    }
}

/// The families whose arrows are scaled against each other.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Family {
    Force,
    Pressure,
    Moment,
    Gravity,
    Rotation,
}

/// A load's family and its value's size in it.
fn load_size(spec: &LoadSpec) -> (Family, f64) {
    match spec {
        LoadSpec::Force { force } | LoadSpec::Bearing { force, .. } => {
            (Family::Force, v3::norm(*force))
        }
        LoadSpec::Remote { force, moment, .. } => {
            let f = v3::norm(*force);
            if f > 0.0 {
                (Family::Force, f)
            } else {
                (Family::Moment, v3::norm(*moment))
            }
        }
        LoadSpec::Pressure { pressure, .. } => (Family::Pressure, pressure.abs()),
        LoadSpec::Moment { moment, .. } => (Family::Moment, moment.abs()),
        LoadSpec::Gravity { acceleration } => (Family::Gravity, v3::norm(*acceleration)),
        // mitcad#6074.
        LoadSpec::Rotation { speed, .. } => (Family::Rotation, speed.abs()),
        LoadSpec::Propeller { applied, .. } => (
            Family::Force,
            applied.as_ref().map_or(0.0, |a| v3::norm(a.force())),
        ),
        LoadSpec::Aircraft { applied, .. } => (
            Family::Force,
            applied.as_ref().map_or(0.0, |a| v3::norm(a.air.force)),
        ),
        // Its weight (`glyph_size` knows gravity).
        LoadSpec::PointMass { .. } => (Family::Force, 0.0),
    }
}

/// Up to [`SAMPLES`] places on a load's area, each with the outward normal
/// of the face it lies on: that of the first of the faces' `triangles` it
/// covers a part of, none on a body it does not touch (mitcad#6151).
fn area_anchors(
    area: &mitcad_fea::LoadArea,
    body: &GlyphBody,
    triangles: &[usize],
) -> Vec<GlyphAnchor> {
    let Some(normal) = triangles
        .iter()
        .map(|&t| corners(body, t))
        .find(|triangle| area.covers(triangle) > 0.0)
        .and_then(|[a, b, c]| v3::unit(v3::cross(v3::sub(b, a), v3::sub(c, a))))
    else {
        return Vec::new();
    };
    let places = area.places(area.area().sqrt() / 3.0);
    let stride = places.len().div_ceil(SAMPLES).max(1);
    places
        .into_iter()
        .step_by(stride)
        .map(|at| GlyphAnchor { at, normal })
        .collect()
}

/// A load's arrow length: the longest of its family `longest` mm, the
/// others by their value, none shorter than [`SHORTEST`] of it.
fn arrow_length(size: f64, largest: f64, longest: f64) -> f64 {
    if largest <= 0.0 || !largest.is_finite() {
        return longest;
    }
    longest * (size / largest).clamp(SHORTEST, 1.0)
}

fn axis_direction(direction: [f64; 3], sign: f64) -> Vec3 {
    v3::scale(v3::unit(direction).unwrap_or([0.0, 0.0, 1.0]), sign)
}

/// The arrows of a load on one body.
fn load_arrows(
    load: &StudyLoad,
    body: &GlyphBody,
    anchors: &[GlyphAnchor],
    named: &[Vec3],
    length: f64,
) -> Vec<GlyphArrow> {
    let arrow = |at: Vec3, direction: Vec3, double: bool| GlyphArrow {
        at,
        direction,
        length,
        double,
    };
    match &load.kind {
        LoadSpec::Force { force } | LoadSpec::Bearing { force, .. } => {
            let Some(direction) = v3::unit(*force) else {
                return Vec::new();
            };
            anchors
                .iter()
                .map(|a| arrow(a.at, direction, false))
                .collect()
        }
        LoadSpec::Pressure { pressure, liquid } => {
            // A liquid's grow with the depth (mitcad#6151).
            if let Some(liquid) = liquid.as_ref().and_then(|l| l.applied) {
                return liquid_arrows(&liquid, *pressure, anchors, length);
            }
            // Positive pushes in: against the outward normal.
            let sign = if *pressure >= 0.0 { -1.0 } else { 1.0 };
            anchors
                .iter()
                .map(|a| arrow(a.at, v3::scale(a.normal, sign), false))
                .collect()
        }
        LoadSpec::Moment { axis, moment } => {
            // On the axis, beside the middle of what it names.
            let Some(centre) = middle(named) else {
                return Vec::new();
            };
            let direction = axis_direction(axis.direction, moment.signum());
            let along = v3::dot(v3::sub(centre, axis.origin), direction);
            vec![arrow(
                v3::add_scaled(axis.origin, direction, along),
                direction,
                true,
            )]
        }
        LoadSpec::Gravity { acceleration } => {
            let (Some(direction), Some(centre)) = (v3::unit(*acceleration), body_middle(body))
            else {
                return Vec::new();
            };
            vec![arrow(centre, direction, false)]
        }
        LoadSpec::Remote {
            point,
            force,
            moment,
        } => {
            let mut out = Vec::new();
            if let Some(direction) = v3::unit(*force) {
                out.push(arrow(*point, direction, false));
            }
            if let Some(direction) = v3::unit(*moment) {
                out.push(arrow(*point, direction, true));
            }
            out
        }
        // mitcad#6074: about the axis, beside the first body's middle.
        LoadSpec::Rotation { axis, speed } => {
            let Some(center) = body_middle(body) else {
                return Vec::new();
            };
            let direction = axis_direction(axis.direction, speed.signum());
            let along = v3::dot(v3::sub(center, axis.origin), direction);
            vec![arrow(
                v3::add_scaled(axis.origin, direction, along),
                direction,
                true,
            )]
        }
        // The thrust, once the propeller study is solved.
        LoadSpec::Propeller { applied, .. } => applied
            .as_ref()
            .and_then(|a| Some(arrow(a.lines.first()?.origin, v3::unit(a.force())?, false)))
            .into_iter()
            .collect(),
        LoadSpec::Aircraft { applied, .. } => {
            applied.iter().flat_map(|a| along_span(a, length)).collect()
        }
        // Its weight, once (`study_glyphs`).
        LoadSpec::PointMass { .. } => Vec::new(),
    }
}

/// The arrows of an Aircraft Load (mitcad#8144), from the wings and tails
/// out along each strip's force, the largest force by span `length` long and
/// the others by theirs; at most [`ALONG_SPAN`] on each half.
fn along_span(applied: &AppliedAircraft, length: f64) -> Vec<GlyphArrow> {
    let by_span = |s: &LineStrip| v3::norm(s.force) / (s.to - s.from);
    let lines = || applied.surfaces.iter().flat_map(|s| &s.lines);
    let most = lines()
        .flat_map(|line| &line.strips)
        .map(by_span)
        .fold(0.0, f64::max);
    let mut arrows = Vec::new();
    for line in lines() {
        let reach = line.strips.last().map_or(0.0, |s| s.to);
        let mut next = 0.0;
        for strip in &line.strips {
            let middle = 0.5 * (strip.from + strip.to);
            let Some(direction) = v3::unit(strip.force).filter(|_| middle >= next) else {
                continue;
            };
            next = middle + reach / ALONG_SPAN;
            let length = arrow_length(by_span(strip), most, length);
            arrows.push(GlyphArrow {
                at: v3::add_scaled(strip.point, direction, length),
                direction,
                length,
                double: false,
            });
        }
    }
    arrows
}

/// A liquid's arrows at the places under its surface, the deepest `length`
/// long and the others by the pressure where they are (mitcad#6151); with a
/// gas on it at the places above the surface too, which the gas presses.
fn liquid_arrows(
    liquid: &mitcad_fea::Liquid,
    pressure: f64,
    anchors: &[GlyphAnchor],
    length: f64,
) -> Vec<GlyphArrow> {
    let wet: Vec<(&GlyphAnchor, f64)> = anchors
        .iter()
        .map(|a| (a, liquid.depth(a.at)))
        .filter(|(_, depth)| *depth > 0.0 || pressure != 0.0)
        .map(|(a, depth)| (a, pressure + liquid.per_depth * depth.max(0.0)))
        .collect();
    let most = wet.iter().map(|(_, p)| p.abs()).fold(0.0, f64::max);
    wet.into_iter()
        .map(|(a, p)| GlyphArrow {
            at: a.at,
            direction: v3::scale(a.normal, if p >= 0.0 { -1.0 } else { 1.0 }),
            length: arrow_length(p.abs(), most, length),
            double: false,
        })
        .collect()
}

/// The part of a triangle under a liquid's surface, as triangles.
fn under(liquid: &mitcad_fea::Liquid, triangle: [Vec3; 3]) -> Vec<[Vec3; 3]> {
    let depths = triangle.map(|p| liquid.depth(p));
    let mut polygon: Vec<Vec3> = Vec::with_capacity(4);
    for i in 0..3 {
        let j = (i + 1) % 3;
        if depths[i] >= 0.0 {
            polygon.push(triangle[i]);
        }
        if (depths[i] >= 0.0) != (depths[j] >= 0.0) {
            let t = depths[i] / (depths[i] - depths[j]);
            let side = v3::sub(triangle[j], triangle[i]);
            polygon.push(v3::add_scaled(triangle[i], side, t));
        }
    }
    (2..polygon.len())
        .map(|k| [polygon[0], polygon[k - 1], polygon[k]])
        .collect()
}

/// A load's family and size as [`load_size`], the deepest pressure of a
/// liquid on `triangles` and a point mass' weight (mitcad#6151).
fn glyph_size(study: &SimulationStudy, load: &StudyLoad, triangles: &[[Vec3; 3]]) -> (Family, f64) {
    match &load.kind {
        LoadSpec::Pressure {
            pressure,
            liquid: Some(liquid),
        } => {
            let deepest = liquid.applied.map_or(0.0, |liquid| {
                liquid.per_depth
                    * triangles
                        .iter()
                        .flatten()
                        .map(|p| liquid.depth(*p))
                        .fold(0.0, f64::max)
            });
            (Family::Pressure, (pressure + deepest).abs())
        }
        LoadSpec::PointMass { mass, .. } => {
            let gravity = v3::norm(super::conditions::gravity_of(study));
            // kg to t.
            (Family::Force, mass * 1e-3 * gravity)
        }
        kind => load_size(kind),
    }
}

/// The glyphs of a study on its bodies' surfaces (`bodies` in the study's
/// order: an empty one for a body whose surface could not be had, the
/// corners of its box without triangles for one that nothing names):
/// supports, then loads, then each contact's two sides, every one with
/// its places and symbols on all the bodies it names.
pub fn study_glyphs<B: Borrow<GlyphBody>>(study: &SimulationStudy, bodies: &[B]) -> Vec<Glyph> {
    let bodies: Vec<&GlyphBody> = bodies.iter().map(Borrow::<GlyphBody>::borrow).collect();
    let diagonal = {
        let mut low = [f64::INFINITY; 3];
        let mut high = [f64::NEG_INFINITY; 3];
        for p in bodies.iter().flat_map(|b| &b.points) {
            for k in 0..3 {
                low[k] = low[k].min(p[k]);
                high[k] = high[k].max(p[k]);
            }
        }
        let d = v3::distance(low, high);
        if d.is_finite() { d } else { 0.0 }
    };
    let longest = ARROW_SHARE * diagonal;
    let mut glyphs = Vec::new();
    let gather = |at: &Entities| {
        let mut glyph_triangles = Vec::new();
        let mut glyph_segments = Vec::new();
        let mut glyph_points = Vec::new();
        let mut per_body = Vec::new();
        for &body in &bodies {
            let (triangles, segments, points) = places(body, at);
            glyph_triangles.extend(triangles.iter().map(|&t| corners(body, t)));
            glyph_segments.extend(segments.iter().copied());
            glyph_points.extend(points.iter().copied());
            per_body.push((triangles, segments, points));
        }
        (glyph_triangles, glyph_segments, glyph_points, per_body)
    };
    for StudySupport { name, at, kind, .. } in &study.supports {
        let (triangles, segments, points, per_body) = gather(at);
        let anchors = bodies
            .iter()
            .zip(&per_body)
            .flat_map(|(body, (t, s, p))| samples(body, t, s, p, Placing::Whole))
            .collect();
        glyphs.push(Glyph {
            kind: GlyphKind::Support,
            name: name.clone(),
            type_name: support_type(kind).to_owned(),
            triangles,
            segments,
            points,
            anchors,
            arrows: Vec::new(),
            hatched: false,
        });
    }
    let sizes: Vec<(Family, f64)> = study
        .loads
        .iter()
        .map(|load| {
            // Only a liquid's pressure depends on where its faces are.
            let liquid = matches!(
                load.kind,
                LoadSpec::Pressure {
                    liquid: Some(_),
                    ..
                }
            );
            let triangles = if liquid {
                gather(&load.at).0
            } else {
                Vec::new()
            };
            glyph_size(study, load, &triangles)
        })
        .collect();
    let largest = |family: Family| {
        sizes
            .iter()
            .filter(|(f, _)| *f == family)
            .map(|(_, size)| *size)
            .fold(0.0, f64::max)
    };
    for (load, &(family, size)) in study.loads.iter().zip(&sizes) {
        let (mut triangles, mut segments, mut points, per_body) = gather(&load.at);
        let length = arrow_length(size, largest(family), longest);
        let mut arrows = Vec::new();
        let gravity = matches!(load.kind, LoadSpec::Gravity { .. });
        let turning = matches!(
            load.kind,
            LoadSpec::Rotation { .. } | LoadSpec::Propeller { .. } | LoadSpec::Aircraft { .. }
        );
        let remote = matches!(load.kind, LoadSpec::Remote { .. });
        let moment = matches!(load.kind, LoadSpec::Moment { .. });
        let area = load.area.as_ref().and_then(|a| a.applied.as_ref());
        for (body, (t, s, p)) in bodies.iter().zip(&per_body) {
            if !gravity && !turning && t.is_empty() && s.is_empty() && p.is_empty() {
                continue;
            }
            // A direction still there could not be worked out (mitcad#6149):
            // the places are drawn, no arrow that points anywhere.
            if load.direction.is_some() {
                break;
            }
            // On an area its own places, with the normal of the face it
            // lies on (mitcad#6151).
            let anchors = match area {
                Some(area) => area_anchors(area, body, t),
                None => samples(body, t, s, p, Placing::Even),
            };
            let named: Vec<Vec3> = anchors.iter().map(|a| a.at).collect();
            arrows.extend(load_arrows(load, body, &anchors, &named, length));
            // A remote load's, a moment's and a turning body's arrows once,
            // not per body.
            if remote || moment || turning {
                break;
            }
        }
        if let Some(area) = area {
            triangles = area.triangles();
        }
        match &load.kind {
            LoadSpec::Pressure {
                pressure,
                liquid: Some(liquid),
            } => {
                // A gas on the liquid presses the faces above it as well.
                if let Some(liquid) = liquid.applied.filter(|_| *pressure == 0.0) {
                    triangles = triangles
                        .into_iter()
                        .flat_map(|t| under(&liquid, t))
                        .collect();
                }
            }
            // A point mass: its point, lines to the faces that carry it
            // and its weight.
            LoadSpec::PointMass { point, .. } => {
                for (body, (t, s, p)) in bodies.iter().zip(&per_body) {
                    let carried = samples(body, t, s, p, Placing::Even);
                    segments.extend(carried.iter().map(|a| [*point, a.at]));
                }
                points.push(*point);
                let weighs = study
                    .loads
                    .iter()
                    .any(|l| matches!(l.kind, LoadSpec::Gravity { .. }));
                let down = v3::unit(super::conditions::gravity_of(study));
                arrows.extend(down.filter(|_| weighs).map(|direction| GlyphArrow {
                    at: *point,
                    direction,
                    length,
                    double: false,
                }));
            }
            _ => {}
        }
        let hatched = area.is_some() || matches!(load.kind, LoadSpec::Pressure { .. });
        glyphs.push(Glyph {
            kind: GlyphKind::Load,
            name: load.name.clone(),
            type_name: load_type(&load.kind).to_owned(),
            triangles,
            segments,
            points,
            anchors: Vec::new(),
            arrows,
            hatched,
        });
    }
    for contact in study.contacts.iter().filter(|c| !c.suppressed) {
        let mut push = |side: usize, triangles: Vec<[Vec3; 3]>| {
            glyphs.push(Glyph {
                kind: GlyphKind::Contact(side),
                name: contact.name.clone(),
                type_name: contact.kind.name().to_owned(),
                triangles,
                segments: Vec::new(),
                points: Vec::new(),
                anchors: Vec::new(),
                arrows: Vec::new(),
                hatched: false,
            });
        };
        // A body touching itself is one side, all of it (mitcad#8099).
        if let Some(own) = contact.itself {
            let placed = study.bodies.iter().zip(&bodies);
            let triangles = placed
                .filter(|(studied, _)| studied.body == own)
                .flat_map(|(_, body)| (0..body.triangles.len()).map(move |t| corners(body, t)))
                .collect();
            push(0, triangles);
            continue;
        }
        for (side, faces) in contact.sides.iter().enumerate() {
            let at = Entities {
                faces: faces.clone(),
                ..Entities::default()
            };
            let (triangles, _, _, _) = gather(&at);
            push(side, triangles);
        }
    }
    glyphs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simulation::StudyBody;

    /// A 10 x 10 x 10 cube's surface: six faces named `F1:side0` ...
    /// `F1:side5` (x = 0, x = 10, y = 0, y = 10, z = 0, z = 10), two
    /// triangles each, counter-clockwise seen from outside.
    fn cube() -> GlyphBody {
        let points: Vec<Vec3> = (0..8)
            .map(|i| {
                [
                    f64::from(i & 1) * 10.0,
                    f64::from((i >> 1) & 1) * 10.0,
                    f64::from((i >> 2) & 1) * 10.0,
                ]
            })
            .collect();
        // Each face's corners counter-clockwise seen from outside.
        let quads: [[u32; 4]; 6] = [
            [0, 4, 6, 2],
            [1, 3, 7, 5],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 2, 3, 1],
            [4, 5, 7, 6],
        ];
        let mut triangles = Vec::new();
        let mut faces = Vec::new();
        for (f, q) in quads.iter().enumerate() {
            triangles.push([q[0], q[1], q[2]]);
            triangles.push([q[0], q[2], q[3]]);
            faces.extend([f as u32, f as u32]);
        }
        GlyphBody {
            points,
            triangles,
            faces,
            face_names: (0..6)
                .map(|f| vec![format!("F1:side{f}").parse().expect("a face name")])
                .collect(),
            vertices: Vec::new(),
        }
    }

    fn study(value: serde_json::Value) -> SimulationStudy {
        let mut study = SimulationStudy::new(
            "Glyphs",
            vec![StudyBody {
                body: "F1.b0".parse().expect("a body uid"),
                occurrence: Default::default(),
            }],
        );
        let parts: SimulationStudy = serde_json::from_value(value).expect("a study");
        study.supports = parts.supports;
        study.loads = parts.loads;
        study.contacts = parts.contacts;
        study
    }

    fn parts(supports: serde_json::Value, loads: serde_json::Value) -> serde_json::Value {
        serde_json::json!({"name": "Glyphs", "bodies": [], "supports": supports, "loads": loads})
    }

    #[test]
    fn a_support_has_its_faces_and_outward_symbols() {
        let study = study(parts(
            serde_json::json!([{"name": "Wall", "faces": ["F1:side0"], "type": "fixed"}]),
            serde_json::json!([]),
        ));
        let glyphs = study_glyphs(&study, &[cube()]);
        assert_eq!(glyphs.len(), 1);
        let wall = &glyphs[0];
        assert_eq!(wall.kind, GlyphKind::Support);
        assert_eq!(wall.type_name, "fixed");
        assert_eq!(wall.triangles.len(), 2);
        // Its four corners and its centre at least (mitcad#6728).
        assert!((5..=SAMPLES).contains(&wall.anchors.len()));
        for corner in [
            [0.0, 0.0, 0.0],
            [0.0, 10.0, 0.0],
            [0.0, 0.0, 10.0],
            [0.0, 10.0, 10.0],
            [0.0, 5.0, 5.0],
        ] {
            let stands = |a: &GlyphAnchor| v3::distance(a.at, corner) < 1e-9;
            assert!(wall.anchors.iter().any(stands), "none at {corner:?}");
        }
        for anchor in &wall.anchors {
            assert!(anchor.at[0].abs() < 1e-12, "on the face x = 0");
            assert!(v3::distance(anchor.normal, [-1.0, 0.0, 0.0]) < 1e-12);
        }
    }

    /// mitcad#6725: a 20 x 20 face that is a small part of its body, where
    /// the area alone asks for the fewest symbols, still has five.
    #[test]
    fn a_small_held_face_has_its_corners_and_its_middle() {
        let mut body = cube();
        for p in &mut body.points {
            *p = [2.0 * p[0], 2.0 * p[1], 12.0 * p[2]];
        }
        let study = study(parts(
            serde_json::json!([{"name": "Base", "faces": ["F1:side4"], "type": "fixed"}]),
            serde_json::json!([]),
        ));
        let glyphs = study_glyphs(&study, &[body]);
        let base = &glyphs[0].anchors;
        assert_eq!(base.len(), 5, "{base:?}");
        for place in [
            [0.0, 0.0, 0.0],
            [20.0, 0.0, 0.0],
            [20.0, 20.0, 0.0],
            [0.0, 20.0, 0.0],
            [10.0, 10.0, 0.0],
        ] {
            let stands = |a: &GlyphAnchor| v3::distance(a.at, place) < 1e-9;
            assert!(base.iter().any(stands), "none at {place:?}");
        }
    }

    #[test]
    fn a_pressure_pushes_in_and_forces_are_scaled_to_their_values() {
        let study = study(parts(
            serde_json::json!([]),
            serde_json::json!([
                {"name": "Squeeze", "faces": ["F1:side5"], "type": "pressure", "pressure": 2.0},
                {"name": "Big", "faces": ["F1:side1"], "type": "force", "force": [0, 0, -100]},
                {"name": "Small", "faces": ["F1:side3"], "type": "force", "force": [10, 0, 0]}
            ]),
        ));
        let glyphs = study_glyphs(&study, &[cube()]);
        assert_eq!(glyphs.len(), 3);
        let squeeze = &glyphs[0];
        assert_eq!(squeeze.type_name, "pressure");
        assert_eq!(squeeze.triangles.len(), 2);
        assert!(!squeeze.arrows.is_empty());
        for arrow in &squeeze.arrows {
            assert!(
                v3::distance(arrow.direction, [0.0, 0.0, -1.0]) < 1e-12,
                "into the top"
            );
            assert!(
                (arrow.at[2] - 10.0).abs() < 1e-12,
                "the tip on the top face"
            );
        }
        // All over the top, not on its diagonal (mitcad#6728).
        assert_eq!(squeeze.arrows.len(), SAMPLES);
        for (x, y) in [(5.0, 5.0), (-5.0, 5.0), (-5.0, -5.0), (5.0, -5.0)] {
            assert!(
                squeeze
                    .arrows
                    .iter()
                    .any(|a| (a.at[0] - 5.0) * x > 0.0 && (a.at[1] - 5.0) * y > 0.0)
            );
        }
        let longest = ARROW_SHARE * v3::distance([0.0; 3], [10.0; 3]);
        let big = &glyphs[1];
        assert!(big.arrows.iter().all(|a| (a.length - longest).abs() < 1e-9));
        assert!(
            big.arrows
                .iter()
                .all(|a| v3::distance(a.direction, [0.0, 0.0, -1.0]) < 1e-12)
        );
        // A tenth of the largest force: the shortest arrow.
        let small = &glyphs[2];
        assert!(
            small
                .arrows
                .iter()
                .all(|a| (a.length - SHORTEST * longest).abs() < 1e-9)
        );
    }

    #[test]
    fn edges_vertices_moments_and_gravity_are_placed() {
        let mut body = cube();
        let corner = "V{F1:side1|F1:side3|F1:side5}";
        body.vertices = vec![
            ("V{F1:side0|F1:side2|F1:side4}".to_owned(), [0.0; 3]),
            (corner.to_owned(), [10.0, 10.0, 10.0]),
        ];
        let study = study(parts(
            serde_json::json!([{"name": "Rim", "edges": ["E{F1:side0|F1:side2}"], "type": "fixed"}]),
            serde_json::json!([
                {"name": "Weight", "type": "gravity"},
                {"name": "Twist", "faces": ["F1:side5"], "type": "moment", "moment": -50.0,
                 "axis": {"origin": [5, 5, 0], "direction": [0, 0, 1]}},
                {"name": "Pull", "vertices": [corner], "type": "force", "force": [0, 20, 0]}
            ]),
        ));
        let glyphs = study_glyphs(&study, &[body]);
        // The edge between x = 0 and y = 0: the segment along z.
        let rim = &glyphs[0];
        assert_eq!(rim.segments.len(), 1);
        let [a, b] = rim.segments[0];
        assert!(a[0].abs() + a[1].abs() + b[0].abs() + b[1].abs() < 1e-12);
        assert_eq!(rim.anchors.len(), 1);
        let weight = &glyphs[1];
        assert_eq!(weight.arrows.len(), 1);
        assert!(v3::distance(weight.arrows[0].at, [5.0, 5.0, 5.0]) < 1e-12);
        assert!(v3::distance(weight.arrows[0].direction, [0.0, 0.0, -1.0]) < 1e-12);
        let twist = &glyphs[2];
        assert_eq!(twist.arrows.len(), 1);
        assert!(twist.arrows[0].double);
        assert!(v3::distance(twist.arrows[0].direction, [0.0, 0.0, -1.0]) < 1e-12);
        assert!(v3::distance(twist.arrows[0].at, [5.0, 5.0, 10.0]) < 1e-9);
        // The vertex named, not the body's other one.
        let pull = &glyphs[3];
        assert_eq!(pull.points, [[10.0, 10.0, 10.0]]);
        assert_eq!(pull.arrows.len(), 1);
        assert_eq!(pull.arrows[0].at, [10.0, 10.0, 10.0]);
        assert!(v3::distance(pull.arrows[0].direction, [0.0, 1.0, 0.0]) < 1e-12);
    }

    #[test]
    fn a_contact_has_two_sides_and_a_suppressed_one_none() {
        let mut study = study(parts(serde_json::json!([]), serde_json::json!([])));
        let contact = |name: &str, suppressed: bool| {
            serde_json::from_value::<super::super::contacts::StudyContact>(serde_json::json!({
                "name": name, "sides": [["F1:side0"], ["F1:side1"]], "suppressed": suppressed
            }))
            .expect("a contact")
        };
        study.contacts = vec![contact("Glue", false), contact("Off", true)];
        let glyphs = study_glyphs(&study, &[cube()]);
        assert_eq!(glyphs.len(), 2);
        assert_eq!(glyphs[0].kind, GlyphKind::Contact(0));
        assert_eq!(glyphs[1].kind, GlyphKind::Contact(1));
        assert_eq!(glyphs[0].type_name, "bonded");
        assert_eq!(glyphs[0].triangles.len(), 2);
        assert_eq!(glyphs[1].triangles.len(), 2);
    }
}
