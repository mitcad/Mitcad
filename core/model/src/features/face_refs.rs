// SPDX-License-Identifier: MIT
//! What the features that work on faces share (F2: fillet, chamfer, shell,
//! draft, offset, delete and replace face, split body and split face):
//! named faces, and the tool a feature works against. A tool is a
//! [`GeomRef`] (a plane, a face, a body or sketch curves, [`Want::Tool`]);
//! a plane tool can be moved along its normal by the feature's `offset`,
//! and sketch curves are swept along the feature's `direction` (the sketch
//! normal by default).
//!
//! A feature fails with a message starting [`UNSUPPORTED`] when the input
//! asks for something the geometry kernel cannot do (an .f3d option without
//! an OCCT counterpart); the .f3d importer then falls back to the body
//! the file stores.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use super::geom_ref::{GeomRef, Want};
use super::path::SketchCurves;
use super::{CheckContext, EvalContext, References};
use crate::analysis::Selection;
use crate::datum::Vec3;
use crate::ids::{BodyUid, EntityUid};
use crate::kernel::{
    BoundingBox, Curve3, ExtrudeFeatureSpec, ExtrudeSide, ExtrudeStart, Kernel, KernelError,
    SideEnd, ToolInput,
};
use crate::parameters::ParamId;
use crate::profile::{ProfileRegion, SketchFrame};
use crate::recompute::FeatureStatus;
use crate::sweeps::PathCurve;
use crate::topo::{FaceName, SegmentKey};
use mitcad_vec3::{add, dot, scale, sub, unit};

/// The start of the message of a feature that failed because the geometry
/// kernel lacks an option.
pub const UNSUPPORTED: &str = "unsupported: ";

/// A kernel error as a feature error; unsupported operations keep the
/// [`UNSUPPORTED`] mark.
pub(crate) fn kernel_error(error: KernelError) -> String {
    match error {
        KernelError::Unsupported(what) => {
            format!("{UNSUPPORTED}the geometry kernel does not support {what}")
        }
        KernelError::Failed(message) => message,
    }
}

/// Checks a face feature's tool; `what` names its role and `want` what it
/// may be ([`Want::Plane`] for planes and planar faces, [`Want::Tool`]).
pub(crate) fn check_tool(
    ctx: &CheckContext<'_>,
    tool: &GeomRef,
    want: Want,
    offset: bool,
    direction: Option<Vec3>,
    what: &str,
) -> Result<(), String> {
    tool.check(ctx, want).map_err(|e| format!("{what}: {e}"))?;
    let planar = !matches!(
        tool,
        GeomRef::Face { .. } | GeomRef::Body(_) | GeomRef::SketchCurves { .. }
    );
    if offset && !planar {
        return Err(format!("{what}: only a plane can be offset, not {tool}"));
    }
    match direction {
        Some(_) if !matches!(tool, GeomRef::SketchCurves { .. }) => Err(format!(
            "{what}: a direction applies to sketch curves, not {tool}"
        )),
        Some(d) if unit(d).is_none() => Err(format!("{what}: the direction is zero")),
        _ => Ok(()),
    }
}

/// A tool evaluated: the shapes and sketch data it stands for.
pub(crate) enum Resolved<S> {
    Plane {
        origin: [f64; 3],
        normal: [f64; 3],
    },
    Face {
        shape: S,
        face: FaceName,
    },
    Body {
        shape: S,
    },
    Curves {
        frame: SketchFrame,
        regions: Vec<ProfileRegion>,
        curves: Vec<EntityUid>,
        direction: [f64; 3],
    },
    /// Open sketch curves swept into a surface body (lengthened first by
    /// Extend Splitting Tool, mitcad#4509): the kernel cuts with it as
    /// with a body.
    Sheet {
        shape: S,
    },
}

impl<S> Resolved<S> {
    pub fn input(&self) -> ToolInput<'_, S> {
        match self {
            Self::Plane { origin, normal } => ToolInput::Plane {
                origin: *origin,
                normal: *normal,
            },
            Self::Face { shape, face } => ToolInput::Face { shape, face },
            Self::Body { shape } | Self::Sheet { shape } => ToolInput::Body { shape },
            Self::Curves {
                frame,
                regions,
                curves,
                direction,
            } => ToolInput::Curves {
                frame: *frame,
                regions,
                curves,
                direction: *direction,
            },
        }
    }
}

/// Evaluates a tool: a face stays a face (the kernel needs its shape and
/// side), other planes become a plane moved by `offset` along its normal.
/// Sketch curves that bound regions stay curves; when some of them bound
/// none (open curves), all of them are swept along `direction` into a
/// surface body far enough both ways to pass through the shapes `around`
/// (the bodies the feature works on); with `extend` (Extend Splitting
/// Tool), open chains that do not reach across those shapes are lengthened
/// first ([`extended_open_chains`], mitcad#4509).
pub(crate) fn resolve_tool<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    tool: &GeomRef,
    offset: Option<ParamId>,
    direction: Option<Vec3>,
    around: &[&K::Shape],
    extend: bool,
) -> Result<Resolved<K::Shape>, String> {
    Ok(match tool {
        // A mesh body's face has no surface to cut along (mitcad#399).
        GeomRef::Face { body, face } => {
            let shape = ctx.surface_body(*body)?;
            let face = ctx.face_on(*body, &shape, face)?;
            Resolved::Face { shape, face }
        }
        GeomRef::Body(body) => Resolved::Body {
            shape: ctx.surface_body(*body)?,
        },
        GeomRef::SketchCurves { sketch, curves } => {
            let output = ctx.sketch(*sketch)?;
            // A sketch on a curved face (mitcad#1768): its curves laid onto
            // the face, ruled a little along its normals both ways.
            if let Some(development) = output.developed.clone() {
                if direction.is_some() {
                    return Err(
                        "a sketch on a curved face splits along the face's normals, not along a \
                         direction"
                            .to_owned(),
                    );
                }
                let shape =
                    super::developed::curves_tool(ctx, *sketch, &development, &output, curves)?;
                return Ok(Resolved::Body { shape });
            }
            let name = ctx.feature_name(*sketch);
            if let Some(id) = curves
                .iter()
                .find(|id| !output.solved.curves.contains_key(*id))
            {
                return Err(format!("{name} has no curve {}", id.curve_name()));
            }
            let direction = match direction {
                Some(d) => unit(d).ok_or("the direction is zero")?,
                None => output.frame.normal(),
            };
            // Curves that bound no region (an open line or chain, GitHub
            // mitcad/Mitcad#1450): the curves themselves swept both ways.
            if let Some(open) = open_curves(ctx, *sketch, &output, curves) {
                let shape =
                    curves_sheet(ctx, *sketch, &output.frame, open, direction, around, extend)?;
                return Ok(Resolved::Sheet { shape });
            }
            let regions: Vec<ProfileRegion> = output
                .regions
                .iter()
                .filter(|region| {
                    curves.is_empty()
                        || region
                            .loops
                            .iter()
                            .flat_map(|l| &l.segments)
                            .any(|s| s.key.curve.entity().is_some_and(|c| curves.contains(&c)))
                })
                .cloned()
                .collect();
            if regions.is_empty() {
                return Err(format!("{name} has none of the curves"));
            }
            Resolved::Curves {
                frame: output.frame,
                regions,
                curves: curves.clone(),
                direction,
            }
        }
        plane => {
            let plane = ctx.plane(plane)?;
            let normal = plane.normal();
            let offset = match offset {
                Some(id) => ctx.param(id)?,
                None => 0.0,
            };
            Resolved::Plane {
                // `+ 0.0` turns -0 into 0.
                origin: add(plane.origin, scale(normal, offset)).map(|v| v + 0.0),
                normal: normal.map(|v| v + 0.0),
            }
        }
    })
}

/// A body split's tool ([`resolve_tool`]). Chosen curves that bound regions
/// cut as the regions' edges, and a region ends where another curve crosses
/// the chosen one: where such an edge ends inside a body and the curve goes
/// on past it (drawn on, or lengthened by `extend`), the edges can leave the
/// body whole though the curve crosses it (mitcad#6282: a line across a
/// face's projected outline, the body a little wider than that face). Where
/// the edges do not divide one of the bodies `around`, the chosen curves
/// themselves are swept, as curves that bound no region are. A split the
/// edges make stays as it is.
pub(crate) fn resolve_split_tool<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    tool: &GeomRef,
    offset: Option<ParamId>,
    direction: Option<Vec3>,
    around: &[&K::Shape],
    extend: bool,
) -> Result<Resolved<K::Shape>, String> {
    let resolved = resolve_tool(ctx, tool, offset, direction, around, extend)?;
    let (
        GeomRef::SketchCurves { sketch, .. },
        Resolved::Curves {
            frame,
            regions,
            curves,
            direction,
        },
    ) = (tool, &resolved)
    else {
        return Ok(resolved);
    };
    if curves.is_empty() {
        return Ok(resolved);
    }
    let pieces = SketchCurves {
        sketch: *sketch,
        curves: curves.clone(),
        chain: false,
        reversed: false,
    }
    .curves_on(ctx, frame)?;
    // The chosen curves' edges of the regions, each once (two regions beside
    // each other share theirs).
    let edges: BTreeMap<&SegmentKey, Vec<[f64; 3]>> = regions
        .iter()
        .flat_map(|region| &region.loops)
        .flat_map(|l| &l.segments)
        .filter(|s| s.key.curve.entity().is_some_and(|c| curves.contains(&c)))
        .map(|s| {
            let points = s.geometry.sample().into_iter().map(|p| frame.point(p));
            (&s.key, points.collect())
        })
        .collect();
    let edges: Vec<Vec<[f64; 3]>> = edges.into_values().collect();
    let mut reach = KernelReach {
        kernel: ctx.kernel,
        feature: ctx.uid,
        frame,
        targets: around,
        direction: *direction,
        length: sweep_length(ctx.kernel, around, &pieces, *direction),
    };
    if !super::tool_curves::edges_stop_inside(&edges, &pieces, extend, &mut reach) {
        return Ok(resolved);
    }
    let whole = around.iter().any(|shape| {
        super::split_body::divide(ctx.kernel, ctx.uid, shape, &resolved.input(), extend).is_err()
    });
    if !whole {
        return Ok(resolved);
    }
    let shape = curves_sheet(
        ctx,
        *sketch,
        frame,
        curves.clone(),
        *direction,
        around,
        extend,
    )?;
    Ok(Resolved::Sheet { shape })
}

/// The curves a sketch tool sweeps itself (GitHub mitcad/Mitcad#1450): the
/// chosen curves when one of them bounds no region of the sketch; with
/// none chosen, every curve but construction curves of a sketch that has
/// no region. None when the regions carry the tool: all chosen curves bound
/// regions, or none is chosen and the sketch has regions (a whole sketch's
/// regions split as they always did, whatever open curves lie beside them).
fn open_curves<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    sketch: crate::ids::FeatureUid,
    output: &super::SketchOutput,
    curves: &[EntityUid],
) -> Option<Vec<EntityUid>> {
    if curves.is_empty() && !output.regions.is_empty() {
        return None;
    }
    let construction = super::path::construction_curves(ctx, sketch);
    let chosen: Vec<EntityUid> = if curves.is_empty() {
        output
            .solved
            .curves
            .keys()
            .filter(|id| !construction.contains(*id))
            .copied()
            .collect()
    } else {
        curves
            .iter()
            .filter(|id| !construction.contains(*id))
            .copied()
            .collect()
    };
    let bounding: BTreeSet<EntityUid> = output
        .regions
        .iter()
        .flat_map(|region| &region.loops)
        .flat_map(|l| &l.segments)
        .filter_map(|s| s.key.curve.entity())
        .collect();
    chosen
        .iter()
        .any(|c| !bounding.contains(c))
        .then_some(chosen)
}

/// The curves swept along `direction` both ways from the sketch plane into
/// a surface body ([`Kernel::extrude_sheet`], faces
/// `<feature>:side(<curve>)`), far enough to pass through `around`. Each
/// chain is a part of its own (a shell or a face), which the kernel's split
/// takes as a tool of its own: chains that cross each cut (GitHub
/// mitcad/Mitcad#1554, mitcad#4456). With `extend`, open chains that do not
/// reach across the shapes are lengthened first (mitcad#4509).
fn curves_sheet<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    sketch: crate::ids::FeatureUid,
    frame: &SketchFrame,
    curves: Vec<EntityUid>,
    direction: [f64; 3],
    around: &[&K::Shape],
    extend: bool,
) -> Result<K::Shape, String> {
    let pieces = SketchCurves {
        sketch,
        curves,
        chain: false,
        reversed: false,
    }
    .curves_on(ctx, frame)?;
    let mut chains = super::path::wall_chains(pieces, frame)?;
    if extend {
        chains = extended_open_chains(ctx, frame, chains, direction, around);
    }
    chains_sheet(ctx, frame, &chains, direction, around)
}

/// The chains swept along `direction` both ways far enough to pass through
/// the shapes `around`, into one surface body (faces
/// `<feature>:side(<curve>)`, a part for each chain).
pub(crate) fn chains_sheet<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    frame: &SketchFrame,
    chains: &[Vec<PathCurve>],
    direction: [f64; 3],
    around: &[&K::Shape],
) -> Result<K::Shape, String> {
    let pieces: Vec<PathCurve> = chains.iter().flatten().cloned().collect();
    let length = sweep_length(ctx.kernel, around, &pieces, direction);
    ctx.kernel
        .extrude_sheet(&sheet_spec(ctx.uid, frame, direction, length), chains)
        .map_err(kernel_error)
}

/// Curves swept `length` both ways along `direction` into a surface body.
/// A Projected Curve sweeps one way only by leaving out the second side
/// (mitcad#4962).
pub(crate) fn sheet_spec<S>(
    feature: crate::ids::FeatureUid,
    frame: &SketchFrame,
    direction: [f64; 3],
    length: f64,
) -> ExtrudeFeatureSpec<'static, S> {
    let side = |distance: f64| ExtrudeSide {
        end: SideEnd::Distance(distance),
        taper: 0.0,
        thin: None,
        walls: None,
    };
    ExtrudeFeatureSpec {
        feature,
        frame: *frame,
        regions: &[],
        direction,
        start: ExtrudeStart::Offset(0.0),
        side1: side(length),
        side2: Some(side(length)),
        direction_by_offset: false,
    }
}

/// The chains of a split's or a trim's open sketch curves as Extend
/// Splitting Tool (Extend Trimming Tool) lengthens them against the bodies
/// `around` ([`super::tool_curves`], GitHub mitcad/Mitcad#1558,
/// mitcad#4509), `direction` the unit sweep direction. The kernel tells
/// whether the line through a free end along the direction, or a chain's
/// sweep, meets the bodies (their distance, [`Kernel::measure_between`]);
/// a chain it cannot tell for, and all chains when the bodies have no box,
/// stay as drawn.
pub(crate) fn extended_open_chains<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    frame: &SketchFrame,
    chains: Vec<Vec<PathCurve>>,
    direction: [f64; 3],
    around: &[&K::Shape],
) -> Vec<Vec<PathCurve>> {
    let mut bounds: Option<BoundingBox> = None;
    for shape in around {
        if let Some(b) = ctx.kernel.bounding_box(shape).ok().flatten() {
            bounds = Some(bounds.map_or(b, |a| a.union(&b)));
        }
    }
    let Some(bounds) = bounds else {
        return chains;
    };
    let pieces: Vec<PathCurve> = chains.iter().flatten().cloned().collect();
    let mut reach = KernelReach {
        kernel: ctx.kernel,
        feature: ctx.uid,
        frame,
        targets: around,
        direction,
        length: sweep_length(ctx.kernel, around, &pieces, direction),
    };
    super::tool_curves::extended_chains(chains, direction, &bounds, &mut reach)
}

/// Closer than this (mm), a line or a sweep meets a body.
const MEETS: f64 = 1e-6;

/// [`super::tool_curves::Reach`] measured by the kernel: lines and sweeps
/// `length` both ways along `direction`, against the `targets`.
struct KernelReach<'a, K: Kernel> {
    kernel: &'a K,
    feature: crate::ids::FeatureUid,
    frame: &'a SketchFrame,
    targets: &'a [&'a K::Shape],
    direction: [f64; 3],
    length: f64,
}

impl<K: Kernel> KernelReach<'_, K> {
    fn meets(&self, shape: &K::Shape) -> Option<bool> {
        for target in self.targets {
            let between = self
                .kernel
                .measure_between(
                    &Selection { shape, name: None },
                    &Selection {
                        shape: *target,
                        name: None,
                    },
                )
                .ok()?;
            if between.distance <= MEETS || between.inside {
                return Some(true);
            }
        }
        Some(false)
    }
}

impl<K: Kernel> super::tool_curves::Reach for KernelReach<'_, K> {
    fn line_meets(&mut self, point: [f64; 3]) -> Option<bool> {
        let line = Curve3::Line {
            start: add(point, scale(self.direction, -self.length)),
            end: add(point, scale(self.direction, self.length)),
        };
        let shape = self.kernel.free_curves(&[line]).ok()?;
        self.meets(&shape)
    }

    fn sweep_meets(&mut self, chain: &[PathCurve]) -> Option<bool> {
        let spec = sheet_spec(self.feature, self.frame, self.direction, self.length);
        let sheet = self.kernel.extrude_sheet(&spec, &[chain.to_vec()]).ok()?;
        self.meets(&sheet)
    }
}

/// How far curves are swept each way along `direction` to pass through
/// the shapes' boxes from every point of the curves; past the far side by
/// a quarter and a millimetre, as an extrusion through all. Shapes without
/// a box count as a box 100 mm across about the curves.
pub(crate) fn sweep_length<K: Kernel>(
    kernel: &K,
    around: &[&K::Shape],
    pieces: &[PathCurve],
    direction: [f64; 3],
) -> f64 {
    // Points of each curve, and how far the curve strays from them.
    let mut points: Vec<[f64; 3]> = Vec::new();
    let mut stray: f64 = 0.0;
    for piece in pieces {
        match &piece.curve {
            Curve3::Point(p) => points.push(*p),
            Curve3::Line { start, end } => points.extend([*start, *end]),
            Curve3::Conic {
                center,
                major,
                minor,
                ..
            } => {
                points.push(*center);
                stray = stray.max(major.abs().max(minor.abs()));
            }
            Curve3::BSpline { poles, .. } => points.extend(poles.iter().copied()),
            Curve3::Helix {
                center,
                radius,
                pitch,
                start,
                end,
                ..
            } => {
                points.push(*center);
                let rise = pitch.abs() * (end - start).abs() / std::f64::consts::TAU;
                stray = stray.max(radius.abs() + rise);
            }
        }
    }
    let mut reach: f64 = 0.0;
    let mut boxed = false;
    for shape in around {
        let Some(bounds) = kernel.bounding_box(shape).ok().flatten() else {
            continue;
        };
        boxed = true;
        for corner in bounds.corners() {
            for p in &points {
                reach = reach.max(dot(sub(corner, *p), direction).abs());
            }
        }
    }
    if !boxed {
        reach = 100.0;
    }
    (reach + stray) * 1.25 + 1.0
}

/// Reads F2's earlier tool forms, which kept the offset of an origin plane
/// and the direction of sketch curves inside the reference and left out the
/// body of a face on the feature's own body: the offset and the direction
/// move to the feature, the face gets the feature's body. Runs on a feature
/// definition before it is read.
pub(crate) fn migrate_tool(def: &mut Map<String, Value>) {
    let field = match def.get("type").and_then(Value::as_str) {
        Some("draft") => "plane",
        Some("replace_face") => "target",
        Some("split_body" | "split_face") => "tool",
        _ => return,
    };
    let own_body = def.get("body").cloned();
    let Some(Value::Object(tool)) = def.get_mut(field) else {
        return;
    };
    let (offset, direction) = match tool.get("type").and_then(Value::as_str) {
        Some("origin_plane") => (tool.remove("offset"), None),
        Some("sketch") => (None, tool.remove("direction")),
        Some("face") => {
            if !tool.contains_key("body")
                && let Some(body) = own_body
            {
                tool.insert("body".to_owned(), body);
            }
            (None, None)
        }
        _ => (None, None),
    };
    for (key, value) in [("offset", offset), ("direction", direction)] {
        if let Some(value) = value.filter(|v| !v.is_null()) {
            def.entry(key).or_insert(value);
        }
    }
}

/// The offset parameter of a tool, slot `offset`.
pub(crate) fn map_offset<P, Q, E>(
    offset: &Option<P>,
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Option<Q>, E> {
    offset.as_ref().map(|o| f("offset", o)).transpose()
}

/// Adds the features named in the faces.
pub(crate) fn add_faces<'a>(
    references: &mut References,
    faces: impl IntoIterator<Item = &'a FaceName>,
) {
    for face in faces {
        references.features.extend(face.features());
    }
}

/// The faces are listed once and their features come before the feature.
pub(crate) fn check_faces(
    ctx: &CheckContext<'_>,
    faces: &[FaceName],
    what: &str,
) -> Result<(), String> {
    if faces.is_empty() {
        return Err(format!("no {what} selected"));
    }
    for (i, face) in faces.iter().enumerate() {
        if faces[..i].contains(face) {
            return Err(crate::notice::placed(
                "a face is listed more than once",
                crate::notice::NoticePlace::face(face.to_string()),
                format!("face {face} is listed more than once"),
            ));
        }
        for feature in face.features() {
            ctx.feature(feature).map_err(|e| {
                crate::notice::about_place(
                    crate::notice::NoticePlace::face(face.to_string()),
                    &e.to_string(),
                )
            })?;
        }
    }
    Ok(())
}

/// Checks that every face resolves on the shape and gives the names the
/// kernel gets: each face's own, or that of the face a sketch change
/// renamed it to, with a warning (`renamed.rs`, mitcad#272). A missing
/// face is explained as [`EvalContext::missing_edge`] does for edges.
/// Kernels without face lookup skip the check.
pub(crate) fn require_faces<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: BodyUid,
    shape: &K::Shape,
    faces: &[FaceName],
) -> Result<Vec<FaceName>, String> {
    ctx.faces_on(body, shape, faces)
}

/// Why the body has no such face (mitcad#1612): the person reads "a face
/// no longer exists after Extrude2", the face painted; agents read its
/// name ([`missing_face_said`]).
pub(crate) fn missing_face<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    body: BodyUid,
    face: &FaceName,
) -> String {
    let (said, named) = missing_face_said(ctx, body, face);
    crate::notice::placed(
        said,
        crate::notice::NoticePlace::face(face.to_string()).in_body(&body.to_string()),
        named,
    )
}

/// What the person reads and what agents read, each a whole message
/// (mitcad#1626).
fn missing_face_said<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    body: BodyUid,
    face: &FaceName,
) -> (String, String) {
    let count = |shape: &K::Shape| ctx.kernel.count_faces(shape, face).unwrap_or(0);
    let mut existed = false;
    let mut lost_after = None;
    let mut latest = None;
    for result in ctx.env.history {
        let Some(shape) = result.shape_set(body) else {
            continue;
        };
        latest = Some(shape);
        let present = count(shape) > 0;
        if existed && !present {
            lost_after = Some(result.uid);
        }
        existed = present;
    }
    if let Some(feature) = lost_after {
        let name = ctx.feature_name(feature);
        return (
            format!("a face no longer exists after {name}"),
            format!("face {face} no longer exists after {name}"),
        );
    }
    for feature in face.features() {
        let Some(result) = ctx.env.result_of(feature) else {
            continue;
        };
        let name = ctx.feature_name(feature);
        let (said, state) = match result.status {
            FeatureStatus::Ok => continue,
            FeatureStatus::Failed(_) => (
                format!("a face does not exist because {name} failed"),
                "failed",
            ),
            FeatureStatus::Suppressed => (
                format!("a face does not exist because {name} is suppressed"),
                "is suppressed",
            ),
            FeatureStatus::RolledBack => (
                format!("a face does not exist because {name} is rolled back"),
                "is rolled back",
            ),
        };
        return (
            said,
            format!("face {face} does not exist because {name} {state}"),
        );
    }
    if let Some(whole) =
        latest.and_then(|shape| super::renamed::whole_face_of(ctx.kernel, shape, face))
    {
        return (
            "a face is only a part of a larger face after an earlier change: pick it again"
                .to_owned(),
            format!(
                "the body has no face {face} of its own, only face {whole}, which it was a part \
                 of; pick it again"
            ),
        );
    }
    (
        "the body has no such face".to_owned(),
        format!("the body has no face {face}"),
    )
}

/// How far the preview of an extended tool reaches past its targets' box
/// on every side, as a share of the box's diagonal (mitcad#712), and at
/// least [`EXTENDED_TOOL_MIN_MARGIN`] mm.
pub(crate) const EXTENDED_TOOL_MARGIN: f64 = 0.05;
pub(crate) const EXTENDED_TOOL_MIN_MARGIN: f64 = 1.0;

/// The tools a split or trim cuts with as it extends them, for its preview
/// (mitcad#712, `Evaluate::preview_tool`): with `extend`, each plane or face
/// tool grown along its surface as the operation grows it
/// ([`Kernel::extended_tool`]), and sketch curves swept through the
/// targets (open ones as Extend lengthened them, mitcad#4509), clipped to
/// the targets' box a little enlarged, all in one shape. None without
/// `extend`, with only body tools, or where the kernel cannot make it: the
/// preview then shows the tool only as it is picked, and the feature
/// itself is not affected.
pub(crate) fn extended_tools<K: Kernel>(
    kernel: &K,
    targets: &[&K::Shape],
    tools: &[&Resolved<K::Shape>],
    extend: bool,
) -> Option<K::Shape> {
    if !extend {
        return None;
    }
    let tools: Vec<&Resolved<K::Shape>> = tools
        .iter()
        .copied()
        .filter(|t| !matches!(t, Resolved::Body { .. }))
        .collect();
    if tools.is_empty() {
        return None;
    }
    let mut bounds: Option<BoundingBox> = None;
    for target in targets {
        if let Some(b) = kernel.bounding_box(target).ok().flatten() {
            bounds = Some(bounds.map_or(b, |a| a.union(&b)));
        }
    }
    let bounds = grown(bounds?);
    let mut shapes: Vec<K::Shape> = tools
        .iter()
        .filter_map(|t| kernel.extended_tool(&t.input(), extend, &bounds).ok())
        .collect();
    match shapes.len() {
        0 => None,
        1 => shapes.pop(),
        _ => kernel.compound(&shapes).ok(),
    }
}

/// The box grown by the preview's margin on every side.
fn grown(bounds: BoundingBox) -> BoundingBox {
    let diagonal = (0..3)
        .map(|i| (bounds.max[i] - bounds.min[i]).powi(2))
        .sum::<f64>()
        .sqrt();
    let margin = (diagonal * EXTENDED_TOOL_MARGIN).max(EXTENDED_TOOL_MIN_MARGIN);
    BoundingBox {
        min: bounds.min.map(|v| v - margin),
        max: bounds.max.map(|v| v + margin),
    }
}
