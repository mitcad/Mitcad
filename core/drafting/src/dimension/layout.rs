// SPDX-License-Identifier: MIT
//! How a dimension is drawn (mitcad#4745): through the sheets' dimension
//! drawing, so that a dimension of the 2D drafting looks as a sheet's does
//! (one source of the dimensioning standards).
//!
//! The sheets' layout lives above this crate (`mitcad-model-drawing`), so
//! it is given to it as a hook ([`install`]): the drafting side turns a
//! dimension into a [`DimInput`] (its shape in the drawing's coordinates,
//! its value in words, the paper millimetres one drawing unit is drawn
//! at, its letters' height and extension line gap in paper millimetres),
//! the hook lays it out and gives back what to draw ([`Drawn`]: lines,
//! arcs, filled arrowheads and texts) in the drawing's coordinates.
//!
//! **Paper against model units:** a dimension is laid out at
//! `mm_per_unit / DIMSCALE` paper millimetres per drawing unit (the
//! annotation scale's factor for an annotative one); its letters DIMTXT,
//! its extension line gap DIMEXO, its arrows DIMASZ, its text's gap off
//! its line DIMGAP and how far its extension lines run past its line
//! DIMEXE, each in the drawing's unit times its millimetres (paper
//! millimetres as plotted); its extension lines at the angle DXF 52
//! gives an oblique one. A dimension of a millimetre drawing at DIMSCALE
//! 1 is drawn as a sheet's dimension of a 1:1 view with those sizes; at
//! DIMSCALE 50 as one of a 1:50 view.
//!
//! Without a hook (the crate alone, as in its own tests but those that
//! install one) a dimension without its block is drawn as nothing.
//! [`Drawn::entities`] gives the drawing as lines, arcs, solids and texts,
//! for a writer's block of a dimension and for Explode.

use std::f64::consts::TAU;
use std::sync::OnceLock;

use mitcad_geom2d::geometry::P2;

use super::style::{DimVars, dimension_of, scale_of};
use super::value::{DimValue, measure, measure_arc, prefix_of, value_text};
use crate::entity::{DimKind, Entity, EntityKind, Line, Text};
use crate::handle::Handle;
use crate::kinds::Solid;
use crate::rect::Rect;
use crate::space::{Drafting, SpaceId};

/// What a dimension measures, in the drawing's coordinates.
#[derive(Clone, Debug, PartialEq)]
pub enum DimShape {
    /// A linear or aligned dimension: its extension lines' origins `a`
    /// and `b`, a point of its dimension line, the direction it measures
    /// along (radians).
    Linear {
        a: P2,
        b: P2,
        line_at: P2,
        angle: f64,
    },
    /// An angle between two lines, each by two points (of a three point
    /// angle: the vertex and an end), its arc through `arc_at`.
    Angular {
        first: [P2; 2],
        second: [P2; 2],
        arc_at: P2,
    },
    /// A radius or a diameter of a circle or an arc.
    Round {
        center: P2,
        radius: f64,
        diameter: bool,
    },
    /// An ordinate: the origin, the feature measured, its leader's end,
    /// along x (`x`, the leader vertical) or y.
    Ordinate {
        origin: P2,
        feature: P2,
        leader_end: P2,
        x: bool,
    },
    /// An arc length: the arc's center, its ends counter-clockwise from
    /// `from` to `to`, its dimension arc through `arc_at`.
    ArcLength {
        center: P2,
        from: P2,
        to: P2,
        arc_at: P2,
    },
}

/// A dimension as the sheets' layout takes it.
#[derive(Clone, Debug, PartialEq)]
pub struct DimInput {
    pub shape: DimShape,
    pub value: DimValue,
    /// Paper millimetres one drawing unit is laid out at.
    pub paper_per_unit: f64,
    /// The letters' height, paper mm.
    pub text_height: f64,
    /// The gap between a point measured and its extension line, paper mm.
    pub extension_gap: f64,
    /// An arrowhead's length (DIMASZ), paper mm.
    pub arrow_size: f64,
    /// The gap between the text and its dimension line (DIMGAP), paper mm.
    pub text_gap: f64,
    /// How far the extension lines run past the dimension line (DIMEXE),
    /// paper mm.
    pub extension_beyond: f64,
    /// The extension lines' angle (DXF 52, radians, in the drawing) of an
    /// oblique linear or aligned dimension; 0 when they stand square to
    /// its line.
    pub oblique: f64,
    /// Texts horizontal (the sheets' unidirectional dimensioning), else
    /// aligned with their lines (ISO).
    pub horizontal_text: bool,
    /// A comma between a number's whole and its part.
    pub comma: bool,
    /// Where its text's middle is when moved from its own place (always
    /// for a radius and a diameter), in the drawing's coordinates.
    pub text_at: Option<P2>,
}

/// Where a text is anchored on its baseline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAnchor {
    Start,
    Middle,
    End,
}

/// An arc drawn, counter-clockwise from `start` to `end` (radians).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawnArc {
    pub center: P2,
    pub radius: f64,
    pub start: f64,
    pub end: f64,
}

/// A text drawn: `at` on its baseline by `anchor`, `height` its capitals'
/// height, `angle` its baseline's direction (radians).
#[derive(Clone, Debug, PartialEq)]
pub struct DrawnText {
    pub at: P2,
    pub height: f64,
    pub angle: f64,
    pub anchor: TextAnchor,
    pub text: String,
}

/// What a dimension is drawn with, in the drawing's coordinates.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawn {
    pub lines: Vec<[P2; 2]>,
    pub arcs: Vec<DrawnArc>,
    /// Filled polygons (arrowheads).
    pub fills: Vec<Vec<P2>>,
    pub texts: Vec<DrawnText>,
}

impl Drawn {
    /// The box round its lines, arcs' ends, fills and texts' anchors.
    pub fn bounds(&self) -> Option<Rect> {
        let mut points: Vec<P2> = self.lines.iter().flatten().copied().collect();
        for a in &self.arcs {
            for t in [a.start, a.end] {
                points.push([
                    a.center[0] + a.radius * t.cos(),
                    a.center[1] + a.radius * t.sin(),
                ]);
            }
        }
        points.extend(self.fills.iter().flatten().copied());
        points.extend(self.texts.iter().map(|t| t.at));
        Rect::of_points(points)
    }

    /// The distance of `p` from what is drawn (mitcad#5351): its lines,
    /// arcs, arrowheads and texts' boxes, zero inside an arrowhead or a
    /// text's box; infinite when nothing is drawn. A pick finds a
    /// dimension by it, so the room between its lines stays the
    /// geometry's under it.
    pub fn distance(&self, p: P2) -> f64 {
        self.entities(Handle::default())
            .iter()
            .map(|kind| kind.outline().distance(p))
            .fold(f64::INFINITY, f64::min)
    }

    /// Its lines, arcs, arrowheads (solids) and texts (in `text_style`)
    /// as entities' kinds: a dimension's block for a file, or what Explode
    /// leaves.
    pub fn entities(&self, text_style: Handle) -> Vec<EntityKind> {
        let mut out = Vec::new();
        for [a, b] in &self.lines {
            out.push(EntityKind::Line(Line { start: *a, end: *b }));
        }
        for a in &self.arcs {
            out.push(EntityKind::Arc(crate::entity::Arc {
                center: a.center,
                radius: a.radius,
                start_angle: a.start.rem_euclid(TAU),
                end_angle: a.end.rem_euclid(TAU),
            }));
        }
        for f in &self.fills {
            if f.len() < 3 {
                continue;
            }
            // DXF's corner order: 10, 11, 13, 12 drawn; a triangle's 13 is
            // its 12.
            let d = if f.len() >= 4 { f[3] } else { f[2] };
            out.push(EntityKind::Solid(Solid {
                corners: [f[0], f[1], d, f[2]],
                thickness: 0.0,
            }));
        }
        for t in &self.texts {
            let halign = match t.anchor {
                TextAnchor::Start => 0,
                TextAnchor::Middle => 1,
                TextAnchor::End => 2,
            };
            out.push(EntityKind::Text(Text {
                at: t.at,
                align_at: (halign != 0).then_some(t.at),
                height: t.height,
                text: t.text.clone(),
                rotation: t.angle,
                width_factor: 1.0,
                oblique: 0.0,
                style: text_style,
                halign,
                valign: 0,
                flags: 0,
            }));
        }
        out
    }
}

/// The layout a dimension is drawn with: the sheets' dimension drawing.
pub type Layout = fn(&DimInput) -> Option<Drawn>;

static LAYOUT: OnceLock<Layout> = OnceLock::new();

/// Gives the drafting the sheets' dimension layout; the first one given
/// stays.
pub fn install(layout: Layout) {
    let _ = LAYOUT.set(layout);
}

/// The layout given, if any.
pub fn installed() -> Option<Layout> {
    LAYOUT.get().copied()
}

fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn dist(a: P2, b: P2) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

/// The value a dimension entity writes: measured from its points.
pub fn value_of(entity: &Entity, vars: &DimVars) -> Option<DimValue> {
    match &entity.kind {
        EntityKind::Dimension(d) => {
            let measured = measure(d)?;
            let angle = matches!(d.kind, DimKind::Angular | DimKind::Angular3Point);
            let measured = if d.kind == DimKind::Ordinate {
                measured.abs()
            } else {
                measured
            };
            Some(value_text(
                measured,
                angle,
                prefix_of(d.kind),
                &d.text,
                vars,
            ))
        }
        EntityKind::ArcDimension(a) => Some(value_text(
            measure_arc(a)?,
            false,
            "\u{2312}",
            &a.dimension.text,
            vars,
        )),
        _ => None,
    }
}

/// A dimension's shape; None when it lacks a point its kind needs.
pub fn shape_of(kind: &EntityKind) -> Option<DimShape> {
    if let EntityKind::ArcDimension(a) = kind {
        let d = &a.dimension;
        let (center, p, q) = (d.p15?, d.p13?, d.p14?);
        let sweep = super::value::arc_sweep(a)?;
        // Counter-clockwise from its first end when its sweep runs that
        // way from it, else from its second.
        let a1 = (p[1] - center[1]).atan2(p[0] - center[0]);
        let a2 = (q[1] - center[1]).atan2(q[0] - center[0]);
        let ccw = ((a2 - a1).rem_euclid(TAU) - sweep).abs() < 1e-9;
        let (from, to) = if ccw { (p, q) } else { (q, p) };
        return Some(DimShape::ArcLength {
            center,
            from,
            to,
            arc_at: d.definition,
        });
    }
    let d = dimension_of(kind)?;
    Some(match d.kind {
        DimKind::Linear | DimKind::Aligned => {
            let (a, b) = (d.p13?, d.p14?);
            let angle = if d.kind == DimKind::Linear {
                d.rotation
            } else {
                let v = sub(b, a);
                v[1].atan2(v[0])
            };
            DimShape::Linear {
                a,
                b,
                line_at: d.definition,
                angle,
            }
        }
        DimKind::Angular => DimShape::Angular {
            first: [d.p13?, d.p14?],
            second: [d.p15?, d.definition],
            arc_at: d.p16.unwrap_or(d.text_at),
        },
        DimKind::Angular3Point => {
            let vertex = d.p15?;
            DimShape::Angular {
                first: [vertex, d.p13?],
                second: [vertex, d.p14?],
                arc_at: d.definition,
            }
        }
        DimKind::Radius => DimShape::Round {
            center: d.definition,
            radius: dist(d.definition, d.p15?),
            diameter: false,
        },
        DimKind::Diameter => {
            let p = d.p15?;
            let q = d.definition;
            DimShape::Round {
                center: [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0],
                radius: dist(p, q) / 2.0,
                diameter: true,
            }
        }
        DimKind::Ordinate => DimShape::Ordinate {
            origin: d.definition,
            feature: d.p13?,
            leader_end: d.p14?,
            x: d.ordinate_x,
        },
    })
}

/// A dimension entity of a space as the layout takes it, in a view of
/// annotation scale `view_factor` (None: the model space's own); None for
/// another entity or one lacking a point.
pub fn input(
    drafting: &Drafting,
    space: &SpaceId,
    entity: &Entity,
    view_factor: Option<f64>,
) -> Option<DimInput> {
    let d = dimension_of(&entity.kind)?;
    let vars = DimVars::of_entity(drafting, entity)?;
    let shape = shape_of(&entity.kind)?;
    let value = value_of(entity, &vars)?;
    let mm = drafting.mm_per_unit(space);
    let scale = scale_of(drafting, entity, view_factor);
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let round = matches!(shape, DimShape::Round { .. });
    Some(DimInput {
        shape,
        value,
        paper_per_unit: mm / scale,
        text_height: vars.text_height * mm,
        extension_gap: vars.extension_offset * mm,
        arrow_size: vars.arrow_size.abs() * mm,
        text_gap: vars.text_gap.abs() * mm,
        extension_beyond: vars.extension_beyond.abs() * mm,
        oblique: if matches!(d.kind, DimKind::Linear | DimKind::Aligned) {
            d.oblique
        } else {
            0.0
        },
        horizontal_text: vars.horizontal_text(),
        comma: vars.decimal_separator == ',',
        text_at: (round || d.text_moved).then_some(d.text_at),
    })
}

/// What a dimension entity is drawn with by the layout installed; None
/// without one, or for an entity that is no dimension.
pub fn drawn(
    drafting: &Drafting,
    space: &SpaceId,
    entity: &Entity,
    view_factor: Option<f64>,
) -> Option<Drawn> {
    let layout = installed()?;
    layout(&input(drafting, space, entity, view_factor)?)
}
