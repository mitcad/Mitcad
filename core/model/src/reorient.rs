// SPDX-License-Identifier: MIT
//! Reorient Design (mitcad#502): the whole design turned by a multiple of
//! 90 degrees about the origin's X, Y or Z axis, as a rewrite of its
//! definition rather than a move of its bodies.
//!
//! A [`Turn`] is such a rotation: a signed permutation of the axes, so a
//! turned vector's components are the vector's own, some negated, and
//! nothing is rounded. Every component the design can change (all but
//! those linked from other files) turns in its own coordinates, so that
//! its origin planes are where the turned design wants them:
//!
//! - references to the origin's planes and axes become their turned
//!   counterparts ([`Turn::reference`]): the origin datum that the turn
//!   takes them onto, frame and sense included, or else the fixed plane
//!   or axis there (XY turned 90 degrees about X faces -Y: the fixed
//!   plane with normal -Y and x along +X);
//! - fixed planes, axes, points, paths and the other positions and
//!   directions definitions keep in the component's coordinates turn with
//!   it ([`turn_definition`]);
//! - a sketch keeps its plane where the turn takes an origin plane onto
//!   one, with its own frame ([`crate::features::sketch::FrameDef`]) set so
//!   that its geometry turns with the design, not mirrored;
//! - occurrences' placements are turned in both coordinates they join
//!   (`R · T · R⁻¹`; an occurrence of a linked component `R · T`).
//!
//! What builds from these follows by itself: construction geometry,
//! features on faces and edges (by topological name, which the turn keeps)
//! and the occurrences' placements by joints.

use std::collections::{BTreeMap, BTreeSet};

use crate::assembly::Assembly;
use crate::datum::{Datum, OriginDatum, Vec3};
use crate::def_json::{edit_def, from_json, marked, walk_references};
use crate::document::AnalysisDef;
use crate::features::construction::{AxisDefinition, PlaneDefinition, PointDefinition};
use crate::features::geom_ref::{GeomRef, PathRef, to_turned_value};
use crate::features::joint::{FrameOverride, JointOrigin};
use crate::features::moves::MoveSpec;
use crate::features::scale::ScaleSpec;
use crate::features::{
    FeatureDef, FrameDef, HolePlacement, OccurrencePath, SketchDef, SketchPlane,
};
use crate::ids::{BodyUid, ComponentUid, FeatureUid};
use crate::links::OccurrenceLinkExt;
use crate::parameters::ParamId;
use crate::profile::SketchFrame;
use crate::render_settings::{LightSpace, RenderSettings};
use crate::topo::{EdgeName, FaceName, RoleKey, TopoName, VertexName};
use crate::transform::Transform;

/// A rotation by a multiple of 90 degrees about the origin: the turned
/// vector's component `r` is `sign[r] · v[from[r]]` (see the module
/// documentation).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Turn {
    from: [usize; 3],
    sign: [bool; 3],
}

/// The origin axes as [`Turn::about`] takes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnAxis {
    X,
    Y,
    Z,
}

impl TurnAxis {
    pub fn parse(id: &str) -> Option<Self> {
        match id {
            "x" => Some(Self::X),
            "y" => Some(Self::Y),
            "z" => Some(Self::Z),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::X => "X",
            Self::Y => "Y",
            Self::Z => "Z",
        }
    }
}

impl Turn {
    pub const IDENTITY: Self = Self {
        from: [0, 1, 2],
        sign: [false; 3],
    };

    /// `quarters` quarter turns about the axis, right-handed
    /// (counter-clockwise looking against the axis).
    pub fn about(axis: TurnAxis, quarters: u32) -> Self {
        // One quarter turn: about X, y → z and z → -y.
        let quarter = match axis {
            TurnAxis::X => Self {
                from: [0, 2, 1],
                sign: [false, true, false],
            },
            TurnAxis::Y => Self {
                from: [2, 1, 0],
                sign: [false, false, true],
            },
            TurnAxis::Z => Self {
                from: [1, 0, 2],
                sign: [true, false, false],
            },
        };
        (0..quarters % 4).fold(Self::IDENTITY, |turn, _| quarter.after(&turn))
    }

    /// The turn that takes an origin plane's frame onto XY's (x onto +X,
    /// y onto +Y, the normal onto +Z): XZ by a quarter turn about X, YZ by
    /// three about Y. None for an axis or the origin point.
    pub fn plane_onto_xy(plane: OriginDatum) -> Option<Self> {
        match plane {
            OriginDatum::Xy => Some(Self::IDENTITY),
            OriginDatum::Xz => Some(Self::about(TurnAxis::X, 1)),
            OriginDatum::Yz => Some(Self::about(TurnAxis::Y, 3)),
            _ => None,
        }
    }

    pub fn is_identity(&self) -> bool {
        *self == Self::IDENTITY
    }

    /// The turn that applies `first`, then this one.
    pub fn after(&self, first: &Turn) -> Turn {
        Turn {
            from: std::array::from_fn(|r| first.from[self.from[r]]),
            sign: std::array::from_fn(|r| self.sign[r] != first.sign[self.from[r]]),
        }
    }

    pub fn inverse(&self) -> Turn {
        let mut inverse = Self::IDENTITY;
        for r in 0..3 {
            inverse.from[self.from[r]] = r;
            inverse.sign[self.from[r]] = self.sign[r];
        }
        inverse
    }

    /// The turned vector or point, exactly (a zero stays +0).
    pub fn vector(&self, v: Vec3) -> Vec3 {
        std::array::from_fn(|r| {
            let value = v[self.from[r]];
            (if self.sign[r] { -value } else { value }) + 0.0
        })
    }

    /// The rows of the rotation matrix, entries 0 and ±1.
    pub fn matrix(&self) -> [[f64; 3]; 3] {
        std::array::from_fn(|r| {
            std::array::from_fn(|c| {
                if self.from[r] != c {
                    0.0
                } else if self.sign[r] {
                    -1.0
                } else {
                    1.0
                }
            })
        })
    }

    pub fn transform(&self) -> Transform {
        Transform {
            linear: self.matrix(),
            translation: [0.0; 3],
        }
    }

    /// `this · t`: a transform into turned coordinates from unturned ones.
    pub fn before(&self, t: &Transform) -> Transform {
        Transform {
            linear: std::array::from_fn(|r| self.turned_row(t, r)),
            translation: self.vector(t.translation),
        }
    }

    /// `t · this⁻¹`: a transform out of turned coordinates into unturned
    /// ones.
    pub fn undone_before(&self, t: &Transform) -> Transform {
        // Column c of t · R⁻¹ is t's column from[c] (R⁻¹ eᶜ = ±e_from[c]).
        let linear = std::array::from_fn(|r| {
            std::array::from_fn(|c| {
                let value = t.linear[r][self.from[c]];
                (if self.sign[c] { -value } else { value }) + 0.0
            })
        });
        Transform {
            linear,
            translation: t.translation,
        }
    }

    /// `this · t · this⁻¹`: a transform within coordinates that both turn.
    pub fn conjugate(&self, t: &Transform) -> Transform {
        self.undone_before(&self.before(t))
    }

    // Row r of this · t's linear part.
    fn turned_row(&self, t: &Transform, r: usize) -> [f64; 3] {
        let row = t.linear[self.from[r]];
        row.map(|value| (if self.sign[r] { -value } else { value }) + 0.0)
    }

    /// The turned sketch frame.
    pub fn frame(&self, frame: &SketchFrame) -> SketchFrame {
        SketchFrame {
            origin: self.vector(frame.origin),
            x_axis: self.vector(frame.x_axis),
            y_axis: self.vector(frame.y_axis),
        }
    }

    /// The turned counterpart of a reference: an origin plane or axis
    /// becomes the origin datum the turn takes it onto, frame and sense
    /// included, else the fixed plane or axis there; fixed geometry turns;
    /// references to features, bodies and sketches stay (what they name
    /// turns with the design).
    pub fn reference(&self, reference: &GeomRef) -> GeomRef {
        match reference {
            GeomRef::Origin(origin) => match origin.datum() {
                Datum::Plane(plane) => {
                    let (x, y) = (self.vector(plane.x_axis), self.vector(plane.y_axis));
                    match origin_plane_with(x, y) {
                        Some(turned) => GeomRef::Origin(turned),
                        None => GeomRef::FixedPlane {
                            origin: [0.0; 3],
                            normal: mitcad_vec3::cross(x, y),
                            x_axis: Some(x),
                        },
                    }
                }
                Datum::Axis(axis) => {
                    let direction = self.vector(axis.direction);
                    match origin_axis_along(direction) {
                        Some(turned) => GeomRef::Origin(turned),
                        None => GeomRef::FixedAxis {
                            origin: [0.0; 3],
                            direction,
                        },
                    }
                }
                Datum::Point(_) => reference.clone(),
            },
            GeomRef::FixedPlane {
                origin,
                normal,
                x_axis,
            } => {
                // Without an x axis the plane's frame would follow the
                // model axes, which the turn does not move: keep the one
                // it has.
                let x = x_axis.unwrap_or_else(|| {
                    mitcad_vec3::unit(*normal)
                        .map(mitcad_model_base::internal::datum::default_x_axis)
                        .unwrap_or([1.0, 0.0, 0.0])
                });
                GeomRef::FixedPlane {
                    origin: self.vector(*origin),
                    normal: self.vector(*normal),
                    x_axis: Some(self.vector(x)),
                }
            }
            GeomRef::FixedAxis { origin, direction } => GeomRef::FixedAxis {
                origin: self.vector(*origin),
                direction: self.vector(*direction),
            },
            GeomRef::FixedPoint(point) => GeomRef::FixedPoint(self.vector(*point)),
            GeomRef::Datum(_)
            | GeomRef::Face { .. }
            | GeomRef::Edge { .. }
            | GeomRef::Vertex { .. }
            | GeomRef::Body(_)
            | GeomRef::SketchCurves { .. }
            | GeomRef::SketchPoint { .. }
            | GeomRef::Mount { .. }
            | GeomRef::FeatureCurve(_) => reference.clone(),
        }
    }

    /// The turned counterpart of a path: fixed lines, helices and curves turn,
    /// edges, sketch curves and intersection curves (mitcad#1405) stay.
    pub fn path(&self, path: &PathRef) -> PathRef {
        match path {
            PathRef::Line { start, end } => PathRef::Line {
                start: self.vector(*start),
                end: self.vector(*end),
            },
            PathRef::Helix(helix) => {
                let mut turned = helix.clone();
                turned.center = self.vector(helix.center);
                turned.axis = self.vector(helix.axis);
                turned.x_axis = self.vector(helix.x_axis);
                PathRef::Helix(turned)
            }
            // Fixed curves (mitcad#548): their points and directions.
            PathRef::Fixed(curves) => PathRef::Fixed(
                curves
                    .iter()
                    .map(|c| c.mapped(&|v| self.vector(v)))
                    .collect(),
            ),
            // The points that pick free edges of the path (mitcad#2820).
            PathRef::Edges {
                body,
                edges,
                openings,
            } => PathRef::Edges {
                body: *body,
                edges: edges.clone(),
                openings: openings
                    .iter()
                    .map(|o| {
                        let mut turned = o.clone();
                        turned.at.iter_mut().for_each(|p| *p = self.vector(*p));
                        turned
                    })
                    .collect(),
            },
            PathRef::SketchCurve { .. }
            | PathRef::SketchCurves { .. }
            | PathRef::FeatureCurve(_)
            | PathRef::Spatial(_) => path.clone(),
        }
    }
}

/// What a rewrite needs besides the turn: which components turn (all but
/// those linked from other files) and the assembly, for the components
/// that occurrence paths end in.
pub(crate) struct Turned<'a> {
    pub turn: Turn,
    pub turned: &'a BTreeSet<ComponentUid>,
    pub assembly: &'a Assembly,
}

impl Turned<'_> {
    /// The turn of a component's coordinates: none for a linked one.
    pub fn of(&self, component: ComponentUid) -> Turn {
        if self.turned.contains(&component) {
            self.turn
        } else {
            Turn::IDENTITY
        }
    }

    /// A transform from `from`'s coordinates into `into`'s, both as they
    /// turn: `Q_into · t · Q_from⁻¹`.
    pub fn between(&self, from: ComponentUid, into: ComponentUid, t: &Transform) -> Transform {
        self.of(into).before(&self.of(from).undone_before(t))
    }

    /// An occurrence's placement of `component` in `parent`.
    pub fn placed_in(
        &self,
        parent: ComponentUid,
        component: ComponentUid,
        t: &Transform,
    ) -> Transform {
        self.between(component, parent, t)
    }

    /// The component an occurrence path from `component` ends in.
    fn end(&self, component: ComponentUid, path: &OccurrencePath) -> Result<ComponentUid, String> {
        crate::joints::path_component(self.assembly, component, &path.0)
    }
}

/// A definition of a feature of `component` (a turned one) as it is in
/// the turned design, with the model parameters whose sign the turn
/// changes (a Move's x, y or z that now runs along a negative axis).
pub(crate) fn turn_definition(
    def: &FeatureDef,
    component: ComponentUid,
    ctx: &Turned<'_>,
) -> Result<(FeatureDef, Vec<ParamId>), String> {
    // A base feature holds bodies and no references: a Move after it turns
    // them (`document/reorient.rs`).
    if matches!(def, FeatureDef::Base(_)) {
        return Ok((def.clone(), Vec::new()));
    }
    // Every reference and path, wherever it is, through its JSON form
    // (`geom_ref::to_turned_value`); parameters ride along as markers.
    let (marked, slots) = marked(def);
    let value = to_turned_value(&marked, ctx.turn).map_err(|e| e.to_string())?;
    let mut out = from_json(value, &slots)?;
    let mut negated = Vec::new();
    turn_fields(&mut out, def, component, ctx, &mut negated)?;
    Ok((out, negated))
}

/// The positions, directions and transforms definitions keep outside
/// references, and the references into components that do not turn.
fn turn_fields(
    out: &mut FeatureDef,
    def: &FeatureDef,
    component: ComponentUid,
    ctx: &Turned<'_>,
    negated: &mut Vec<ParamId>,
) -> Result<(), String> {
    let turn = ctx.turn;
    let v = |p: &mut Vec3| *p = turn.vector(*p);
    let some = |p: &mut Option<Vec3>| {
        if let Some(p) = p {
            *p = turn.vector(*p);
        }
    };
    let openings = |o: &mut Vec<crate::features::sheet_edges::OpeningEdgesRef>| {
        for opening in o {
            opening.at.iter_mut().for_each(|p| *p = turn.vector(*p));
        }
    };
    match out {
        FeatureDef::Sketch(sketch) => {
            turn_sketch_plane(sketch, turn);
            // The points that pick projected open edges of surfaces
            // (mitcad#4138), in the coordinates of the edge's body, as a
            // Blend Curve's free edge ends.
            for projection in sketch
                .projections
                .iter_mut()
                .chain(sketch.unlinked_projections.iter_mut())
            {
                let crate::sketch::ProjectionSource::FreeEdge(free) = &mut projection.source else {
                    continue;
                };
                let turn = match &projection.link {
                    Some(link) => ctx.of(link.source_component(ctx.assembly)?),
                    None => turn,
                };
                free.at = turn.vector(free.at);
            }
        }
        // A 3D sketch's support keeps its placed frame the same way
        // (mitcad#2465): turned, it is carried onto the turned face as the
        // turned frame.
        // On an origin plane it goes onto the turned plane with the own
        // frame that turns its points with the design, as a planar sketch
        // (mitcad#5038: before, its points stayed where they were).
        FeatureDef::SpatialSketch(sketch) => {
            let linked = sketch.planar.plane_link.is_some();
            turn_plane_and_frame(&mut sketch.support, &mut sketch.frame, linked, turn);
            // Its Mirrors' and patterns' planes, directions and axes
            // (mitcad#5038): references kept in their JSON form, turned as
            // the body commands' typed ones are.
            turn_pattern_refs(sketch, turn)?;
        }
        FeatureDef::Move(m) => turn_move(&mut m.transform, turn, negated),
        FeatureDef::MoveOccurrence(m) => turn_move(&mut m.transform, turn, negated),
        // A Move Face's motion turns as a Move's (mitcad#1937).
        FeatureDef::MoveFace(m) => turn_move(&mut m.transform, turn, negated),
        FeatureDef::Scale(scale) => {
            if let ScaleSpec::NonUniform { x, y, z } = &mut scale.scale {
                // Factors along the axes: each goes with its axis.
                let old = [*x, *y, *z];
                let [a, b, c] = std::array::from_fn(|r| old[turn.from[r]]);
                (*x, *y, *z) = (a, b, c);
            }
        }
        FeatureDef::CapturePosition(capture) => {
            for position in &mut capture.positions {
                let placed = ctx
                    .assembly
                    .occurrence(position.occurrence)
                    .map(|o| o.component)
                    .ok_or_else(|| format!("occurrence {} does not exist", position.occurrence))?;
                position.transform = ctx.placed_in(component, placed, &position.transform);
            }
        }
        FeatureDef::BodyTransfer(transfer) => {
            if let Some(t) = &mut transfer.transform {
                let source = transfer.link.source_component(ctx.assembly)?;
                *t = ctx.between(source, component, t);
            }
        }
        FeatureDef::AsBuiltJoint(joint) => {
            if let Some(relative) = &mut joint.relative {
                let a = ctx.end(component, &joint.a)?;
                let b = ctx.end(component, &joint.b)?;
                *relative = ctx.between(a, b, relative);
            }
        }
        // A rigid group's recorded placements (mitcad#2946), as an as-built
        // joint's.
        FeatureDef::RigidGroup(group) => {
            if let (Some(relative), Some((first, rest))) =
                (&mut group.relative, group.occurrences.split_first())
            {
                let b = ctx.end(component, first)?;
                for (t, member) in relative.iter_mut().zip(rest) {
                    let a = ctx.end(component, member)?;
                    *t = ctx.between(a, b, t);
                }
            }
        }
        FeatureDef::JointOrigin(origin) => {
            if let Some(o) = &mut origin.frame_override {
                turn_override(o, turn);
            }
        }
        FeatureDef::ConstructionPlane(plane) => {
            // (A flange-wall plane's stored frame too, mitcad#1776.)
            if let PlaneDefinition::Fixed {
                origin,
                x_axis,
                y_axis,
            }
            | PlaneDefinition::FlangeWall {
                origin,
                x_axis,
                y_axis,
            } = &mut plane.definition
            {
                v(origin);
                v(x_axis);
                v(y_axis);
            }
        }
        FeatureDef::ConstructionAxis(axis) => {
            if let AxisDefinition::Fixed { origin, direction } = &mut axis.definition {
                v(origin);
                v(direction);
            }
        }
        FeatureDef::ConstructionPoint(point) => match &mut point.definition {
            PointDefinition::Fixed { point } => v(point),
            // A point offset from a face (mitcad#3953): the picked point
            // and the placement's sides.
            PointDefinition::FaceOffset { at, near, .. } => {
                some(near);
                if let Some(at) = at {
                    some(&mut at.near);
                    some(&mut at.align_side);
                }
            }
            // Coordinates along the component's own axes go with them, as
            // a Move's X, Y and Z (`turn_move`).
            PointDefinition::Coordinates {
                frame: GeomRef::Origin(OriginDatum::Origin),
                x,
                y,
                z,
            } => {
                let old = [*x, *y, *z];
                let new: [ParamId; 3] = std::array::from_fn(|r| old[turn.from[r]]);
                negated.extend((0..3).filter(|&r| turn.sign[r]).map(|r| new[r]));
                (*x, *y, *z) = (new[0], new[1], new[2]);
            }
            _ => {}
        },
        FeatureDef::Hole(hole) => match &mut hole.placement {
            HolePlacement::Face { points, .. } | HolePlacement::Plane { points, .. } => {
                points.iter_mut().for_each(v);
            }
            HolePlacement::CylinderOffset { toward, .. } => v(toward),
            HolePlacement::FaceOffsets { .. }
            | HolePlacement::SketchPoints { .. }
            | HolePlacement::At { .. } => {}
        },
        FeatureDef::Boss(boss) => {
            v(&mut boss.point);
            some(&mut boss.direction);
        }
        FeatureDef::SnapFit(snap) => {
            v(&mut snap.point);
            some(&mut snap.direction);
            some(&mut snap.hook);
        }
        FeatureDef::Rest(rest) => {
            v(&mut rest.point);
            some(&mut rest.direction);
            some(&mut rest.along);
        }
        FeatureDef::BoundaryFill(fill) => fill.cells.iter_mut().for_each(v),
        FeatureDef::BoundarySurface(surface) => {
            for side in surface
                .boundary
                .iter_mut()
                .chain(&mut surface.u)
                .chain(&mut surface.v)
            {
                some(&mut side.point);
                openings(&mut side.openings);
            }
        }
        FeatureDef::BlendSurface(blend) => {
            openings(&mut blend.from.openings);
            openings(&mut blend.to.openings);
        }
        FeatureDef::ExtendSurface(extend) => openings(&mut extend.openings),
        FeatureDef::MatchSurface(surface) => openings(&mut surface.openings),
        FeatureDef::RuledSurface(ruled) => {
            openings(&mut ruled.openings);
            some(&mut ruled.direction);
        }
        FeatureDef::Patch(patch) => {
            if let Some(boundary) = &mut patch.boundary {
                boundary.points.iter_mut().for_each(v);
                openings(&mut boundary.openings);
            }
        }
        FeatureDef::TrimSurface(trim) => {
            some(&mut trim.direction);
            trim.keep.iter_mut().for_each(v);
        }
        FeatureDef::SplitBody(split) => {
            some(&mut split.direction);
            // The points that keep pieces (mitcad#2504); a side of the
            // plane turns with the plane.
            for keep in &mut split.keep {
                use crate::features::split_body::KeepPiece;
                if let KeepPiece::Point(p) | KeepPiece::On { point: p, .. } = keep {
                    v(p);
                }
            }
        }
        FeatureDef::SplitFace(split) => some(&mut split.direction),
        // A loft's constant binormal frame along its centre line (mitcad#543).
        FeatureDef::Loft(loft) => {
            if let Some(crate::features::sweep::SweepFrame::ConstantBinormal { binormal }) =
                &mut loft.frame
            {
                v(binormal);
            }
            // The points that pick a section's free edges (mitcad#2395).
            for section in &mut loft.sections {
                if let crate::features::LoftSectionDef::Edges {
                    openings: picked, ..
                } = section
                {
                    openings(picked);
                }
            }
        }
        FeatureDef::Sweep(sweep) => {
            some(&mut sweep.binormal);
            // A constant binormal frame (mitcad#539).
            if let Some(crate::features::sweep::SweepFrame::ConstantBinormal { binormal }) =
                &mut sweep.frame
            {
                v(binormal);
            }
            // Fixed curves (mitcad#548).
            for curve in &mut sweep.fixed_curves {
                *curve = curve.mapped(&|p| turn.vector(p));
            }
        }
        // An extrusion's own direction (mitcad#539).
        FeatureDef::Extrude(extrude) => some(&mut extrude.direction),
        // A dogbone's tool axis, the component's Z without one (mitcad#1011).
        FeatureDef::Dogbone(dogbone) => {
            let axis = dogbone
                .axis
                .unwrap_or(crate::features::dogbone::DEFAULT_AXIS);
            dogbone.axis = Some(turn.vector(axis));
        }
        // A Flex item's nodes: where they are (mitcad#1713).
        FeatureDef::Flex(flex) => {
            for node in &mut flex.nodes {
                v(&mut node.at);
            }
        }
        // An Isoparametric Curve's At Point point (mitcad#2571), in the
        // coordinates of its face's body: the feature's component, or with
        // a link (mitcad#2554) the linked component, which turns unless it
        // is linked from another file.
        FeatureDef::IsoparametricCurve(iso) => {
            if let Some(point) = &mut iso.point {
                let link = match &iso.face {
                    GeomRef::Face { body, .. } => iso.links.get(body),
                    _ => None,
                };
                let turn = match link {
                    Some(link) => ctx.of(link.source_component(ctx.assembly)?),
                    None => turn,
                };
                *point = turn.vector(*point);
            }
        }
        // A Curve on Face's fit points (mitcad#3532), in the coordinates of
        // its face's body: the feature's component, or with a link the
        // linked component, which turns unless it is linked from another
        // file (as an Isoparametric Curve's point).
        FeatureDef::CurveOnFace(curve) => {
            let own = turn;
            let link = match &curve.face {
                GeomRef::Face { body, .. } => curve.links.get(body),
                _ => None,
            };
            let turn = match link {
                Some(link) => ctx.of(link.source_component(ctx.assembly)?),
                None => turn,
            };
            for point in &mut curve.points {
                *point = turn.vector(*point);
            }
            // The run a held end is on (mitcad#8128), in the coordinates of
            // its curve feature's component.
            for end in [&mut curve.start, &mut curve.end] {
                let Some(feature) = end.run_feature() else {
                    continue;
                };
                let turn = match curve.datum_links.get(&feature) {
                    Some(link) => ctx.of(link.source_component(ctx.assembly)?),
                    None => own,
                };
                for point in end.run.iter_mut().flat_map(|run| run.points_mut()) {
                    *point = turn.vector(*point);
                }
            }
        }
        // The point that keeps one run of an Intersection or Projected Curve
        // (mitcad#6788).
        FeatureDef::IntersectionCurve(curve) => some(&mut curve.keep),
        // The points that pick a Blend Curve's free edge ends (mitcad#4096),
        // in the coordinates of the edge's body, as a Curve on Face's.
        FeatureDef::BlendCurve(blend) => {
            for end in [&mut blend.first, &mut blend.second] {
                // The run an end is on (mitcad#8128), in the feature's
                // component.
                for point in end.run.iter_mut().flat_map(|run| run.points_mut()) {
                    *point = turn.vector(*point);
                }
                let crate::features::EndCurve::FreeEdge { body, free_edges } = &mut end.curve
                else {
                    continue;
                };
                let turn = match blend.links.get(body) {
                    Some(link) => ctx.of(link.source_component(ctx.assembly)?),
                    None => turn,
                };
                free_edges.at.iter_mut().for_each(|p| *p = turn.vector(*p));
            }
        }
        _ => {}
    }
    // Joint origins: geometry and frame overrides are in the component
    // their path ends in, which turns unless it is linked.
    let old_origins = match def {
        FeatureDef::Joint(_)
        | FeatureDef::AsBuiltJoint(_)
        | FeatureDef::ConstraintSet(_)
        | FeatureDef::MotionLink(_) => joint_origins(def),
        _ => return Ok(()),
    };
    for (new, old) in joint_origins_mut(out).into_iter().zip(old_origins) {
        if ctx.turned.contains(&ctx.end(component, &old.occurrence)?) {
            if let Some(o) = &mut new.frame_override {
                turn_override(o, turn);
            }
        } else {
            new.geometry = old.geometry;
            new.direction = old.direction;
            new.frame_override = old.frame_override;
        }
    }
    Ok(())
}

/// A frame override's origin and axes (its shift, and its relative parts
/// of mitcad#2286, are along the frame's own axes, which turn with the
/// geometry).
fn turn_override(o: &mut FrameOverride, turn: Turn) {
    for p in [&mut o.origin, &mut o.z_axis, &mut o.x_axis]
        .into_iter()
        .flatten()
    {
        *p = turn.vector(*p);
    }
}

/// A move's motion: a matrix in turned coordinates; values along the axes
/// go with their axes, negated where an axis now runs the other way.
fn turn_move(spec: &mut MoveSpec, turn: Turn, negated: &mut Vec<ParamId>) {
    let mut permute = |x: &mut ParamId, y: &mut ParamId, z: &mut ParamId| {
        let old = [*x, *y, *z];
        let new: [ParamId; 3] = std::array::from_fn(|r| old[turn.from[r]]);
        negated.extend((0..3).filter(|&r| turn.sign[r]).map(|r| new[r]));
        (*x, *y, *z) = (new[0], new[1], new[2]);
    };
    match spec {
        MoveSpec::Free { matrix } => {
            let rows: Vec<Vec<f64>> = matrix.iter().map(|r| r.to_vec()).collect();
            if let Ok(t) = crate::assembly::from_rows(&rows) {
                *matrix = crate::assembly::matrix_rows(&turn.conjugate(&t));
            } else {
                // Not rigid (a file's rounding): the rows turned directly.
                let t = Transform {
                    linear: std::array::from_fn(|r| std::array::from_fn(|c| matrix[r][c])),
                    translation: std::array::from_fn(|r| matrix[r][3]),
                };
                *matrix = crate::assembly::matrix_rows(&turn.conjugate(&t));
            }
        }
        // A free move by values keeps its values (mitcad#4583): its pivot
        // and axes turn, so that they give the turned motion.
        MoveSpec::FreeValues { pivot, axes, .. } => {
            crate::features::moves::free_values_carried(pivot, axes, &turn.transform());
        }
        MoveSpec::TranslateXyz { x, y, z } | MoveSpec::PointToPosition { x, y, z, .. } => {
            permute(x, y, z)
        }
        MoveSpec::TranslateAlong { .. }
        | MoveSpec::Rotate { .. }
        | MoveSpec::PointToPoint { .. }
        | MoveSpec::FrameToFrame { .. } => {}
    }
}

/// A sketch on an origin plane (of its own component): the origin plane
/// the turn takes its plane onto, and the own frame that keeps its
/// geometry turned with the design (in-plane orientation and side). Other
/// planes give their frames when evaluated (the command corrects them); a
/// face sketch's placed frame turns with the design.
fn turn_sketch_plane(sketch: &mut SketchDef, turn: Turn) {
    let linked = sketch.plane_link.is_some();
    turn_plane_and_frame(&mut sketch.plane, &mut sketch.frame, linked, turn);
}

/// [`turn_sketch_plane`] on a plane and an own frame: a planar sketch's,
/// or a 3D sketch's support and own frame (mitcad#5038), whose points are
/// in that frame's coordinates and so turn with it.
fn turn_plane_and_frame(
    plane: &mut SketchPlane,
    own_frame: &mut Option<Box<FrameDef>>,
    linked: bool,
    turn: Turn,
) {
    // The frame a face sketch had when it was placed (mitcad#2409) turns
    // with the design, so that it is carried onto the turned face as the
    // turned frame. Also on another component's face: the frame is in the
    // sketch's coordinates, where that face turns with the design too (its
    // component turned in its own coordinates and the occurrences R·T·R⁻¹,
    // or a linked one placed R·T); left as it was, it would be carried
    // about the line where the old and turned planes meet, off its place.
    if turn_placed_frame(plane, turn) {
        return;
    }
    if linked {
        return;
    }
    let origin = match *plane {
        SketchPlane::Xy => OriginDatum::Xy,
        SketchPlane::Xz => OriginDatum::Xz,
        SketchPlane::Yz => OriginDatum::Yz,
        SketchPlane::Construction(_) | SketchPlane::Face { .. } | SketchPlane::Developed { .. } => {
            return;
        }
    };
    let Datum::Plane(datum_plane) = origin.datum() else {
        return;
    };
    let axes =
        [datum_plane.x_axis, datum_plane.y_axis, datum_plane.normal()].map(|a| turn.vector(a));
    let Some(onto) = origin_plane_facing(axes[2]) else {
        return;
    };
    let Datum::Plane(target) = onto.datum() else {
        return;
    };
    let target_axes = [target.x_axis, target.y_axis, target.normal()];
    // m[i][k]: the turned plane's axis k in the new plane's axis i (0, ±1).
    let m: [[f64; 3]; 3] =
        std::array::from_fn(|i| std::array::from_fn(|k| mitcad_vec3::dot(axes[k], target_axes[i])));
    let apply = |p: Vec3| -> Vec3 {
        std::array::from_fn(|i| {
            (0..3)
                .filter(|&k| m[i][k] != 0.0)
                .map(|k| if m[i][k] > 0.0 { p[k] } else { -p[k] })
                .sum::<f64>()
                + 0.0
        })
    };
    let own = own_frame.as_deref().copied().unwrap_or(FrameDef {
        origin: [0.0; 3],
        x_axis: [1.0, 0.0, 0.0],
        y_axis: [0.0, 1.0, 0.0],
    });
    let frame = FrameDef {
        origin: apply(own.origin),
        x_axis: apply(own.x_axis),
        y_axis: apply(own.y_axis),
    };
    let identity = frame.origin == [0.0; 3]
        && frame.x_axis == [1.0, 0.0, 0.0]
        && frame.y_axis == [0.0, 1.0, 0.0];
    *plane = match onto {
        OriginDatum::Xz => SketchPlane::Xz,
        OriginDatum::Yz => SketchPlane::Yz,
        _ => SketchPlane::Xy,
    };
    *own_frame = (!identity).then(|| Box::new(frame));
}

/// A face plane's placed frame (mitcad#2409) turned with the design;
/// whether the plane had one.
fn turn_placed_frame(plane: &mut SketchPlane, turn: Turn) -> bool {
    let SketchPlane::Face {
        placed: Some(placed),
        ..
    } = plane
    else {
        return false;
    };
    for p in [&mut placed.origin, &mut placed.x_axis, &mut placed.y_axis] {
        *p = turn.vector(*p);
    }
    true
}

/// A 3D sketch's Mirrors' and patterns' references (mitcad#5038), which
/// the sketch keeps as JSON (`SpatialPatternRef::Reference`, read as the
/// body commands read theirs): each read as a reference, turned by
/// [`Turn::reference`] (an origin plane or axis onto the turned one, sense
/// kept, or the fixed plane or axis there) and written back. The sketch's
/// own frame axes (`{"frame": …}`) turn with its frame.
fn turn_pattern_refs(
    sketch: &mut crate::features::SpatialSketchDef,
    turn: Turn,
) -> Result<(), String> {
    use crate::sketch::spatial_pattern::{SpatialPatternKind, SpatialPatternRef};
    let turned = |r: &mut SpatialPatternRef| -> Result<(), String> {
        let SpatialPatternRef::Reference(value) = r else {
            return Ok(());
        };
        let reference: GeomRef = serde_json::from_value(value.clone()).map_err(|e| {
            format!("the plane, direction or axis of a mirror or pattern cannot be read: {e}")
        })?;
        *value = serde_json::to_value(turn.reference(&reference)).map_err(|e| e.to_string())?;
        Ok(())
    };
    for pattern in &mut sketch.patterns {
        match &mut pattern.kind {
            SpatialPatternKind::Mirror { plane } => turned(plane)?,
            SpatialPatternKind::Rectangular { directions } => {
                for d in directions {
                    turned(&mut d.along)?;
                }
            }
            SpatialPatternKind::Circular { axes } => {
                for a in axes {
                    turned(&mut a.axis)?;
                }
            }
        }
    }
    Ok(())
}

/// The joint origins a definition names, in [`joint_origins_mut`]'s order.
fn joint_origins(def: &FeatureDef) -> Vec<JointOrigin> {
    let mut copy = def.clone();
    joint_origins_mut(&mut copy)
        .into_iter()
        .map(|o| o.clone())
        .collect()
}

/// The joint origins a definition names, to change.
fn joint_origins_mut(def: &mut FeatureDef) -> Vec<&mut JointOrigin> {
    match def {
        // With its offsets' references (mitcad#5789).
        FeatureDef::Joint(joint) => joint.origins_mut().collect(),
        // With the slide's line (mitcad#3856).
        FeatureDef::AsBuiltJoint(joint) => joint.origins_mut().collect(),
        FeatureDef::ConstraintSet(set) => set
            .rows
            .iter_mut()
            .flat_map(|row| {
                [
                    Some(&mut row.a),
                    row.a2.as_mut(),
                    Some(&mut row.b),
                    row.b2.as_mut(),
                ]
                .into_iter()
                .flatten()
            })
            .collect(),
        FeatureDef::MotionLink(link) => link.coupling.origins_mut(),
        _ => Vec::new(),
    }
}

/// A section analysis's plane, in the component its occurrence ends in.
/// Whether it changed.
pub(crate) fn turn_analysis(def: &mut AnalysisDef, ctx: &Turned<'_>) -> bool {
    match def {
        AnalysisDef::Section(section) => {
            let end = |occurrence: &Option<OccurrencePath>| match occurrence {
                Some(path) => ctx
                    .end(ComponentUid::ROOT, path)
                    .unwrap_or(ComponentUid::ROOT),
                None => ComponentUid::ROOT,
            };
            let turned = ctx.of(end(&section.occurrence)).reference(&section.plane);
            let mut changed = turned != section.plane;
            section.plane = turned;
            // The axis the plane turns about (mitcad#823), in its own
            // occurrence's component.
            let component = end(&section.axis_occurrence);
            if let Some(axis) = &mut section.axis {
                let turned = ctx.of(component).reference(axis);
                changed |= turned != *axis;
                *axis = turned;
            }
            changed
        }
        // A bed face is a face by its name, which a turn keeps.
        AnalysisDef::Print(_) => false,
        // The pull reference (mitcad#2166), in its occurrence's component
        // as a section's plane: an origin datum or a fixed plane or axis
        // turns with the design.
        AnalysisDef::Draft(draft) => {
            if draft.pull.is_none() {
                // The design's +Z, turned with the design.
                let z = GeomRef::Origin(OriginDatum::Z);
                let turned = ctx.of(ComponentUid::ROOT).reference(&z);
                if turned == z {
                    return false;
                }
                draft.pull = Some(turned);
                return true;
            }
            let Some(pull) = &mut draft.pull else {
                return false;
            };
            let component = match &draft.occurrence {
                Some(path) => ctx
                    .end(ComponentUid::ROOT, path)
                    .unwrap_or(ComponentUid::ROOT),
                None => ComponentUid::ROOT,
            };
            let turned = ctx.of(component).reference(pull);
            let changed = turned != *pull;
            *pull = turned;
            changed
        }
        // The pull reference (mitcad#7292), as Draft Analysis'; without one
        // the check finds the pull by itself.
        AnalysisDef::Manufacturing(check) => {
            let Some(pull) = &mut check.pull else {
                return false;
            };
            let component = match &check.occurrence {
                Some(path) => ctx
                    .end(ComponentUid::ROOT, path)
                    .unwrap_or(ComponentUid::ROOT),
                None => ComponentUid::ROOT,
            };
            let turned = ctx.of(component).reference(pull);
            let changed = turned != *pull;
            *pull = turned;
            changed
        }
        // A cloud by its name, a body and its faces by their names
        // (mitcad#2240): the cloud turns with its component.
        AnalysisDef::PointCloudDeviation(_) => false,
        // Bodies and faces by their names (mitcad#2518), which a turn
        // keeps.
        AnalysisDef::MinRadius(_) => false,
        // Bodies, their faces, edges and vertices by their names and
        // components by their occurrences (mitcad#2519): a turn keeps them.
        AnalysisDef::MinimumDistance(_) => false,
        // A Zebra's direction (mitcad#2517) turns as Draft Analysis' pull.
        AnalysisDef::Zebra(zebra) => {
            if zebra.direction.is_none() {
                let z = GeomRef::Origin(OriginDatum::Z);
                let turned = ctx.of(ComponentUid::ROOT).reference(&z);
                if turned == z {
                    return false;
                }
                zebra.direction = Some(turned);
                return true;
            }
            let Some(direction) = &mut zebra.direction else {
                return false;
            };
            let component = match &zebra.occurrence {
                Some(path) => ctx
                    .end(ComponentUid::ROOT, path)
                    .unwrap_or(ComponentUid::ROOT),
                None => ComponentUid::ROOT,
            };
            let turned = ctx.of(component).reference(direction);
            let changed = turned != *direction;
            *direction = turned;
            changed
        }
        // Bodies and faces by their names (mitcad#2517): nothing turns.
        AnalysisDef::Curvature(_) | AnalysisDef::Isocurve(_) | AnalysisDef::Environment(_) => false,
        // An Accessibility Analysis' direction turns as Draft Analysis'
        // pull, its plane as a section's (mitcad#2638), each in its
        // occurrence's component; the design's +Z when it has neither.
        AnalysisDef::Accessibility(access) => {
            let component = match &access.occurrence {
                Some(path) => ctx
                    .end(ComponentUid::ROOT, path)
                    .unwrap_or(ComponentUid::ROOT),
                None => ComponentUid::ROOT,
            };
            let method = access.method;
            let reference = match method {
                crate::document::AccessMethod::Plane => &mut access.plane,
                crate::document::AccessMethod::Direction => &mut access.direction,
            };
            match reference {
                Some(reference) => {
                    let turned = ctx.of(component).reference(reference);
                    let changed = turned != *reference;
                    *reference = turned;
                    changed
                }
                None if method == crate::document::AccessMethod::Direction => {
                    let z = GeomRef::Origin(OriginDatum::Z);
                    let turned = ctx.of(ComponentUid::ROOT).reference(&z);
                    if turned == z {
                        return false;
                    }
                    access.direction = Some(turned);
                    true
                }
                None => false,
            }
        }
        // Bodies by their uids (mitcad#2664): nothing turns.
        AnalysisDef::Interference(_) => false,
        // Bodies by their uids (mitcad#2639): nothing turns.
        AnalysisDef::Thickness(_) => false,
        // Sketch curves and edges by their ids and names (mitcad#3636): a
        // turn keeps them.
        AnalysisDef::CurvatureComb(_) => false,
        // A Symmetry Check's plane references (mitcad#3867) turn as Draft
        // Analysis' pull, each in its occurrence's component.
        AnalysisDef::Symmetry(symmetry) => {
            let mut changed = false;
            for (i, reference) in symmetry.references.iter_mut().enumerate() {
                let component = match symmetry.occurrences.get(i).and_then(Option::as_ref) {
                    Some(path) => ctx
                        .end(ComponentUid::ROOT, path)
                        .unwrap_or(ComponentUid::ROOT),
                    None => ComponentUid::ROOT,
                };
                let turned = ctx.of(component).reference(reference);
                changed |= turned != *reference;
                *reference = turned;
            }
            changed
        }
        // Bodies and faces by their names (mitcad#5960): nothing turns.
        AnalysisDef::SurfaceType(_) => false,
        // A tolerance stack's direction (mitcad#7237) turns as Draft
        // Analysis' pull; its picks are names, which a turn keeps, and
        // without a direction it is found between them.
        AnalysisDef::ToleranceStack(stack) => {
            let component = match &stack.occurrence {
                Some(path) => ctx
                    .end(ComponentUid::ROOT, path)
                    .unwrap_or(ComponentUid::ROOT),
                None => ComponentUid::ROOT,
            };
            let Some(direction) = &mut stack.direction else {
                return false;
            };
            let turned = ctx.of(component).reference(direction);
            let changed = turned != *direction;
            *direction = turned;
            changed
        }
    }
}

/// A point cloud's placement in its component (mitcad#2240): the points
/// stay as they are, the placement turns with the component's coordinates,
/// so the cloud stays where it was on the turned bodies.
pub(crate) fn turn_point_cloud(cloud: &mut crate::document::PointCloud, ctx: &Turned<'_>) {
    let component = match &cloud.occurrence {
        Some(path) => ctx
            .end(ComponentUid::ROOT, path)
            .unwrap_or(ComponentUid::ROOT),
        None => ComponentUid::ROOT,
    };
    cloud.placement = ctx.of(component).before(&cloud.placement);
}

/// An image reference's plane, in the component its occurrence ends in, as
/// a section analysis's (mitcad#1315): an origin plane becomes the one the
/// turn takes it onto, frame included, so its centre and angle on the plane
/// stay; a fixed plane turns.
pub(crate) fn turn_image_reference(image: &mut crate::document::ImageReference, ctx: &Turned<'_>) {
    let component = match &image.occurrence {
        Some(path) => ctx
            .end(ComponentUid::ROOT, path)
            .unwrap_or(ComponentUid::ROOT),
        None => ComponentUid::ROOT,
    };
    image.plane = ctx.of(component).reference(&image.plane);
}

/// A comment's places (mitcad#1315): a free point (`at`) in its component's
/// coordinates, which turn unless it is linked, and its last known place in
/// the design's. Comments on faces, edges, bodies and the rest follow their
/// targets by name; their places turn too, so that an orphan stays at its
/// target's last place.
pub(crate) fn turn_comment(comment: &mut crate::document::Comment, ctx: &Turned<'_>) {
    if let Some(at) = &mut comment.target.at {
        let component = comment.target.component.unwrap_or(ComponentUid::ROOT);
        *at = ctx.of(component).vector(*at);
    }
    if let Some(place) = &mut comment.place {
        *place = ctx.of(ComponentUid::ROOT).vector(*place);
    }
}

/// The free points and last known places of the Notebook's pins, links and
/// Named Places (mitcad#8137), as a comment's.
pub(crate) fn turn_notebook(notebook: &mut crate::notebook::Notebook, ctx: &Turned<'_>) {
    for target in notebook.targets_mut() {
        if let Some(at) = &mut target.at {
            let component = target.component.unwrap_or(ComponentUid::ROOT);
            *at = ctx.of(component).vector(*at);
        }
    }
    let places = notebook.places.iter_mut().map(|p| &mut p.place);
    let pins = notebook
        .pages
        .iter_mut()
        .filter(|p| p.pin.is_some())
        .filter_map(|p| std::sync::Arc::make_mut(p).pin.as_mut())
        .map(|p| &mut p.place);
    for place in places.chain(pins).flatten() {
        *place = ctx.of(ComponentUid::ROOT).vector(*place);
    }
}

/// The lights placed in the design (not those that follow the camera).
/// Returns how many turned.
pub(crate) fn turn_lights(render: &mut RenderSettings, turn: Turn) -> usize {
    let mut count = 0;
    for light in &mut render.lights {
        if light.space == LightSpace::World {
            light.position = turn.vector(light.position);
            light.direction = turn.vector(light.direction);
            count += 1;
        }
    }
    count
}

/// The shots' cameras (mitcad#2013). Returns how many turned.
pub(crate) fn turn_shots(render: &mut RenderSettings, turn: Turn) -> usize {
    for shot in &mut render.shots {
        shot.eye = turn.vector(shot.eye);
        shot.target = turn.vector(shot.target);
        shot.up = turn.vector(shot.up);
    }
    render.shots.len()
}

/// What split features remember of their pieces: centres of mass in their
/// components' coordinates.
pub(crate) fn turn_split_pieces(
    state: &mut crate::DocState,
    turn: Turn,
    turned: &BTreeSet<ComponentUid>,
) {
    let components: BTreeMap<FeatureUid, ComponentUid> = state
        .features
        .iter()
        .map(|f| (f.uid, f.component))
        .collect();
    for (feature, groups) in &mut state.split_pieces {
        if !components.get(feature).is_some_and(|c| turned.contains(c)) {
            continue;
        }
        let mut changed = (**groups).clone();
        for group in &mut changed {
            for piece in &mut group.pieces {
                piece.centre = turn.vector(piece.centre);
            }
        }
        *groups = std::sync::Arc::new(changed);
    }
}

/// Whether the turn reverses the direction an Emboss counts its Along Axis
/// and Around in, for a wrap about a face's axis along `axis` (mitcad#1315):
/// that direction is the axis made to point towards +Z of the component,
/// else +Y, else +X ([`crate::features::emboss::counted`]), and the turned
/// axis may point the other way about it (a rod along +Z turned to lie
/// along -Y counts along +Y). Its two values are then negated, so that the
/// wrapped profiles stay where the turn takes them.
pub(crate) fn wrap_count_reversed(turn: Turn, axis: Vec3) -> bool {
    use crate::features::emboss::counted;
    let carried = turn.vector(counted(axis));
    let now = counted(turn.vector(axis));
    mitcad_vec3::dot(carried, now) < 0.0
}

/// The origin plane whose frame has exactly these axes.
pub(crate) fn origin_plane_with(x: Vec3, y: Vec3) -> Option<OriginDatum> {
    [OriginDatum::Xy, OriginDatum::Xz, OriginDatum::Yz]
        .into_iter()
        .find(|origin| match origin.datum() {
            Datum::Plane(plane) => plane.x_axis == x && plane.y_axis == y,
            _ => false,
        })
}

/// The origin axis along exactly this direction.
fn origin_axis_along(direction: Vec3) -> Option<OriginDatum> {
    [OriginDatum::X, OriginDatum::Y, OriginDatum::Z]
        .into_iter()
        .find(|origin| match origin.datum() {
            Datum::Axis(axis) => axis.direction == direction,
            _ => false,
        })
}

/// The origin plane that holds a plane through the origin with this
/// (axis-aligned) normal, either way round.
pub(crate) fn origin_plane_facing(normal: Vec3) -> Option<OriginDatum> {
    [OriginDatum::Xy, OriginDatum::Xz, OriginDatum::Yz]
        .into_iter()
        .find(|origin| match origin.datum() {
            Datum::Plane(plane) => {
                let n = plane.normal();
                n == normal || n.map(|v| -v + 0.0) == normal.map(|v| v + 0.0)
            }
            _ => false,
        })
}

/// New numbers of the pieces of split faces (`#k`) and of the edges between
/// the same two faces (`E{…}#k`), which the kernel numbers in a geometric
/// order: a turn changes it, so references to them name other pieces in the
/// turned design until they are renamed (mitcad#537). Keyed by the names as
/// the definitions have them.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct PieceRenames {
    pub faces: BTreeMap<String, FaceName>,
    pub edges: BTreeMap<String, EdgeName>,
}

impl PieceRenames {
    pub fn is_empty(&self) -> bool {
        self.faces.is_empty() && self.edges.is_empty()
    }

    /// The face as it is named after the renames: itself renamed, or the
    /// names in its key (a fillet's face is named after its edge).
    pub fn face(&self, face: &FaceName) -> FaceName {
        if let Some(renamed) = self.faces.get(&face.to_string()) {
            return renamed.clone();
        }
        let key = match &face.key {
            Some(RoleKey::Edge(edge)) => Some(RoleKey::Edge(Box::new(self.edge(edge)))),
            Some(RoleKey::Vertex(vertex)) => Some(RoleKey::Vertex(Box::new(self.vertex(vertex)))),
            // A derived part's face names its source's face, in the source's
            // own names (mitcad#375).
            Some(RoleKey::Face(inner)) if face.role != "part" => {
                Some(RoleKey::Face(Box::new(self.face(inner))))
            }
            other => other.clone(),
        };
        FaceName {
            key,
            ..face.clone()
        }
    }

    pub fn edge(&self, edge: &EdgeName) -> EdgeName {
        if let Some(renamed) = self.edges.get(&edge.to_string()) {
            return renamed.clone();
        }
        let [a, b] = edge.faces();
        let renamed = EdgeName::new(self.face(a), self.face(b));
        match edge.index {
            Some(k) => renamed.with_index(k),
            None => renamed,
        }
    }

    pub fn vertex(&self, vertex: &VertexName) -> VertexName {
        let faces = vertex.faces().iter().map(|f| self.face(f));
        match VertexName::new(faces) {
            Some(renamed) => match vertex.index {
                Some(k) => renamed.with_index(k),
                None => renamed,
            },
            None => vertex.clone(),
        }
    }

    /// The renamed text of a topological name; None for text that is no
    /// name or a name the renames leave as it is.
    fn text(&self, text: &str) -> Option<String> {
        if !text.contains(':') {
            return None;
        }
        let renamed = match text.parse::<TopoName>().ok()? {
            TopoName::Face(face) => self.face(&face).to_string(),
            TopoName::Edge(edge) => self.edge(&edge).to_string(),
            TopoName::Vertex(vertex) => self.vertex(&vertex).to_string(),
        };
        (renamed != text).then_some(renamed)
    }
}

/// Every reference of a definition's JSON form, for `visit` to read or
/// change; the definition back when it changed one.
fn visit_strings(
    def: &FeatureDef,
    visit: &mut dyn FnMut(&mut String) -> bool,
) -> Result<Option<FeatureDef>, String> {
    // A base feature holds bodies and no references.
    if matches!(def, FeatureDef::Base(_)) {
        return Ok(None);
    }
    edit_def(def, &mut |value| walk_references(value, visit))
}

/// The names a definition refers to that a geometric order numbers: faces
/// that are pieces of split faces, on their own or in edges and vertices,
/// and edges numbered among those between the same faces; with the bodies
/// it names.
pub(crate) fn numbered_names(def: &FeatureDef) -> (Vec<TopoName>, Vec<BodyUid>) {
    let mut names = Vec::new();
    let mut bodies = Vec::new();
    let _ = visit_strings(def, &mut |text| {
        if let Ok(body) = text.parse::<BodyUid>() {
            if !bodies.contains(&body) {
                bodies.push(body);
            }
        } else if text.contains('#')
            && text.contains(':')
            && let Ok(name) = text.parse::<TopoName>()
        {
            let numbered = match &name {
                TopoName::Face(face) => !face.split.is_empty(),
                TopoName::Edge(edge) => {
                    edge.index.is_some() || edge.faces().iter().any(|f| !f.split.is_empty())
                }
                TopoName::Vertex(vertex) => vertex.faces().iter().any(|f| !f.split.is_empty()),
            };
            if numbered && !names.contains(&name) {
                names.push(name);
            }
        }
        false
    });
    if names.is_empty() {
        bodies.clear();
    }
    (names, bodies)
}

/// The definition with the renames applied to every name it refers to;
/// None when it names nothing they rename.
pub(crate) fn rename_pieces(
    def: &FeatureDef,
    renames: &PieceRenames,
) -> Result<Option<FeatureDef>, String> {
    if renames.is_empty() {
        return Ok(None);
    }
    visit_strings(def, &mut |text| match renames.text(text) {
        Some(renamed) => {
            *text = renamed;
            true
        }
        None => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quarter_turns_follow_the_right_hand_rule() {
        let x = Turn::about(TurnAxis::X, 1);
        assert_eq!(x.vector([1.0, 2.0, 3.0]), [1.0, -3.0, 2.0]);
        let y = Turn::about(TurnAxis::Y, 1);
        assert_eq!(y.vector([1.0, 2.0, 3.0]), [3.0, 2.0, -1.0]);
        let z = Turn::about(TurnAxis::Z, 1);
        assert_eq!(z.vector([1.0, 2.0, 3.0]), [-2.0, 1.0, 3.0]);
        for axis in [TurnAxis::X, TurnAxis::Y, TurnAxis::Z] {
            assert_eq!(Turn::about(axis, 4), Turn::IDENTITY);
            assert_eq!(Turn::about(axis, 3), Turn::about(axis, 1).inverse());
            let two = Turn::about(axis, 2);
            assert_eq!(two.after(&two), Turn::IDENTITY);
            // The matrix is the rotation's.
            let angle = std::f64::consts::FRAC_PI_2;
            let direction = match axis {
                TurnAxis::X => [1.0, 0.0, 0.0],
                TurnAxis::Y => [0.0, 1.0, 0.0],
                TurnAxis::Z => [0.0, 0.0, 1.0],
            };
            let exact = Transform::rotation([0.0; 3], direction, angle).unwrap();
            let turn = Turn::about(axis, 1).matrix();
            for (exact, turn) in exact.linear.iter().flatten().zip(turn.iter().flatten()) {
                assert!((exact - turn).abs() < 1e-15);
            }
        }
    }

    #[test]
    fn transforms_turn_in_both_coordinates() {
        let turn = Turn::about(TurnAxis::X, 1);
        let t = Transform::rotation([5.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.3).unwrap();
        let conjugated = turn.conjugate(&t);
        let p = [1.0, 2.0, 3.0];
        let expected = turn.vector(t.apply_point(turn.inverse().vector(p)));
        let got = conjugated.apply_point(p);
        for i in 0..3 {
            assert!((expected[i] - got[i]).abs() < 1e-12, "{expected:?} {got:?}");
        }
        let before = turn.before(&t).apply_point(p);
        let expected = turn.vector(t.apply_point(p));
        assert_eq!(before, expected);
    }

    #[test]
    fn origin_planes_become_their_turned_counterparts() {
        let turn = Turn::about(TurnAxis::X, 1);
        // XZ (normal +Y, y = -Z) turns onto XY exactly.
        assert_eq!(
            turn.reference(&GeomRef::Origin(OriginDatum::Xz)),
            GeomRef::Origin(OriginDatum::Xy)
        );
        // XY faces -Y: a fixed plane with XZ's other side.
        assert_eq!(
            turn.reference(&GeomRef::Origin(OriginDatum::Xy)),
            GeomRef::FixedPlane {
                origin: [0.0; 3],
                normal: [0.0, -1.0, 0.0],
                x_axis: Some([1.0, 0.0, 0.0])
            }
        );
        // The Z axis runs along -Y; Y along +Z.
        assert_eq!(
            turn.reference(&GeomRef::Origin(OriginDatum::Z)),
            GeomRef::FixedAxis {
                origin: [0.0; 3],
                direction: [0.0, -1.0, 0.0]
            }
        );
        assert_eq!(
            turn.reference(&GeomRef::Origin(OriginDatum::Y)),
            GeomRef::Origin(OriginDatum::Z)
        );
        for plane in [OriginDatum::Xy, OriginDatum::Xz, OriginDatum::Yz] {
            let onto = Turn::plane_onto_xy(plane).unwrap();
            assert_eq!(
                onto.reference(&GeomRef::Origin(plane)),
                GeomRef::Origin(OriginDatum::Xy)
            );
        }
    }
}
