// SPDX-License-Identifier: MIT
//! Sketch interop (mitcad#4754): a sketch's curves as drafting entities,
//! and drafting entities as the drawing a sketch's DXF import takes. The
//! shared geometry is `mitcad-geom2d`'s: a sketch solves its curves as
//! [`Curve2`]s, and an entity's [`Outline`] gives its curves as the same.
//!
//! **Into a drawing.** Each curve becomes the drafting entity of its shape
//! ([`kind_of_curve`]): a line, a circle, an arc, an ellipse or an
//! elliptical arc (its longer axis the major one), or a spline by its
//! control points, knots and weights; a lone point a point.
//! [`sketch_clip`] puts them in a clip of the source
//! [`ClipSource::Sketch`], in millimeters, with the sketch's construction
//! curves and center lines on the layer `construction` and the rest on
//! the layer `0`, the layers the sketch's DXF export writes them on
//! (mitcad#1445). PasteClip, `drafting_paste` and `drafting_from_sketch`
//! paste it as any clip: scaled by the units' ratio, a layer the drawing
//! has by that name the drawing's own.
//!
//! **What a piece was** (mitcad#5190). A construction curve or point and a
//! center line carry MitCad's extended data [`SKETCH_APP`] (a 1000 group
//! `construction` or `centerline`, [`SketchRole`]) beside their layer. A
//! paste keeps it, as the drawing's saved form and its DXF do, so that a
//! copy of them taken from the drawing goes back into a sketch as what it
//! was. The mark decides, not the layer: a drawing's own entities on a
//! layer that happens to be named `construction` stay profile geometry, as
//! a user who drew them there means nothing by the name to a sketch.
//!
//! **Into a sketch.** [`clip_drawing`] gives a clip's entities as a
//! [`mitcad_dxf::Drawing`] in millimeters, the form the sketch's own DXF
//! import takes (`mitcad_sketch::dxf::insert_drawing`; the sketch keeps
//! its own DXF reader, `core/dxf`): lines, polylines (their arcs as arcs,
//! their widths dropped), circles, arcs, ellipses, splines (by their
//! control points, or through their fit points), points and texts (their
//! plain text), block references broken into their blocks' entities as
//! they are placed. What a sketch has no place for (hatches, dimensions,
//! leaders, construction lines without end, wipeouts, images, tables and
//! the rest) is left out and counted. Each piece has the [`SketchRole`]
//! of its entity's mark (an entity of a block without one, the block
//! reference's).
//!
//! Only the entities of the clip are read: nothing here walks a space.

use std::f64::consts::{FRAC_PI_2, TAU};

use mitcad_dxf::{
    Drawing, Geometry, Point2, Spline as DxfSpline, Text as DxfText, Units as DxfUnits,
};
use mitcad_geom2d::geometry::{Curve2, P2};

use crate::clipboard::{CLIP_VERSION, Clip, ClipSource};
use crate::entity::{
    Arc, Circle, Color, Common, Ellipse, Entity, EntityKind, Insert, Line, Lineweight, Point,
    Spline,
};
use crate::handle::{Handle, HandleSeed};
use crate::outline::{Outline, spline_curve};
use crate::raw::{Attached, RawGroup, XData};
use crate::tables::Layer;
use crate::text::{parse_line, plain_mtext};
use crate::transform::{Placement, Similarity, place_kind};

/// The layer of a sketch's curves and points in a drawing.
pub const SKETCH_LAYER: &str = "0";
/// The layer of a sketch's construction curves, center lines and
/// construction points in a drawing (the sketch's DXF export's,
/// mitcad#1445).
pub const CONSTRUCTION_LAYER: &str = "construction";
/// MitCad's extended data on a sketch's construction curve or point and
/// center line in a drawing (mitcad#5190): a 1000 group with
/// [`SketchRole::mark`].
pub const SKETCH_APP: &str = "MITCAD_SKETCH";

/// What a sketch's piece is (mitcad#5190): profile geometry, construction
/// geometry (curves and points) or a center line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SketchRole {
    #[default]
    Profile,
    Construction,
    CenterLine,
}

impl SketchRole {
    /// The text of its mark; None for profile geometry, which has none.
    pub fn mark(self) -> Option<&'static str> {
        match self {
            SketchRole::Profile => None,
            SketchRole::Construction => Some("construction"),
            SketchRole::CenterLine => Some("centerline"),
        }
    }

    /// Its mark as extended data; None for profile geometry.
    pub fn xdata(self) -> Option<XData> {
        Some(XData {
            app: SKETCH_APP.to_string(),
            groups: vec![RawGroup::new(1000, self.mark()?)],
        })
    }

    /// The role an entity's mark says, if it has one: its first 1000
    /// group under [`SKETCH_APP`] (any case). A mark MitCad does not know
    /// is construction geometry, not a profile.
    pub fn of(attached: &Attached) -> Option<SketchRole> {
        let x = attached.xdata_of(SKETCH_APP)?;
        let text = x.groups.iter().find(|g| g.code() == 1000)?.value().trim();
        Some(if text.eq_ignore_ascii_case("centerline") {
            SketchRole::CenterLine
        } else {
            SketchRole::Construction
        })
    }

    /// Whether it is construction geometry or a center line.
    pub fn is_construction(self) -> bool {
        self != SketchRole::Profile
    }
}

/// How deep block references are broken up into a sketch.
const NESTING: usize = 16;
/// The most curves, points and texts a clip gives a sketch; the rest is
/// left out and counted.
pub const SKETCH_LIMIT: usize = 100_000;

/// Whether every number of a point is finite.
fn finite(p: P2) -> bool {
    p[0].is_finite() && p[1].is_finite()
}

/// An ellipse's major axis (from its center), its ratio and its start and
/// end parameters about that axis, from geom2d's form: a first axis
/// `first` long at `rotation`, a second one `second` long, and the arc's
/// parameters about the first. A longer second axis turns the frame a
/// quarter and the parameters back by as much, as the sketch's DXF export
/// does. The end lies in (start, start + 2π].
fn ellipse_axes(
    first: f64,
    second: f64,
    rotation: f64,
    arc: Option<(f64, f64)>,
) -> Option<(P2, f64, f64, f64)> {
    if !(first.is_finite() && second.is_finite() && first > 0.0 && second > 0.0) {
        return None;
    }
    let turn = if second > first { FRAC_PI_2 } else { 0.0 };
    let (major, minor) = (first.max(second), first.min(second));
    let angle = rotation + turn;
    let (start, end) = match arc {
        None => (0.0, TAU),
        Some((start, end)) => {
            let span = if end <= start {
                end + TAU - start
            } else {
                end - start
            };
            let start = (start - turn).rem_euclid(TAU);
            (start, start + span.min(TAU))
        }
    };
    Some((
        [major * angle.cos(), major * angle.sin()],
        minor / major,
        start,
        end,
    ))
}

/// An angle in [0, 2π).
fn turn_angle(angle: f64) -> f64 {
    let a = angle.rem_euclid(TAU);
    if a >= TAU { 0.0 } else { a }
}

/// The drafting entity of a sketch's curve: a line, a circle, an arc, an
/// ellipse or an elliptical arc, or a spline by its control points; None
/// for a curve without size or a spline whose knots do not fit its control
/// points.
pub fn kind_of_curve(curve: &Curve2) -> Option<EntityKind> {
    let kind = match curve {
        Curve2::Line { a, b } => {
            if !(finite(*a) && finite(*b)) {
                return None;
            }
            EntityKind::Line(Line { start: *a, end: *b })
        }
        Curve2::Circle { center, radius, .. } => {
            if !(finite(*center) && radius.is_finite() && *radius > 0.0) {
                return None;
            }
            EntityKind::Circle(Circle {
                center: *center,
                radius: *radius,
            })
        }
        Curve2::Arc {
            center,
            radius,
            start,
            end,
        } => {
            if !(finite(*center) && radius.is_finite() && *radius > 0.0) {
                return None;
            }
            if !(start.is_finite() && end.is_finite()) {
                return None;
            }
            if end - start >= TAU - 1e-12 {
                EntityKind::Circle(Circle {
                    center: *center,
                    radius: *radius,
                })
            } else {
                EntityKind::Arc(Arc {
                    center: *center,
                    radius: *radius,
                    start_angle: turn_angle(*start),
                    end_angle: turn_angle(*end),
                })
            }
        }
        Curve2::Ellipse {
            center,
            major,
            minor,
            rotation,
        } => {
            let (major_axis, ratio, start, end) = ellipse_axes(*major, *minor, *rotation, None)?;
            if !finite(*center) {
                return None;
            }
            EntityKind::Ellipse(Ellipse {
                center: *center,
                major_axis,
                ratio,
                start,
                end,
            })
        }
        Curve2::EllipticalArc {
            center,
            major,
            minor,
            rotation,
            start,
            end,
        } => {
            let (major_axis, ratio, start, end) =
                ellipse_axes(*major, *minor, *rotation, Some((*start, *end)))?;
            if !finite(*center) {
                return None;
            }
            // Drafting keeps an arc's parameters as DXF does, each in
            // [0, 2π); a whole turn is the ellipse.
            let (start, end) = if end - start >= TAU - 1e-12 {
                (0.0, TAU)
            } else {
                (turn_angle(start), turn_angle(end))
            };
            EntityKind::Ellipse(Ellipse {
                center: *center,
                major_axis,
                ratio,
                start,
                end,
            })
        }
        Curve2::Nurbs(n) => {
            let weights = if n.weights.iter().all(|w| (w - 1.0).abs() <= 1e-12) {
                Vec::new()
            } else {
                n.weights.clone()
            };
            // The same test the outline makes of a spline's knots.
            spline_curve(n.degree as u32, &n.knots, &n.control, &weights)?;
            if !n.control.iter().all(|p| finite(*p)) {
                return None;
            }
            EntityKind::Spline(Spline {
                degree: n.degree as u32,
                knots: n.knots.clone(),
                control: n.control.clone(),
                weights,
                fit: Vec::new(),
                closed: false,
                periodic: false,
                ..Default::default()
            })
        }
    };
    Some(kind)
}

/// A piece of a sketch for a clip: a curve as the sketch solved it, a
/// center line, or a point no copied curve uses; `construction` for
/// construction geometry.
#[derive(Clone, Debug, PartialEq)]
pub enum SketchPiece {
    Curve {
        curve: Curve2,
        construction: bool,
    },
    Point {
        at: P2,
        construction: bool,
    },
    /// A center line (mitcad#5190): on the layer `construction` as
    /// construction geometry, and marked a center line.
    CenterLine {
        curve: Curve2,
    },
}

/// The handle of the clip's layer of this name, added when it has none.
fn layer_handle(layers: &mut Vec<Layer>, seed: &mut HandleSeed, name: &str) -> Handle {
    if let Some(layer) = layers.iter().find(|l| l.name == name) {
        return layer.handle;
    }
    let handle = seed.next_handle();
    // As a new drawing's layer 0 is (Tables::add_layer); a paste maps its
    // line type to the target's Continuous.
    layers.push(Layer {
        handle,
        name: name.to_string(),
        color: Color::Index(7),
        linetype: Handle::NONE,
        lineweight: Lineweight::Default,
        alpha: None,
        off: false,
        frozen: false,
        locked: false,
        plot: true,
        description: String::new(),
        plot_style: Handle::NONE,
        attached: Attached::default(),
    });
    handle
}

/// A sketch's pieces as a clip of the source [`ClipSource::Sketch`] in
/// millimeters, with `base` (sketch coordinates) as its base point.
/// Pieces without a drafting entity (a spline whose knots do not fit) are
/// counted in [`Clip::left_out`]; refused in words when none is left.
pub fn sketch_clip(pieces: &[SketchPiece], base: P2) -> Result<Clip, String> {
    let mut seed = HandleSeed::default();
    let mut layers: Vec<Layer> = Vec::new();
    let mut entities = Vec::new();
    let mut left_out = 0;
    for piece in pieces {
        let by_flag = |construction: bool| {
            if construction {
                SketchRole::Construction
            } else {
                SketchRole::Profile
            }
        };
        let (kind, role) = match piece {
            SketchPiece::Curve {
                curve,
                construction,
            } => match kind_of_curve(curve) {
                Some(kind) => (kind, by_flag(*construction)),
                None => {
                    left_out += 1;
                    continue;
                }
            },
            SketchPiece::CenterLine { curve } => match kind_of_curve(curve) {
                Some(kind) => (kind, SketchRole::CenterLine),
                None => {
                    left_out += 1;
                    continue;
                }
            },
            SketchPiece::Point { at, construction } => {
                if !finite(*at) {
                    left_out += 1;
                    continue;
                }
                (
                    EntityKind::Point(Point {
                        at: *at,
                        angle: 0.0,
                    }),
                    by_flag(*construction),
                )
            }
        };
        let name = if role.is_construction() {
            CONSTRUCTION_LAYER
        } else {
            SKETCH_LAYER
        };
        let layer = layer_handle(&mut layers, &mut seed, name);
        let mut common = Common::on(layer);
        common.attached.xdata.extend(role.xdata());
        entities.push(Entity::new(seed.next_handle(), common, kind));
    }
    if entities.is_empty() {
        return Err(if left_out > 0 {
            "These sketch curves cannot be copied into a drawing.".to_string()
        } else {
            "Select the sketch curves to copy.".to_string()
        });
    }
    Ok(Clip {
        version: CLIP_VERSION,
        source: ClipSource::Sketch,
        mm_per_unit: Some(1.0),
        base,
        entities,
        layers,
        linetypes: Vec::new(),
        text_styles: Vec::new(),
        dim_styles: Vec::new(),
        blocks: Vec::new(),
        mline_styles: Vec::new(),
        mleader_styles: Vec::new(),
        table_styles: Vec::new(),
        image_defs: Vec::new(),
        left_out,
        context_data: Vec::new(),
    })
}

/// A clip's entities as the sketch's DXF import takes them.
#[derive(Clone, Debug, PartialEq)]
pub struct SketchDrawing {
    /// The curves, points and texts in millimeters, in the clip's
    /// coordinates scaled from its unit (a unitless clip taken as
    /// millimeters, as the sketch's DXF import takes a unitless file).
    pub drawing: Drawing,
    /// The clip's base point in millimeters.
    pub base: P2,
    /// The clip's entities (or their blocks' entities) a sketch has no
    /// place for, left out here.
    pub left_out: usize,
    /// What each of `drawing`'s entities is, by its index (mitcad#5190):
    /// as its drafting entity's mark says, profile geometry without one.
    pub roles: Vec<SketchRole>,
}

/// A clip's entities as a [`mitcad_dxf::Drawing`] in millimeters for the
/// sketch's DXF import (see the module).
pub fn clip_drawing(clip: &Clip) -> SketchDrawing {
    let scale = clip
        .mm_per_unit
        .filter(|s| s.is_finite() && *s > 0.0)
        .unwrap_or(1.0);
    let root = if scale == 1.0 {
        Placement::IDENTITY
    } else {
        Placement::from(Similarity::scaling([0.0, 0.0], scale))
    };
    let mut flat = Flat {
        clip,
        drawing: Drawing::new(DxfUnits::Millimeters),
        roles: Vec::new(),
        left_out: 0,
    };
    for e in &clip.entities {
        flat.entity(e, &root, 0, SketchRole::Profile);
    }
    SketchDrawing {
        drawing: flat.drawing,
        base: [clip.base[0] * scale, clip.base[1] * scale],
        left_out: flat.left_out,
        roles: flat.roles,
    }
}

/// A clip's entities flattened into a drawing.
struct Flat<'a> {
    clip: &'a Clip,
    drawing: Drawing,
    /// The role of each of `drawing`'s entities.
    roles: Vec<SketchRole>,
    left_out: usize,
}

impl Flat<'_> {
    /// The name of a layer of the clip (`0` for one it does not carry).
    fn layer(&self, h: Handle) -> String {
        self.clip
            .layers
            .iter()
            .find(|l| l.handle == h)
            .map_or_else(|| SKETCH_LAYER.to_string(), |l| l.name.clone())
    }

    fn full(&self) -> bool {
        self.drawing.entities.len() >= SKETCH_LIMIT
    }

    /// An entity placed by `m` (a block reference's map, then the clip's
    /// scale), with the role of its mark, else `role` (its block
    /// reference's).
    fn entity(&mut self, e: &Entity, m: &Placement, depth: usize, role: SketchRole) {
        if self.full() {
            self.left_out += 1;
            return;
        }
        let role = SketchRole::of(&e.common.attached).unwrap_or(role);
        if let EntityKind::Insert(i) = &e.kind {
            self.insert(i, m, depth, role);
            return;
        }
        let placed = if *m == Placement::IDENTITY {
            Ok(e.kind.clone())
        } else {
            place_kind(&e.kind, m)
        };
        let Some(pieces) = placed.ok().and_then(|kind| sketch_geometry(&kind)) else {
            self.left_out += 1;
            return;
        };
        let layer = self.layer(e.common.layer);
        for geometry in pieces {
            self.drawing.push(layer.clone(), geometry);
            self.roles.push(role);
        }
    }

    /// A block reference's block entities, each copy of an array placed.
    fn insert(&mut self, i: &Insert, m: &Placement, depth: usize, role: SketchRole) {
        let block = self.clip.blocks.iter().find(|b| b.block.handle == i.block);
        let Some(block) = block.filter(|_| depth < NESTING) else {
            self.left_out += 1;
            return;
        };
        for col in 0..i.columns.max(1) {
            for row in 0..i.rows.max(1) {
                if self.full() {
                    self.left_out += 1;
                    return;
                }
                let placed = Placement::of_insert(i, block.block.base, col, row).then(m);
                for inner in &block.entities {
                    self.entity(inner, &placed, depth + 1, role);
                }
            }
        }
    }
}

fn point(p: P2) -> Point2 {
    Point2::new(p[0], p[1])
}

/// What an entity kind gives a sketch: its curves, its point or its text;
/// None for a kind a sketch has no place for.
fn sketch_geometry(kind: &EntityKind) -> Option<Vec<Geometry>> {
    match kind {
        EntityKind::Point(p) => finite(p.at).then(|| vec![Geometry::Point(point(p.at))]),
        EntityKind::Text(t) => {
            let content: String = parse_line(&t.text).into_iter().map(|s| s.text).collect();
            text(t.at, t.height, t.rotation, content)
        }
        EntityKind::MText(m) => text(m.at, m.height, m.rotation, plain_mtext(&m.text)),
        // A spline drawn only through its fit points comes so: the sketch
        // makes the spline through them.
        EntityKind::Spline(s)
            if spline_curve(s.degree, &s.knots, &s.control, &s.weights).is_none()
                && s.fit.len() >= 2 =>
        {
            Some(vec![Geometry::Spline(DxfSpline {
                degree: 3,
                fit_points: s.fit.iter().map(|p| point(*p)).collect(),
                closed: s.closed,
                ..DxfSpline::default()
            })])
        }
        EntityKind::Line(_)
        | EntityKind::Polyline(_)
        | EntityKind::Circle(_)
        | EntityKind::Arc(_)
        | EntityKind::Ellipse(_)
        | EntityKind::Spline(_) => match kind.outline() {
            Outline::Curves { curves, .. } => {
                let pieces: Vec<Geometry> = curves.iter().filter_map(geometry_of_curve).collect();
                (!pieces.is_empty()).then_some(pieces)
            }
            // A polyline of one vertex.
            Outline::Point(p) => finite(p).then(|| vec![Geometry::Point(point(p))]),
            _ => None,
        },
        _ => None,
    }
}

/// A text for the sketch: None when it is empty or has no height.
fn text(at: P2, height: f64, rotation: f64, content: String) -> Option<Vec<Geometry>> {
    if content.trim().is_empty() || !finite(at) || !(height.is_finite() && height > 0.0) {
        return None;
    }
    Some(vec![Geometry::Text(DxfText {
        position: point(at),
        height,
        rotation,
        content,
        face: Default::default(),
    })])
}

/// A curve as the DXF import's geometry; None for one that is not finite.
fn geometry_of_curve(curve: &Curve2) -> Option<Geometry> {
    let geometry = match curve {
        Curve2::Line { a, b } => Geometry::Line {
            start: point(*a),
            end: point(*b),
        },
        Curve2::Circle { center, radius, .. } => Geometry::Circle {
            center: point(*center),
            radius: *radius,
        },
        Curve2::Arc {
            center,
            radius,
            start,
            end,
        } => Geometry::arc(point(*center), *radius, *start, *end),
        Curve2::Ellipse {
            center,
            major,
            minor,
            rotation,
        } => {
            let (axis, ratio, start, end) = ellipse_axes(*major, *minor, *rotation, None)?;
            Geometry::Ellipse {
                center: point(*center),
                major_axis: point(axis),
                ratio,
                start_param: start,
                end_param: end,
            }
        }
        Curve2::EllipticalArc {
            center,
            major,
            minor,
            rotation,
            start,
            end,
        } => {
            let (axis, ratio, start, end) =
                ellipse_axes(*major, *minor, *rotation, Some((*start, *end)))?;
            Geometry::Ellipse {
                center: point(*center),
                major_axis: point(axis),
                ratio,
                start_param: start,
                end_param: end,
            }
        }
        Curve2::Nurbs(n) => Geometry::Spline(DxfSpline {
            degree: n.degree as u32,
            control_points: n.control.iter().map(|p| point(*p)).collect(),
            knots: n.knots.clone(),
            weights: n.weights.clone(),
            ..DxfSpline::default()
        }),
    };
    let all_finite = geometry
        .extent_points()
        .iter()
        .all(|p| p.x.is_finite() && p.y.is_finite());
    all_finite.then_some(geometry)
}

#[cfg(test)]
#[path = "sketch_interop/tests.rs"]
mod tests;
