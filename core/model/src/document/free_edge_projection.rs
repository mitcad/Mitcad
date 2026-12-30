// SPDX-License-Identifier: MIT
//! An open edge of a surface body projected into a sketch (mitcad#4138,
//! follow-up of mitcad#4096, GitHub mitcad/Mitcad#1389). A free edge (an
//! edge of one face only) has no topological name, so a linked projection
//! keeps it as Blend Curve and Composite Curve keep one: by its opening and
//! a point on it ([`FreeEdgeSource`], `{"free_edges": {"opening", "at"}}`
//! with the projection's `body`). Each recompute of the sketch finds the
//! free edge of that opening nearest the point on the body as it is then
//! ([`source_curves`]), so the projection follows the surface as a linked
//! projection of a named edge does; an opening or an edge that is gone
//! leaves the projection with its last geometry and a warning, as a named
//! source that is gone does.
//!
//! The Sketch tab's Blend Curve takes a model edge too, named or open
//! ([`Document::project_blend_end`]): projected into the sketch as Project
//! makes it, so that the blend joins the projected curve's end.

use super::{Document, ModelError, Projecting, ProjectionTarget, invalid};
use crate::features::geom_ref::GeomRef;
use crate::features::patch::{Opening, opening_index};
use crate::features::{CheckContext, EndCurve, EvalContext};
use crate::ids::{BodyUid, EntityUid, FeatureUid, OccurrenceUid};
use crate::kernel::{Curve3, Kernel};
use crate::notice::said;
use crate::profile::SketchFrame;
use crate::sketch::edit::EditReport;
use crate::sketch::free_edge_source::{FreeEdgeOpening, FreeEdgeSource};
use crate::sketch::project::{SourceCurves, plane_crossings, transform_curve};
use crate::sketch::{Projection, ProjectionSource, Ref};
use crate::surface_modelling::OpeningEdges;
use crate::topo::TopoName;

/// The curves of the free edges of `free`'s opening nearest its point on
/// the body's shape (one edge where the point is on one), in the body's
/// component's coordinates. An opening the body no longer has is an error
/// (the caller words it).
fn free_edge_curves<K: Kernel>(
    kernel: &K,
    body: BodyUid,
    maker: &str,
    shape: &K::Shape,
    free: &FreeEdgeSource,
) -> Result<Vec<Curve3>, String> {
    let opening = Opening {
        faces: free.opening.faces.clone(),
        index: free.opening.index,
    };
    let index = opening_index(kernel, body, maker, shape, &opening)?;
    let at = [free.at];
    let found = kernel
        .opening_curves(
            shape,
            &OpeningEdges {
                index,
                faces: &[],
                at: &at,
            },
        )
        .map_err(|e| e.to_string())?;
    Ok(found.into_iter().map(|edge| edge.curve).collect())
}

/// A projection of an open edge names its body (the faces of its opening
/// are checked with the other sources' features).
pub(crate) fn check(
    _ctx: &CheckContext<'_>,
    projection: &Projection,
    free: &FreeEdgeSource,
) -> Result<(), String> {
    if projection.body.is_none() {
        return Err(format!(
            "projection of {free}: an open edge's projection names its body"
        ));
    }
    Ok(())
}

/// The curves a linked projection of an open edge follows, in the
/// sketch's component's coordinates (another component's moved there by
/// the projection's link), as [`crate::features::sketch::source_curves`]
/// gives a named source's: the free edge of its opening nearest its point
/// on the body as it is now; with `section`, where the sketch's plane
/// crosses it. An opening or an edge that is gone gives none: the
/// projection keeps its last geometry and says it could not follow.
pub(crate) fn source_curves<K: Kernel>(
    projection: &Projection,
    free: &FreeEdgeSource,
    frame: &SketchFrame,
    ctx: &mut EvalContext<'_, K>,
) -> Result<Vec<Curve3>, String> {
    let what = if projection.section {
        "section of"
    } else {
        "projection of"
    };
    let Some(body) = projection.body else {
        return Err(format!("{what} {free}: it names no body"));
    };
    let in_position = projection
        .link
        .as_ref()
        .is_some_and(|l| l.position.is_some());
    let (component, moved) = match &projection.link {
        Some(link) => match ctx.linked(link) {
            Ok((component, t)) => (component, Some(t)),
            Err(e) if in_position => {
                ctx.warn(format!("{what} {free}: {e}"));
                return Ok(Vec::new());
            }
            Err(e) => return Err(format!("{what} {free}: {e}")),
        },
        None => (ctx.component(), None),
    };
    let shape = match projection.after {
        // As an earlier feature left the body (mitcad#998); a body no
        // feature up to it set: a lost source.
        Some(after) => match ctx.body_after(after, body) {
            Some(shape) => shape,
            None => return Ok(Vec::new()),
        },
        None => match ctx.body_in(component, body) {
            Ok(shape) => shape,
            Err(e) if in_position => {
                ctx.warn(format!("{what} {free}: {e}"));
                return Ok(Vec::new());
            }
            Err(e) => return Err(e),
        },
    };
    let maker = ctx.feature_name(body.feature);
    // An opening the surface no longer has: lost, as a name not found.
    let Ok(curves) = free_edge_curves(ctx.kernel, body, &maker, &shape, free) else {
        return Ok(Vec::new());
    };
    let curves: Vec<Curve3> = match &moved {
        Some(t) => curves.iter().map(|c| transform_curve(t, c)).collect(),
        None => curves,
    };
    if !projection.section {
        return Ok(curves);
    }
    let normal = frame.normal();
    Ok(curves
        .iter()
        .flat_map(|c| plane_crossings(c, frame.origin, normal))
        .map(Curve3::Point)
        .collect())
}

/// The free edge an end of a Blend Curve or a Composite Curve picks
/// (`{"opening", "at": [[x, y, z]]}`) as a projection's source: one point
/// on one opening, without the faces that narrow the edges down.
fn source_of(free_edges: &crate::features::sheet_edges::OpeningEdgesRef) -> Option<FreeEdgeSource> {
    let opening = free_edges.opening.as_ref()?;
    match (free_edges.faces.as_slice(), free_edges.at.as_slice()) {
        ([], [at]) if !opening.faces.is_empty() => Some(FreeEdgeSource {
            opening: FreeEdgeOpening {
                faces: opening.faces.clone(),
                index: opening.index,
            },
            at: *at,
        }),
        _ => None,
    }
}

/// An open edge is picked by one point on one opening.
const ONE_OPEN_EDGE: &str = "an open edge is picked as one edge of its surface: pick it again";

impl<K: Kernel> Document<K> {
    /// Projects one free edge of the surface body `body` into `sketch`
    /// (Project, mitcad#4138): the edge of `free`'s opening nearest its
    /// point (in the coordinates of the body's component), along the
    /// sketch's normal as a named edge is. Linked, the projection keeps the
    /// free edge by its opening and point and follows the surface; with
    /// Projection Link off it is a fixed copy (its source remembered when
    /// the document keeps unlinked sources, mitcad#3836). Another
    /// component's body comes through the link of `occurrence` (seen at
    /// `context`), as its named edges do. With `construction` the new
    /// curves are construction geometry. Refused in words when the body is
    /// not there before the sketch or has no such open edge.
    #[allow(clippy::too_many_arguments)]
    pub fn project_free_edge(
        &mut self,
        sketch: FeatureUid,
        body: BodyUid,
        free: &FreeEdgeSource,
        linked: bool,
        occurrence: Option<&[OccurrenceUid]>,
        context: Option<&[OccurrenceUid]>,
        construction: bool,
    ) -> Result<EditReport, ModelError> {
        let fail = |plain: &str, detail: String| {
            invalid(said(
                plain,
                format!("projection of {free} of {body}: {detail}"),
            ))
        };
        let target = self.projection_target(sketch, occurrence, context, &|e| {
            fail("the open edge cannot be reached from the sketch", e)
        })?;
        let ProjectionTarget {
            position,
            frame,
            from,
            link,
            to_sketch,
            moved,
        } = target;
        if let Some(owner) = self.body_component(body)
            && owner != from
        {
            let assembly = &self.state.assembly;
            return Err(fail(
                "the open edge is of another component: pick it where that component is shown",
                format!(
                    "{body} is a body of {}, not of {}",
                    assembly.name(owner),
                    assembly.name(from)
                ),
            ));
        }
        let bodies = self.bodies_before(position);
        let Some(shape) = bodies.get(&body) else {
            return Err(fail(
                "the surface of the open edge is not there before the sketch",
                format!("{body} has no result before the sketch"),
            ));
        };
        let maker = self
            .state
            .entry(body.feature)
            .map_or_else(|| body.feature.to_string(), |e| e.name.clone());
        let curves = free_edge_curves(&self.kernel, body, &maker, shape, free).map_err(|e| {
            fail(
                "the surface has no open edge where it was picked: pick the edge again",
                e,
            )
        })?;
        if curves.is_empty() {
            return Err(fail(
                "the surface has no open edge where it was picked: pick the edge again",
                "no free edge of the opening is near the point".to_owned(),
            ));
        }
        // An edge stored as a spline as the circle or line it runs on
        // (mitcad#7442).
        let curves = crate::features::sketch::curves_to_project(
            &self.kernel,
            curves,
            to_sketch.as_ref(),
            &frame,
        );
        let groups = vec![SourceCurves {
            source: Some(ProjectionSource::FreeEdge(Box::new(free.clone()))),
            chain: Vec::new(),
            curves,
            outline: false,
        }];
        self.push_projections(
            sketch,
            &frame,
            groups,
            to_sketch.as_ref(),
            Projecting {
                body: Some(body),
                link,
                linked,
                section: false,
                automatic: false,
                label: "Project to {sketch}",
                construction,
                moved,
            },
        )
    }

    /// The Sketch tab's Blend Curve from a model edge (mitcad#4138): the
    /// edge, named (`{"body", "edge"}`) or an open edge of a surface
    /// (`{"body", "free_edges"}`), projected into `sketch` as Project makes
    /// it (linked or, with `linked` false, a fixed copy whose source is
    /// remembered), and the projected curve with the place of the pick
    /// `at` (in the coordinates of the edge's component, where the view
    /// picked it) in sketch coordinates, which tells the blend the end to
    /// join. Another component's edge comes through the link of
    /// `occurrence`. An edge projected before gives the curve the sketch
    /// has already. Refused in words for another reference, and for an
    /// edge that is not one curve in the sketch's plane (one seen end on,
    /// which projects to a point). The caller makes the projection and the
    /// blend one undo step.
    pub fn project_blend_end(
        &mut self,
        sketch: FeatureUid,
        edge: &EndCurve,
        at: [f64; 3],
        linked: bool,
        occurrence: Option<&[OccurrenceUid]>,
    ) -> Result<(EntityUid, [f64; 2]), ModelError> {
        let project = |doc: &mut Self| match edge {
            EndCurve::Ref(GeomRef::Edge { body, edge }) => doc.project_from(
                sketch,
                &TopoName::Edge(edge.clone()),
                Some(*body),
                linked,
                occurrence,
                None,
                false,
            ),
            EndCurve::FreeEdge { body, free_edges } => {
                let free = source_of(free_edges).ok_or_else(|| {
                    invalid(said(
                        ONE_OPEN_EDGE,
                        format!("the free edges of {body} picked are not one point on one opening"),
                    ))
                })?;
                doc.project_free_edge(sketch, *body, &free, linked, occurrence, None, false)
            }
            other @ (EndCurve::Ref(_) | EndCurve::Feature(_)) => Err(invalid(said(
                "a blend curve joins curves of the sketch or edges of the model",
                format!("{other} is not one curve of the sketch or one edge of a body"),
            ))),
        };
        let report = if linked {
            project(self)?
        } else {
            self.keeping_unlinked_sources(project)?
        };
        let curves = |refs: &[Ref]| -> Vec<EntityUid> {
            refs.iter()
                .filter_map(|r| match r {
                    Ref::Curve(id) => Some(*id),
                    _ => None,
                })
                .collect()
        };
        let made = curves(&report.entities);
        let curve = match (made.as_slice(), curves(&report.reused).as_slice()) {
            ([one], _) | ([], [one]) => *one,
            _ => {
                return Err(invalid(said(
                    "the edge is not one curve in the sketch's plane: pick an edge that is not \
                     seen end on",
                    format!(
                        "the projection of the edge made {} curves and used {} the sketch had",
                        made.len(),
                        curves(&report.reused).len()
                    ),
                )));
            }
        };
        // The pick in the sketch's coordinates: moved by the link as the
        // edge is, then onto the sketch's plane.
        let target = self.projection_target(sketch, occurrence, None, &|e: String| {
            invalid(format!("the blend's end in the sketch: {e}"))
        })?;
        let picked = match &target.to_sketch {
            Some(t) => t.apply_point(at),
            None => at,
        };
        let delta = mitcad_vec3::sub(picked, target.frame.origin);
        Ok((
            curve,
            [
                mitcad_vec3::dot(delta, target.frame.x_axis),
                mitcad_vec3::dot(delta, target.frame.y_axis),
            ],
        ))
    }
}
