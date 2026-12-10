// SPDX-License-Identifier: MIT
//! Drawings: views of bodies with hidden lines removed, and their round
//! holes (`geometry/include/mitcad/geometry/drawing.hpp`, mitcad#471).

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    /// [`mitcad_model::drawing::ViewSpec`].
    struct DrawingView {
        toward_eye: [f64; 3],
        x_axis: [f64; 3],
        hidden: bool,
        smooth: bool,
        exact: bool,
        quick: bool,
        has_section: bool,
        section_origin: [f64; 3],
        section_normal: [f64; 3],
        /// `CutPlane::bound` (mitcad#2479): the section limited to its
        /// line, `section_along` from `section_from` to `section_to`.
        has_section_bound: bool,
        section_along: [f64; 3],
        section_from: f64,
        section_to: f64,
        /// `CutPlane::cross_section` (mitcad#3892): only what lies in the
        /// plane.
        section_cross: bool,
        deflection: f64,
        /// `ViewSpec::quick_deviation`; 0 when the view has no scale.
        quick_deviation: f64,
        /// `ViewSpec::quick_chord_angle` (mitcad#2014).
        quick_chord_angle: f64,
        /// `ViewSpec::uncut` (mitcad#3135): the shapes a section leaves
        /// whole.
        uncut: Vec<usize>,
        /// `ViewSpec::local` (mitcad#3519): the view's local sections.
        local_cuts: Vec<DrawingLocalCut>,
        /// `ViewSpec::section_path` (mitcad#3954): 0 none, 1 an offset
        /// section (`path_along`, and its legs in `path_legs` as depth,
        /// from and to in turn), 2 an aligned one (`path_bend`,
        /// `path_axis`, `path_first`, `path_second`, `path_normal`,
        /// `path_before`, `path_after`). Open ends are infinite.
        path_kind: u8,
        path_along: [f64; 3],
        path_legs: Vec<f64>,
        path_bend: [f64; 3],
        path_axis: [f64; 3],
        path_first: [f64; 3],
        path_second: [f64; 3],
        path_normal: [f64; 3],
        path_before: f64,
        path_after: f64,
    }

    /// [`mitcad_model::drawing::LocalCut`]: the boundary's corners as x, y
    /// pairs in the view's coordinates and the depth from the front.
    /// `side_kinds` and `side_values` (mitcad#3589): the boundary's own
    /// sides in turn, none when straight; each kind 0 a line (`from`,
    /// `to`: four values), 1 an arc (centre, radius, start, sweep: five),
    /// 2 a cubic Bézier curve (four points: eight). `has_level` and
    /// `level` (mitcad#3854): its plane's place along the view's direction
    /// set by a model reference, in place of the depth from the front.
    struct DrawingLocalCut {
        boundary: Vec<f64>,
        depth: f64,
        side_kinds: Vec<u8>,
        side_values: Vec<f64>,
        has_level: bool,
        level: f64,
    }

    /// One projected edge. `kind`: 0 sharp, 1 smooth, 2 outline; `shape`:
    /// 0 a line (two points), 1 an arc (centre, radius, angles), 2 a
    /// polyline, 3 a B-spline (`degree`, `knots`, `poles` as x, y pairs,
    /// `weights`; its polyline in `points`, mitcad#853). `points` holds x,
    /// y pairs. `source`: the index of the shape it is an edge of among
    /// those projected, -1 when not known (mitcad#1112).
    struct DrawingCurve {
        visible: bool,
        kind: u8,
        shape: u8,
        points: Vec<f64>,
        center: [f64; 2],
        radius: f64,
        start: f64,
        end: f64,
        degree: u32,
        knots: Vec<f64>,
        poles: Vec<f64>,
        weights: Vec<f64>,
        source: i32,
    }

    /// A closed loop of a cut face: x, y pairs. `source`: the index of the
    /// shape the face is of among those projected, -1 when not known
    /// (mitcad#3135).
    struct DrawingLoop {
        face: usize,
        points: Vec<f64>,
        source: i32,
    }

    struct DrawingProjection {
        curves: Vec<DrawingCurve>,
        cuts: Vec<DrawingLoop>,
        polygonal: bool,
    }

    /// [`mitcad_model::drawing::RoundHole`].
    struct DrawingHole {
        face: String,
        opening: [f64; 3],
        direction: [f64; 3],
        diameter: f64,
        through: bool,
        depth: f64,
        cbore_diameter: f64,
        cbore_depth: f64,
        csink_diameter: f64,
        csink_angle: f64,
    }

    unsafe extern "C++" {
        include!("bridge/drawing.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;
        type ShapeList = crate::kernel::shape::ffi::ShapeList;

        /// geometry::project_view.
        fn project_view(shapes: &ShapeList, view: &DrawingView) -> Result<DrawingProjection>;
        /// geometry::round_holes.
        fn round_holes(shape: &Shape) -> Result<Vec<DrawingHole>>;
    }
}

use mitcad_model::drawing::{
    CutFace, CutPath, RoundHole, ViewCurve, ViewEdge, ViewEdgeKind, ViewProjection, ViewSpec,
    ViewSpline,
};

pub fn view(spec: &ViewSpec) -> ffi::DrawingView {
    let (has_section, section_origin, section_normal) = match &spec.section {
        Some(plane) => (true, plane.origin, plane.normal),
        None => (false, [0.0; 3], [0.0, 0.0, 1.0]),
    };
    let section_cross = spec.section.is_some_and(|plane| plane.cross_section);
    let (has_section_bound, section_along, section_from, section_to) =
        match spec.section.and_then(|plane| plane.bound) {
            Some(bound) => (true, bound.along, bound.from, bound.to),
            None => (false, [1.0, 0.0, 0.0], 0.0, 0.0),
        };
    ffi::DrawingView {
        toward_eye: spec.toward_eye,
        x_axis: spec.x_axis,
        hidden: spec.hidden,
        smooth: spec.smooth,
        exact: spec.exact,
        quick: spec.quick,
        has_section,
        section_origin,
        section_normal,
        has_section_bound,
        section_along,
        section_from,
        section_to,
        section_cross,
        deflection: spec.deflection,
        quick_deviation: spec.quick_deviation().unwrap_or(0.0),
        quick_chord_angle: spec.quick_chord_angle(),
        uncut: spec.uncut.clone(),
        local_cuts: spec.local.iter().map(local_cut).collect(),
        ..section_path(spec.section_path.as_ref())
    }
}

/// A section's cutting line of more than one leg (mitcad#3954) as the
/// bridge takes it; the rest of the view as for a straight one.
fn section_path(path: Option<&CutPath>) -> ffi::DrawingView {
    let mut out = ffi::DrawingView {
        toward_eye: [0.0, 0.0, 1.0],
        x_axis: [1.0, 0.0, 0.0],
        hidden: false,
        smooth: false,
        exact: true,
        quick: false,
        has_section: false,
        section_origin: [0.0; 3],
        section_normal: [0.0, 0.0, 1.0],
        has_section_bound: false,
        section_along: [1.0, 0.0, 0.0],
        section_from: 0.0,
        section_to: 0.0,
        section_cross: false,
        deflection: 0.01,
        quick_deviation: 0.0,
        quick_chord_angle: 0.0,
        uncut: Vec::new(),
        local_cuts: Vec::new(),
        path_kind: 0,
        path_along: [1.0, 0.0, 0.0],
        path_legs: Vec::new(),
        path_bend: [0.0; 3],
        path_axis: [0.0, 0.0, 1.0],
        path_first: [1.0, 0.0, 0.0],
        path_second: [1.0, 0.0, 0.0],
        path_normal: [0.0, 0.0, 1.0],
        path_before: 0.0,
        path_after: 0.0,
    };
    match path {
        Some(CutPath::Offset { along, legs }) => {
            out.path_kind = 1;
            out.path_along = *along;
            out.path_legs = legs.iter().flat_map(|l| [l.depth, l.from, l.to]).collect();
        }
        Some(CutPath::Aligned(a)) => {
            out.path_kind = 2;
            out.path_bend = a.bend;
            out.path_axis = a.axis;
            out.path_first = a.first;
            out.path_second = a.second;
            out.path_normal = a.normal;
            out.path_before = a.before;
            out.path_after = a.after;
        }
        None => {}
    }
    out
}

/// A local section with its boundary's own sides (mitcad#3589).
fn local_cut(l: &mitcad_model::drawing::LocalCut) -> ffi::DrawingLocalCut {
    use mitcad_model::drawing::BoundarySide;
    let mut side_kinds = Vec::with_capacity(l.sides.len());
    let mut side_values = Vec::new();
    for side in &l.sides {
        match *side {
            BoundarySide::Line { from, to } => {
                side_kinds.push(0);
                side_values.extend([from[0], from[1], to[0], to[1]]);
            }
            BoundarySide::Arc {
                center,
                radius,
                start,
                sweep,
            } => {
                side_kinds.push(1);
                side_values.extend([center[0], center[1], radius, start, sweep]);
            }
            BoundarySide::Bezier(points) => {
                side_kinds.push(2);
                side_values.extend(points.iter().flatten());
            }
        }
    }
    ffi::DrawingLocalCut {
        boundary: l.boundary.iter().flatten().copied().collect(),
        depth: l.depth,
        side_kinds,
        side_values,
        has_level: l.level.is_some(),
        level: l.level.unwrap_or(0.0),
    }
}

fn pairs(points: &[f64]) -> Vec<[f64; 2]> {
    points.as_chunks::<2>().0.to_vec()
}

pub fn projection(drawn: &ffi::DrawingProjection) -> ViewProjection {
    let edges = drawn
        .curves
        .iter()
        .map(|c| ViewEdge {
            visible: c.visible,
            kind: match c.kind {
                1 => ViewEdgeKind::Smooth,
                2 => ViewEdgeKind::Outline,
                _ => ViewEdgeKind::Sharp,
            },
            curve: match c.shape {
                0 => {
                    let p = pairs(&c.points);
                    ViewCurve::Line(p[0], p[1])
                }
                1 => ViewCurve::Arc {
                    center: c.center,
                    radius: c.radius,
                    start: c.start,
                    end: c.end,
                },
                3 => ViewCurve::Spline(ViewSpline {
                    degree: c.degree,
                    knots: c.knots.clone(),
                    poles: pairs(&c.poles),
                    weights: c.weights.clone(),
                    points: pairs(&c.points),
                }),
                _ => ViewCurve::Polyline(pairs(&c.points)),
            },
            source: usize::try_from(c.source).ok(),
        })
        .collect();
    let mut cuts: Vec<CutFace> = Vec::new();
    // Each face's shape (mitcad#3135).
    let mut cut_sources: Vec<Option<usize>> = Vec::new();
    for lp in &drawn.cuts {
        while cuts.len() <= lp.face {
            cuts.push(Vec::new());
            cut_sources.push(None);
        }
        cuts[lp.face].push(pairs(&lp.points));
        cut_sources[lp.face] = usize::try_from(lp.source).ok();
    }
    ViewProjection {
        edges,
        cuts,
        cut_sources,
        polygonal: drawn.polygonal,
    }
}

pub fn hole(h: &ffi::DrawingHole) -> RoundHole {
    RoundHole {
        face: (!h.face.is_empty()).then(|| h.face.parse().ok()).flatten(),
        opening: h.opening,
        direction: h.direction,
        diameter: h.diameter,
        through: h.through,
        depth: h.depth,
        counterbore: (h.cbore_diameter > 0.0).then_some((h.cbore_diameter, h.cbore_depth)),
        countersink: (h.csink_diameter > 0.0).then_some((h.csink_diameter, h.csink_angle)),
    }
}
