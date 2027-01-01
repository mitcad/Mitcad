// SPDX-License-Identifier: MIT
//! Turning a planar sketch into a 3D sketch in place (mitcad#1544): the
//! definition the 3D sketch gets. The document
//! (`mitcad_model::Document::convert_sketch_to_spatial`) puts it in the
//! planar sketch's place, rewrites the features that use the sketch's
//! curves as a path and takes the whole change as one undo step, or
//! nothing.
//!
//! What is kept: the support and the sketch's own frame (its normal is the
//! 3D sketch's local +Z), every point, curve, text, constraint and
//! dimension id, construction flags, the driving dimensions' parameters
//! (with their expressions), driven dimensions and the texts.
//!
//! | Planar | 3D sketch |
//! |---|---|
//! | point `(x, y)` | point `(x, y, 0)` (where the last solve left it) |
//! | line | line; a centre line becomes a construction line |
//! | arc, circle | arc or circle bound to the sketch plane (`Release Plane` frees it) |
//! | ellipse, elliptical arc, text | plane-bound ellipse, elliptical arc, text |
//! | spline | spline of the same kind, degree, weights and knots; a fit point spline's own tangents at its ends become free ends with those tangents (mitcad#2627), inner fit points' own tangents automatic ones (3D sketch splines have end tangents only) |
//! | coincidence of two points | 3D coincidence |
//! | fixed point or curve | in-plane fix (its x and y) |
//! | any other constraint or dimension | in-plane relation (on the x and y of its points) |
//! | dimension from a line's or arc's midpoint (`c4:mid`) | in-plane dimension from a point held there by a Midpoint relation: one point per curve, the one a planar Midpoint holds there if there is one, else a new one (mitcad#4724) |
//!
//! One `On Sketch Plane` relation keeps the geometry in the plane: the
//! representative (lowest id) of each elevation group, so a fully
//! constrained planar sketch stays fully constrained and nothing becomes
//! redundant. A group whose elevation something else holds (an attached
//! point, a point on a projected curve) has none.
//!
//! Linked projections keep following their sources as Project-mode
//! reference records: a projected point (of a vertex, another sketch's
//! point) is attached to its source; a projected line stays a construction
//! line whose ends are attached to the source curve's start and end; any
//! other projected curve becomes a reference curve of its source, with its
//! ends attached where something uses them, a point on it (a planar
//! coincidence) put on the reference curve and a midpoint of it kept as
//! one. The document checks each attached pair of ends against where the
//! source's start and end are and swaps them where the projection runs the
//! other way ([`swap_ends`]). Unlinked projected geometry (no record) is
//! plain fixed geometry and stays so, as construction geometry.
//!
//! Nothing is refused (mitcad#1550): what 3D sketches have no own form for
//! is kept in the 3D sketch's planar records
//! ([`crate::spatial_planar::PlanarRecords`]) and acts in the sketch plane
//! as it acted in the planar sketch: patterns and offsets (bound in the
//! plane; the curves of derived offsets computed there), the placement on
//! the plane, a plane of another component, texts bound to text
//! parameters, inactive constraints and dimensions (kept, holding
//! nothing), the origin chosen on the plane, numbers of texts bound to
//! parameters, and every linked projection a reference record cannot stand
//! for (a face's edges, section curves, a chain of edges, a source as an
//! earlier feature left it, several curves of one source, a projected
//! curve other than a line whose centre or other points the sketch uses or
//! that a relation names): its entities stay geometry of the sketch held
//! in the plane, following the source at every evaluation. The planar
//! flags (reference, centre line, the sketch's axes, where the dimensions'
//! values are shown) are kept too, so that the sketch converts back to the
//! same planar sketch ([`crate::spatial_planar::planar_from_spatial`]).
//!
//! What a 3D sketch cannot follow stays as plain geometry in its shape now
//! and is told ([`Converted::not_kept`], mitcad#6467): block instances, a
//! conic's Rho parameter, an equation curve's formulas, a linked Convert to
//! Curve, a projection's source remembered with Projection Link off and a
//! link to the assembly.

use std::collections::{BTreeMap, BTreeSet};

use crate::def::SketchDef;
use crate::ids::EntityUid;
use crate::solve::Solved;
use crate::spatial::{
    SpatialAxis, SpatialConstraintDef, SpatialConstraintKind, SpatialCurve, SpatialCurveKind,
    SpatialCurvePoint, SpatialDimension, SpatialDimensionKind, SpatialDirection, SpatialPoint,
    SpatialSketchDef, SpatialSource, SpatialText,
};
use crate::spatial_planar::{DimensionLabel, InactiveRelation};
use crate::topo::TopoName;
use crate::{
    Constraint, ConstraintKind, ConstraintUid, Entity, EntityIndex, EntityKind, Projection,
    ProjectionSource, Ref, SketchAxis,
};

/// What a conversion made of a planar sketch.
#[derive(Debug, Clone, PartialEq)]
pub struct Converted {
    pub def: SpatialSketchDef,
    /// The planar constraints and dimensions kept as in-plane ones (the
    /// in-plane fixes of fixed entities have new ids, in `fixes`).
    pub in_plane: Vec<ConstraintUid>,
    /// The planar coincidences of two points kept as 3D coincidences.
    pub coincident: Vec<ConstraintUid>,
    /// The in-plane fixes made for the planar sketch's fixed entities.
    pub fixes: Vec<ConstraintUid>,
    /// The On Sketch Plane relation and the points it lists.
    pub on_sketch_plane: Option<(ConstraintUid, Vec<EntityUid>)>,
    /// The attachments made for linked projections.
    pub attachments: Vec<ConstraintUid>,
    /// The reference curves made of projected curves (their planar ids).
    pub references: Vec<EntityUid>,
    /// The attachments of one projected curve's start and end, checked by
    /// the document against where the source's ends are ([`swap_ends`]).
    pub ends: Vec<[ConstraintUid; 2]>,
    /// Points of projected curves that nothing else used, left out with
    /// their curves turned into reference curves.
    pub dropped: Vec<EntityUid>,
    /// What the 3D sketch keeps in its planar records (mitcad#1550), named:
    /// `k7 (circular pattern)`, `the placement on the plane`, ...
    pub kept: Vec<String>,
    /// What the 3D sketch does not keep (mitcad#6467), one message for each
    /// kind: in words for a person, with the ids for agents.
    pub not_kept: Vec<String>,
    /// The points made at the midpoints of lines and arcs that dimensions
    /// measure from (mitcad#4724): the point, its curve and the Midpoint
    /// relation that holds it there.
    pub midpoints: Vec<(EntityUid, EntityUid, ConstraintUid)>,
}

/// One projected curve or point of a linked projection, and its source.
struct Linked {
    source: SourceKind,
    curve: Option<EntityUid>,
    points: Vec<EntityUid>,
}

/// A linked projection's source, as a 3D sketch's source.
enum SourceKind {
    Vertex(SpatialSource),
    /// Made with `at` for a point of the curve.
    Curve(Box<dyn Fn(Option<SpatialCurvePoint>) -> SpatialSource>),
}

fn curve_name(id: EntityUid) -> String {
    format!("c{}", id.0)
}

/// Curves listed for agents: `c4, c7`.
fn curve_names(ids: impl Iterator<Item = EntityUid>) -> String {
    ids.map(curve_name).collect::<Vec<_>>().join(", ")
}

/// Points and curves listed for agents: `p1, c4`.
fn entity_names<'a>(refs: impl Iterator<Item = &'a Ref>) -> String {
    refs.map(Ref::to_string).collect::<Vec<_>>().join(", ")
}

/// The source of a linked projection as a 3D sketch's source; an error
/// naming the projection when a 3D sketch cannot follow it.
fn linked(projection: &Projection) -> Result<Linked, String> {
    let named = || format!("the projection of {}", projection.source);
    if projection.section {
        return Err(format!(
            "{} gives section curves, which a 3D sketch does not keep linked",
            named()
        ));
    }
    if !projection.chain.is_empty()
        || projection.outline
        || projection.after.is_some()
        || projection.part.is_some()
    {
        return Err(format!(
            "{} is not one edge, vertex or sketch entity, which is what a 3D sketch keeps linked",
            named()
        ));
    }
    let link = projection.link.clone();
    let curves: Vec<EntityUid> = projection
        .entities
        .iter()
        .filter(|r| !r.is_point())
        .map(|r| r.uid())
        .collect();
    let points: Vec<EntityUid> = projection
        .entities
        .iter()
        .filter(|r| r.is_point())
        .map(|r| r.uid())
        .collect();
    let source = match (&projection.source, projection.body) {
        (ProjectionSource::Topo(TopoName::Vertex(vertex)), Some(body)) => {
            SourceKind::Vertex(SpatialSource::Vertex {
                body,
                vertex: vertex.clone(),
                link,
            })
        }
        (ProjectionSource::Topo(TopoName::Edge(edge)), Some(body)) => {
            let edge = edge.clone();
            SourceKind::Curve(Box::new(move |at| SpatialSource::Edge {
                body,
                edge: Box::new(edge.clone()),
                at,
                link: link.clone(),
            }))
        }
        (ProjectionSource::Topo(TopoName::Face(_)), _) => {
            return Err(format!(
                "{} is a face's edges, which a 3D sketch does not keep linked (it keeps edges, \
                 vertices and sketch entities one by one)",
                named()
            ));
        }
        (ProjectionSource::Topo(_), None) => {
            return Err(format!("{} names no body", named()));
        }
        (ProjectionSource::Sketch(entity), _) if entity.entity.is_point() => {
            SourceKind::Vertex(SpatialSource::Sketch {
                entity: *entity,
                at: None,
                link,
            })
        }
        (ProjectionSource::Sketch(entity), _) => {
            let entity = *entity;
            SourceKind::Curve(Box::new(move |at| SpatialSource::Sketch {
                entity,
                at,
                link: link.clone(),
            }))
        }
        // A construction plane's, axis's or point's guide (mitcad#3238).
        (ProjectionSource::Datum(_), _) => {
            return Err(format!(
                "{} is a construction plane's, axis's or point's guide, which a 3D sketch does \
                 not keep linked (it keeps edges, vertices and sketch entities one by one)",
                named()
            ));
        }
        (ProjectionSource::Curve(feature), _) => {
            let feature = *feature;
            SourceKind::Curve(Box::new(move |at| SpatialSource::Curve {
                feature,
                at,
                link: link.clone(),
            }))
        }
        // An open edge of a surface (mitcad#4138): kept by its opening and
        // a point, which a 3D sketch's sources do not take.
        (ProjectionSource::FreeEdge(_), _) => {
            return Err(format!(
                "{} is an open edge of a surface, which a 3D sketch does not keep linked (it \
                 keeps named edges, vertices and sketch entities one by one)",
                named()
            ));
        }
        (ProjectionSource::Body, _) => {
            return Err(format!(
                "{} is a body's outline, which a 3D sketch does not keep linked (it keeps edges, \
                 vertices and sketch entities one by one)",
                named()
            ));
        }
    };
    let curve = match (&source, curves.as_slice()) {
        (SourceKind::Vertex(_), []) => None,
        (SourceKind::Curve(_), [curve]) => Some(*curve),
        _ => {
            return Err(format!(
                "{} gives {} curves and {} points; a 3D sketch keeps one projected curve or point \
                 of a source linked",
                named(),
                curves.len(),
                points.len()
            ));
        }
    };
    Ok(Linked {
        source,
        curve,
        points,
    })
}

/// Whether a linked projection's curve can be a reference curve of the 3D
/// sketch (one projected curve other than a line): only points on it and
/// at its middle relate to it, the sketch uses only its ends, and no
/// pattern or offset names it. Otherwise its projection is kept as a
/// planar record (mitcad#1550).
fn reference_fits(def: &SketchDef, curve: EntityUid) -> bool {
    let Some(e) = def.entities.iter().find(|e| e.id == curve) else {
        return false;
    };
    let ends = e.kind.ends();
    let named = |refs: Vec<Ref>| refs.contains(&Ref::Curve(curve));
    let relations = def.constraints.iter().all(|c| match &c.kind {
        ConstraintKind::Coincident {
            entity: Ref::Curve(x),
            ..
        }
        | ConstraintKind::Midpoint { curve: x, .. }
            if *x == curve =>
        {
            c.active
        }
        kind => !named(kind.refs()),
    }) && def.dimensions.iter().all(|d| !named(d.kind.refs()));
    let points = e.kind.points().into_iter().all(|p| {
        ends.is_some_and(|(s, t)| p == s || p == t)
            || !(def
                .entities
                .iter()
                .any(|o| o.id != curve && o.kind.points().contains(&p))
                || def
                    .constraints
                    .iter()
                    .any(|c| c.kind.refs().contains(&Ref::Point(p)))
                || def
                    .dimensions
                    .iter()
                    .any(|d| d.kind.refs().contains(&Ref::Point(p)))
                || def.texts.iter().any(|t| t.frame.contains(&p)))
    });
    let records = def.patterns.iter().all(|p| {
        !p.entities.iter().any(|r| r.uid() == curve)
            && !p
                .copies
                .iter()
                .any(|c| c.entities.values().any(|r| r.uid() == curve))
    }) && def
        .offsets
        .iter()
        .all(|o| !o.curves.contains(&curve) && !o.results.contains(&curve));
    relations && points && records
}

/// The 3D sketch a planar sketch `def` becomes, its points where `solved`
/// (the last evaluation) has them, else where the definition keeps them.
pub fn spatial_from_planar(def: &SketchDef, solved: Option<&Solved>) -> Result<Converted, String> {
    let entity = |id: EntityUid| def.entities.iter().find(|e| e.id == id);
    // The curves and points derived offsets compute: kept planar, made in
    // the plane after every solve.
    let derived = crate::offset::derived_entities(&def.offsets, &EntityIndex::new(&def.entities));
    // The linked projections, by their curves and points; those a
    // reference record cannot stand for are kept as planar records.
    let mut projected_curve: BTreeMap<EntityUid, usize> = BTreeMap::new();
    let mut projected_point: BTreeMap<EntityUid, usize> = BTreeMap::new();
    let mut sources = Vec::new();
    let mut linked_projections: Vec<&Projection> = Vec::new();
    let mut kept_projections: Vec<Projection> = Vec::new();
    for projection in &def.projections {
        let found = match linked(projection) {
            Ok(found) => found,
            Err(_) => {
                kept_projections.push(projection.clone());
                continue;
            }
        };
        let fits = match found.curve {
            Some(curve) => {
                matches!(
                    entity(curve).map(|e| &e.kind),
                    Some(EntityKind::Line { .. })
                ) || reference_fits(def, curve)
            }
            None => true,
        };
        let in_records = projection
            .entities
            .iter()
            .any(|r| derived.contains(&r.uid()));
        if !fits || in_records {
            kept_projections.push(projection.clone());
            continue;
        }
        let index = sources.len();
        if let Some(curve) = found.curve {
            projected_curve.insert(curve, index);
        } else {
            for p in &found.points {
                projected_point.insert(*p, index);
            }
        }
        sources.push(found);
        linked_projections.push(projection);
    }
    // Projected curves other than lines become reference curves.
    let references: BTreeSet<EntityUid> = projected_curve
        .keys()
        .copied()
        .filter(|id| !matches!(entity(*id).map(|e| &e.kind), Some(EntityKind::Line { .. })))
        .collect();

    // What uses each point, apart from the curves that it defines and that
    // become reference curves.
    let mut used: BTreeSet<EntityUid> = BTreeSet::new();
    for e in &def.entities {
        if !references.contains(&e.id) {
            used.extend(e.kind.points());
        }
    }
    for c in &def.constraints {
        used.extend(
            c.kind
                .refs()
                .into_iter()
                .filter(|r| r.is_point())
                .map(Ref::uid),
        );
    }
    for d in &def.dimensions {
        used.extend(
            d.kind
                .refs()
                .into_iter()
                .filter(|r| r.is_point())
                .map(Ref::uid),
        );
    }
    for t in &def.texts {
        used.extend(t.frame.iter().copied());
    }

    let at = |e: &Entity| -> [f64; 3] {
        let xy = solved
            .and_then(|s| s.points.get(&e.id).copied())
            .or(match e.kind {
                EntityKind::Point { at } => Some(at),
                _ => None,
            })
            .unwrap_or([0.0, 0.0]);
        [xy[0], xy[1], 0.0]
    };
    let radius = |id: EntityUid, stored: f64| -> f64 {
        solved
            .and_then(|s| s.radii.get(&id).copied())
            .unwrap_or(stored)
    };

    let mut out = SpatialSketchDef {
        support: def.plane.clone(),
        frame: def.frame.clone(),
        ..SpatialSketchDef::default()
    };
    let mut dropped = Vec::new();
    // Points of reference curves that nothing else uses go with them.
    let reference_points: BTreeSet<EntityUid> = references
        .iter()
        .filter_map(|id| entity(*id))
        .flat_map(|e| e.kind.points())
        .collect();
    for e in def
        .entities
        .iter()
        .filter(|e| e.is_point() && !derived.contains(&e.id))
    {
        if reference_points.contains(&e.id) && !used.contains(&e.id) {
            dropped.push(e.id);
            continue;
        }
        out.points.push(SpatialPoint {
            id: e.id,
            at: at(e),
        });
    }
    let plane = Some(SpatialDirection::SKETCH_PLANE);
    for e in def
        .entities
        .iter()
        .filter(|e| !e.is_point() && !derived.contains(&e.id))
    {
        let construction = e.construction || e.reference;
        if let Some(index) = projected_curve.get(&e.id)
            && references.contains(&e.id)
        {
            let SourceKind::Curve(source) = &sources[*index].source else {
                unreachable!("a projected curve has a curve source");
            };
            out.curves.push(SpatialCurve::new(
                e.id,
                SpatialCurveKind::Reference {
                    source: source(None),
                    projected: true,
                },
                construction,
            ));
            continue;
        }
        let kind = match &e.kind {
            EntityKind::Point { .. } => unreachable!("points are taken above"),
            EntityKind::Line {
                start,
                end,
                centerline,
            } => {
                let curve = SpatialCurve::new(
                    e.id,
                    SpatialCurveKind::Line {
                        start: *start,
                        end: *end,
                    },
                    construction || *centerline,
                );
                out.curves.push(curve);
                continue;
            }
            EntityKind::Circle {
                center, radius: r, ..
            } => SpatialCurveKind::Circle {
                center: *center,
                radius: radius(e.id, *r),
                normal: [0.0, 0.0, 1.0],
                plane,
            },
            EntityKind::Arc { center, start, end } => SpatialCurveKind::Arc {
                center: *center,
                start: *start,
                end: *end,
                normal: [0.0, 0.0, 1.0],
                plane,
            },
            EntityKind::Ellipse {
                center,
                major,
                minor_radius,
            } => SpatialCurveKind::Ellipse {
                center: *center,
                major: *major,
                minor_radius: radius(e.id, *minor_radius),
                normal: SpatialAxis::Z,
                frame: None,
            },
            EntityKind::EllipticalArc {
                center,
                major,
                minor_radius,
                start,
                end,
            } => SpatialCurveKind::EllipticalArc {
                center: *center,
                major: *major,
                minor_radius: radius(e.id, *minor_radius),
                normal: SpatialAxis::Z,
                start: *start,
                end: *end,
                frame: None,
            },
            EntityKind::Spline {
                degree,
                control,
                weights,
                knots,
            } => SpatialCurveKind::Spline {
                degree: *degree,
                control: control.clone(),
                weights: weights.clone(),
                knots: knots.clone(),
            },
            EntityKind::FittedSpline {
                points,
                closed,
                tangents,
            } => {
                // Own end tangents as free ends (mitcad#2627).
                let (ends, tangents) = crate::spline_tangents::spatial_ends(
                    points,
                    *closed,
                    tangents,
                    |p| def.entity(p).map(at).map(|xyz| [xyz[0], xyz[1]]),
                    |xy| [xy[0], xy[1], 0.0],
                );
                SpatialCurveKind::FittedSpline {
                    points: points.clone(),
                    closed: *closed,
                    ends,
                    tangents,
                }
            }
            // A 3D sketch has no conics (mitcad#2236): the same curve as a
            // rational quadratic spline of its points.
            EntityKind::Conic {
                start,
                end,
                apex,
                rho,
            } => SpatialCurveKind::Spline {
                degree: 2,
                control: vec![*start, *apex, *end],
                weights: vec![1.0, crate::conic::weight(*rho), 1.0],
                knots: Vec::new(),
            },
        };
        out.curves.push(SpatialCurve::new(e.id, kind, construction));
    }
    for t in &def.texts {
        out.texts.push(SpatialText {
            planar: t.clone(),
            z: 0.0,
            normal: SpatialAxis::Z,
            frame: None,
        });
    }

    // New relation ids after the planar ones.
    let mut next = def
        .constraints
        .iter()
        .map(|c| c.id.0)
        .chain(def.dimensions.iter().map(|d| d.id.0))
        .chain(def.patterns.iter().map(|p| p.id.0))
        .chain(def.offsets.iter().map(|o| o.id.0))
        .max()
        .unwrap_or(0);
    let mut new_id = || {
        next += 1;
        ConstraintUid(next)
    };
    let mut converted = Converted {
        def: SpatialSketchDef::default(),
        in_plane: Vec::new(),
        coincident: Vec::new(),
        fixes: Vec::new(),
        on_sketch_plane: None,
        attachments: Vec::new(),
        references: references.iter().copied().collect(),
        ends: Vec::new(),
        dropped,
        kept: Vec::new(),
        not_kept: Vec::new(),
        midpoints: Vec::new(),
    };
    // Points whose elevation something other than the plane holds.
    let mut held: BTreeSet<EntityUid> = BTreeSet::new();

    // The planar relations, in their order and with their ids.
    let on_reference = |r: &Ref| !r.is_point() && references.contains(&r.uid());
    // In plain words for a person, the ids for agents (mitcad#1644); the
    // relation's or dimension's kind is no value (mitcad#5071).
    let what = |id: ConstraintUid, curve: EntityUid| {
        crate::said(
            "a relation or dimension relates to a projected curve: a 3D sketch keeps projected \
             curves other than lines as reference curves, which take only points on them and \
             midpoints; Convert Projected makes it the sketch's own geometry first",
            format!(
                "{id} relates to {}, a projected curve: a 3D sketch keeps projected \
                 curves other than lines as reference curves, which take only points on them and \
                 midpoints; Convert Projected makes it the sketch's own geometry first",
                curve_name(curve)
            ),
        )
    };
    // A constraint or dimension on a spline's tangent handle (mitcad#3619):
    // a 3D sketch has no handle relations.
    let handled = |id: ConstraintUid| {
        crate::said(
            "a constraint or dimension holds a tangent handle of a fit point spline, which a 3D \
             sketch does not take: delete it before the conversion",
            format!(
                "{id} holds a tangent handle of a fit point spline, which a 3D sketch does not \
                 take: delete it before the conversion"
            ),
        )
    };
    if let Some(c) = def
        .constraints
        .iter()
        .find(|c| !c.kind.handles().is_empty())
    {
        return Err(handled(c.id));
    }
    if let Some(d) = def.dimensions.iter().find(|d| !d.kind.handles().is_empty()) {
        return Err(handled(d.id));
    }
    // One on a control polygon segment (mitcad#4706): a 3D sketch has
    // segment relations of its own, which a conversion does not make.
    let segmented = |id: ConstraintUid| {
        crate::said(
            "a constraint or dimension holds a control polygon segment of a spline, which the \
             conversion does not carry over: delete it before the conversion and add it again \
             in the 3D sketch",
            format!(
                "{id} holds a control polygon segment of a spline, which the conversion does not \
                 carry over: delete it before the conversion and add it again in the 3D sketch"
            ),
        )
    };
    if let Some(c) = def
        .constraints
        .iter()
        .find(|c| !c.kind.segments().is_empty())
    {
        return Err(segmented(c.id));
    }
    if let Some(d) = def
        .dimensions
        .iter()
        .find(|d| !d.kind.segments().is_empty())
    {
        return Err(segmented(d.id));
    }
    // A dimension from the midpoint of a line or an arc (mitcad#4587)
    // measures from a point held there by the 3D sketch's Midpoint relation
    // (mitcad#4724): a point a planar Midpoint holds there already, else a
    // new one, whose relation holds all three of its coordinates (no On
    // Sketch Plane for it, nothing redundant, the freedom unchanged).
    let mut dimensions = def.dimensions.clone();
    let mut mid_points: BTreeMap<EntityUid, EntityUid> = BTreeMap::new();
    for c in def.constraints.iter().filter(|c| c.active) {
        let (point, curve) = match c.kind {
            ConstraintKind::Midpoint { point, curve }
            | ConstraintKind::Coincident {
                point: Ref::Point(point),
                entity: Ref::Mid(curve),
            }
            | ConstraintKind::Coincident {
                point: Ref::Mid(curve),
                entity: Ref::Point(point),
            } => (point, curve),
            _ => continue,
        };
        if !derived.contains(&point) && !derived.contains(&curve) {
            mid_points.entry(curve).or_insert(point);
        }
    }
    let mut next_point = def.next_entity().0;
    let mut midpoints = Vec::new();
    for d in &mut dimensions {
        // The id names the dimension; its kind is no value (mitcad#5071).
        let id = d.id;
        for slot in d.kind.positions_mut() {
            let Ref::Mid(curve) = *slot else {
                continue;
            };
            if let Some(point) = mid_points.get(&curve) {
                *slot = Ref::Point(*point);
                continue;
            }
            if derived.contains(&curve) {
                return Err(crate::said(
                    "a dimension measures from the midpoint of a curve that an offset of a spline \
                     or an ellipse computes, which a 3D sketch only computes: dimension from \
                     another point before the conversion",
                    format!(
                        "{id} measures from {}, a curve a derived offset computes, \
                         which a 3D sketch only computes: dimension from another point before \
                         the conversion",
                        Ref::Mid(curve)
                    ),
                ));
            }
            let middle = entity(curve)
                .filter(|_| out.curves.iter().any(|c| c.id == curve))
                .and_then(|e| {
                    crate::solve::mid_position(&e.kind, |p| {
                        entity(p).map(at).map(|xyz| [xyz[0], xyz[1]])
                    })
                });
            let Some(middle) = middle else {
                return Err(crate::said(
                    "a dimension measures from the midpoint of a curve that is not a line or an \
                     arc of the sketch",
                    format!(
                        "{id} measures from {}, which is not the midpoint of a line \
                         or an arc of the sketch",
                        Ref::Mid(curve)
                    ),
                ));
            };
            next_point += 1;
            let point = EntityUid(next_point - 1);
            out.points.push(SpatialPoint {
                id: point,
                at: [middle[0], middle[1], 0.0],
            });
            held.insert(point);
            let relation = new_id();
            midpoints.push(SpatialConstraintDef {
                id: relation,
                kind: SpatialConstraintKind::Midpoint { point, curve },
            });
            converted.midpoints.push((point, curve, relation));
            mid_points.insert(curve, point);
            *slot = Ref::Point(point);
        }
    }
    for c in &def.constraints {
        // A point at a curve's midpoint (mitcad#3356) is a midpoint of the
        // 3D sketch; nothing else there names a midpoint.
        let c = &match c.kind {
            ConstraintKind::Coincident {
                point: Ref::Point(point),
                entity: Ref::Mid(curve),
            }
            | ConstraintKind::Coincident {
                point: Ref::Mid(curve),
                entity: Ref::Point(point),
            } => Constraint {
                kind: ConstraintKind::Midpoint { point, curve },
                ..c.clone()
            },
            _ => c.clone(),
        };
        if let Some(r) = c.kind.refs().into_iter().find(|r| r.is_mid()) {
            return Err(crate::said(
                "a constraint holds the midpoint of a line or an arc, which a 3D sketch does not \
                 take: hold a point there with Midpoint before the conversion",
                // The id names the constraint; its kind is no value
                // (mitcad#5071).
                format!(
                    "{} holds {r}, which a 3D sketch does not take: hold a point there with \
                     Midpoint before the conversion",
                    c.id
                ),
            ));
        }
        // Inactive: kept in the plane, holding nothing until activated.
        if !c.active {
            converted.in_plane.push(c.id);
            out.planar.inactive.push(InactiveRelation {
                id: c.id,
                reason: c.inactive_reason.clone(),
            });
            converted.kept.push(format!("{} (inactive)", c.id));
            out.constraints.push(SpatialConstraintDef {
                id: c.id,
                kind: SpatialConstraintKind::InPlane {
                    relation: c.kind.clone(),
                    normal: SpatialAxis::Z,
                },
            });
            continue;
        }
        // A point held on a derived offset (mitcad#2278): the 3D sketch
        // keeps the offset's curves planar, computed only.
        if let Some(r) = c.kind.refs().iter().find(|r| derived.contains(&r.uid())) {
            // A circle held tangent to one (mitcad#3847).
            if matches!(c.kind, ConstraintKind::Tangent { .. }) {
                return Err(crate::said(
                    "a circle is held tangent to an offset of a spline or an ellipse, whose \
                     curves a 3D sketch only computes: remove that Tangent before the conversion",
                    format!(
                        "{} holds a circle tangent to {r}, which a derived offset computes",
                        c.id
                    ),
                ));
            }
            return Err(crate::said(
                "a point is held on an offset of a spline or an ellipse, whose curves a 3D sketch \
                 only computes: remove that Coincident before the conversion",
                format!(
                    "{} holds a point at {r}, which a derived offset computes",
                    c.id
                ),
            ));
        }
        let kind = match &c.kind {
            ConstraintKind::Coincident {
                point: Ref::Point(point),
                entity: Ref::Point(b),
            } => {
                converted.coincident.push(c.id);
                SpatialConstraintKind::Coincident { a: *point, b: *b }
            }
            ConstraintKind::Coincident {
                point: Ref::Point(point),
                entity: Ref::Curve(curve),
            } if references.contains(curve) => {
                held.insert(*point);
                SpatialConstraintKind::PointOn {
                    point: *point,
                    curve: *curve,
                }
            }
            ConstraintKind::Midpoint { point, curve } if references.contains(curve) => {
                held.insert(*point);
                SpatialConstraintKind::Midpoint {
                    point: *point,
                    curve: *curve,
                }
            }
            relation => {
                if let Some(r) = relation.refs().iter().find(|r| on_reference(r)) {
                    return Err(what(c.id, r.uid()));
                }
                converted.in_plane.push(c.id);
                SpatialConstraintKind::InPlane {
                    relation: relation.clone(),
                    normal: SpatialAxis::Z,
                }
            }
        };
        out.constraints
            .push(SpatialConstraintDef { id: c.id, kind });
    }
    // The points at the midpoints dimensions measure from, held there.
    out.constraints.extend(midpoints);
    for d in &dimensions {
        if let Some(r) = d.kind.refs().iter().find(|r| on_reference(r)) {
            return Err(what(d.id, r.uid()));
        }
        converted.in_plane.push(d.id);
        if !d.active {
            out.planar.inactive.push(InactiveRelation {
                id: d.id,
                reason: d.inactive_reason.clone(),
            });
            converted.kept.push(format!("{} (inactive)", d.id));
        }
        if let Some(at) = d.text {
            out.planar.labels.push(DimensionLabel { id: d.id, at });
        }
        let mut dimension = SpatialDimension::new(
            d.id,
            SpatialDimensionKind::InPlane {
                dimension: d.kind.clone(),
                normal: SpatialAxis::Z,
            },
            d.value,
        );
        // A driven dimension keeps its reference parameter (mitcad#1661).
        dimension.reference = d.reference;
        out.dimensions.push(dimension);
    }

    // Linked projections: attachments to their sources.
    let mut attached: BTreeSet<EntityUid> = BTreeSet::new();
    let mut attach = |out: &mut SpatialSketchDef,
                      point: EntityUid,
                      source: SpatialSource,
                      converted: &mut Converted|
     -> Option<ConstraintUid> {
        if !attached.insert(point) {
            // Held by an attachment already (an end two projected curves
            // share).
            return None;
        }
        let id = new_id();
        out.constraints.push(SpatialConstraintDef {
            id,
            kind: SpatialConstraintKind::Attach {
                point,
                source,
                projected: true,
            },
        });
        converted.attachments.push(id);
        Some(id)
    };
    for (index, found) in sources.iter().enumerate() {
        match (&found.source, found.curve) {
            (SourceKind::Vertex(source), _) => {
                for p in &found.points {
                    if projected_point.get(p) == Some(&index) {
                        attach(&mut out, *p, source.clone(), &mut converted);
                    }
                }
            }
            (SourceKind::Curve(source), Some(curve)) => {
                let Some(e) = entity(curve) else {
                    return Err(crate::said(
                        "a projection lists an entity the sketch does not have",
                        format!(
                            "the projection of {} lists {}, which the sketch does not have",
                            linked_projections[index].source,
                            curve_name(curve)
                        ),
                    ));
                };
                let ends = e.kind.ends();
                // The points of a reference curve that something uses: its
                // ends are attached; another one cannot be kept.
                if references.contains(&curve) {
                    for p in e.kind.points() {
                        let is_end = ends.is_some_and(|(s, t)| p == s || p == t);
                        if used.contains(&p) && !is_end {
                            return Err(crate::said(
                                "a point of a projected curve is used by the sketch: a 3D sketch \
                                 keeps projected curves other than lines as reference curves, \
                                 whose center or other points it cannot keep; Convert Projected \
                                 makes it the sketch's own geometry first",
                                format!(
                                    "p{} of {}, a projected curve, is used by the sketch: a 3D \
                                     sketch keeps projected curves other than lines as reference \
                                     curves, whose center or other points it cannot keep; Convert \
                                     Projected makes it the sketch's own geometry first",
                                    p.0,
                                    curve_name(curve)
                                ),
                            ));
                        }
                    }
                }
                if let Some((s, t)) = ends {
                    let keep = |p: EntityUid| !references.contains(&curve) || used.contains(&p);
                    let a = keep(s)
                        .then(|| {
                            attach(
                                &mut out,
                                s,
                                source(Some(SpatialCurvePoint::Start)),
                                &mut converted,
                            )
                        })
                        .flatten();
                    let b = keep(t)
                        .then(|| {
                            attach(
                                &mut out,
                                t,
                                source(Some(SpatialCurvePoint::End)),
                                &mut converted,
                            )
                        })
                        .flatten();
                    if let (Some(a), Some(b)) = (a, b) {
                        converted.ends.push([a, b]);
                    }
                }
            }
            (SourceKind::Curve(_), None) => {}
        }
    }
    held.extend(attached.iter().copied());

    // Fixed entities: in-plane fixes, except what an attachment holds or a
    // reference curve is, and a line or spline held by its fixed points
    // (as the planar solve leaves them out, mitcad#877).
    let fixed_points: BTreeSet<EntityUid> = def
        .entities
        .iter()
        .filter(|e| e.fixed && e.is_point())
        .map(|e| e.id)
        .collect();
    for e in def.entities.iter().filter(|e| e.fixed) {
        if attached.contains(&e.id)
            || references.contains(&e.id)
            || converted.dropped.contains(&e.id)
            || derived.contains(&e.id)
        {
            continue;
        }
        let all = |points: &[EntityUid]| points.iter().all(|p| fixed_points.contains(p));
        let held_by_points = match &e.kind {
            EntityKind::Line { start, end, .. } => all(&[*start, *end]),
            EntityKind::Spline { control, .. } => all(control),
            EntityKind::FittedSpline { points, .. } => all(points),
            EntityKind::Conic {
                start, end, apex, ..
            } => all(&[*start, *end, *apex]),
            _ => false,
        };
        if held_by_points {
            continue;
        }
        let id = new_id();
        out.constraints.push(SpatialConstraintDef {
            id,
            kind: SpatialConstraintKind::InPlaneFixed { entity: e.as_ref() },
        });
        converted.fixes.push(id);
    }

    // One On Sketch Plane row per elevation group that nothing else holds.
    let groups = out.elevation_groups();
    let held_groups: BTreeSet<EntityUid> =
        held.iter().filter_map(|p| groups.get(p)).copied().collect();
    let representatives: Vec<EntityUid> = groups
        .values()
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter(|g| !held_groups.contains(g))
        .collect();
    if !representatives.is_empty() {
        let id = new_id();
        out.constraints.push(SpatialConstraintDef {
            id,
            kind: SpatialConstraintKind::OnSketchPlane {
                points: representatives.clone(),
            },
        });
        converted.on_sketch_plane = Some((id, representatives));
    }

    // What 3D sketches have no own form for, kept to act in the plane and
    // to convert back (mitcad#1550).
    let present: BTreeSet<EntityUid> = out
        .points
        .iter()
        .map(|p| p.id)
        .chain(out.curves.iter().map(|c| c.id))
        .chain(derived.iter().copied())
        .collect();
    // Every field by its name, without `..`: a field added later has to be
    // taken here or named as not kept (mitcad#6467).
    let SketchDef {
        // Taken above.
        plane: _,
        frame: _,
        entities: _,
        constraints: _,
        dimensions: _,
        projections: _,
        texts: _,
        // Sketch mode's list of the planar tools' uses, no geometry: 3D
        // sketches have none.
        steps: _,
        // A mirrored conic's Rho from its original: both become splines, which
        // have no Rho.
        conic_links: _,
        plane_link,
        origin,
        placement,
        patterns,
        offsets,
        text_values,
        text_numbers,
        blocks,
        conic_rhos,
        equations,
        curve_fits,
        airfoils,
        unlinked_projections,
        assembly_projections,
    } = def;
    let records = &mut out.planar;
    records.plane_link = plane_link.clone();
    if plane_link.is_some() {
        converted
            .kept
            .push("its plane, another component's".to_owned());
    }
    records.origin = origin.clone();
    if origin.is_some() {
        converted.kept.push("its origin on the plane".to_owned());
    }
    records.placement = placement.clone();
    if placement.is_some() {
        converted.kept.push("its placement on the plane".to_owned());
    }
    records.patterns = patterns.clone();
    for p in patterns {
        converted.kept.push(format!("{} (pattern)", p.id));
    }
    records.offsets = offsets.clone();
    for o in offsets {
        converted.kept.push(format!("{} (offset)", o.id));
    }
    records.text_values = text_values.clone();
    for t in text_values {
        converted
            .kept
            .push(format!("t{} (text parameter)", t.text.0));
    }
    records.text_numbers = text_numbers.clone();
    for n in text_numbers {
        converted
            .kept
            .push(format!("t{} ({} parameter)", n.text.0, n.of.field()));
    }
    let not_kept = &mut converted.not_kept;
    if !blocks.is_empty() {
        let ids: Vec<String> = blocks.iter().map(|b| b.id.to_string()).collect();
        not_kept.push(crate::said(
            "block instances became plain geometry: a 3D sketch does not hold a block together",
            format!("not kept as block instances: {}", ids.join(", ")),
        ));
    }
    if !conic_rhos.is_empty() {
        not_kept.push(crate::said(
            "conics whose Rho followed a parameter became splines of the shape they have now",
            format!(
                "no longer following their Rho parameters: {}",
                curve_names(conic_rhos.iter().map(|r| r.curve))
            ),
        ));
    }
    if !equations.is_empty() {
        not_kept.push(crate::said(
            "equation curves became splines of the shape they have now, without their formulas",
            format!(
                "no longer following their formulas: {}",
                curve_names(equations.iter().map(|q| q.curve))
            ),
        ));
    }
    if !curve_fits.is_empty() {
        not_kept.push(crate::said(
            "splines made by Convert to Curve no longer follow their original curves",
            format!(
                "no longer following their original pieces: {}",
                curve_names(curve_fits.iter().flat_map(|f| f.splines()))
            ),
        ));
    }
    if !airfoils.is_empty() {
        not_kept.push(crate::said(
            "airfoils became ordinary curves of the shape they have now, without their values",
            format!(
                "no longer following their values: {}",
                curve_names(airfoils.iter().flat_map(|a| a.curves()))
            ),
        ));
    }
    if !unlinked_projections.is_empty() {
        not_kept.push(crate::said(
            "projections with Projection Link off no longer remember their sources",
            format!(
                "projected with the link off, their sources not kept: {}",
                entity_names(unlinked_projections.iter().flat_map(|p| &p.entities))
            ),
        ));
    }
    if !assembly_projections.is_empty() {
        not_kept.push(crate::said(
            "projections linked to the assembly stay where they are and no longer update from it",
            format!(
                "no longer linked to the assembly: {}",
                entity_names(assembly_projections.iter().flat_map(|p| &p.entities))
            ),
        ));
    }
    let toleranced: Vec<String> = dimensions
        .iter()
        .filter(|d| d.tolerance.is_some())
        .map(|d| d.id.to_string())
        .collect();
    if !toleranced.is_empty() {
        not_kept.push(crate::said(
            "dimensions lost their tolerances: a 3D sketch's dimensions have none",
            format!("without their tolerances: {}", toleranced.join(", ")),
        ));
    }
    for p in &kept_projections {
        converted
            .kept
            .push(format!("the projection of {}", p.source));
    }
    records.projections = kept_projections;
    records.derived = def
        .entities
        .iter()
        .filter(|e| derived.contains(&e.id))
        .cloned()
        .collect();
    for e in def.entities.iter().filter(|e| present.contains(&e.id)) {
        let r = e.as_ref();
        if e.reference {
            records.references.push(r);
            if e.construction {
                records.construction_references.push(r);
            }
        }
        if let EntityKind::Line {
            centerline: true, ..
        } = e.kind
        {
            records.centerlines.push(e.id);
        }
        match e.axis {
            Some(SketchAxis::X) => records.x_axis.push(r),
            Some(SketchAxis::Y) => records.y_axis.push(r),
            None => {}
        }
    }
    out.check_definition()?;
    converted.def = out;
    Ok(converted)
}

/// Swaps the source points (start and end) of two attachments of one
/// projected curve's ends: the projection runs the other way along its
/// source.
pub fn swap_ends(def: &mut SpatialSketchDef, pair: [ConstraintUid; 2]) {
    for c in def.constraints.iter_mut().filter(|c| pair.contains(&c.id)) {
        if let SpatialConstraintKind::Attach {
            source:
                SpatialSource::Edge { at, .. }
                | SpatialSource::Sketch { at, .. }
                | SpatialSource::Curve { at, .. },
            ..
        } = &mut c.kind
        {
            *at = match *at {
                Some(SpatialCurvePoint::Start) => Some(SpatialCurvePoint::End),
                Some(SpatialCurvePoint::End) => Some(SpatialCurvePoint::Start),
                other => other,
            };
        }
    }
}
