// SPDX-License-Identifier: MIT
//! Convert to Unlinked Sketch Geometry (mitcad#257): selected projected
//! curves and points become ordinary sketch geometry, free (not fixed), not reference
//! geometry and no longer following their source.
//!
//! - A converted curve takes its points with it, except a point that a
//!   projected curve that stays also uses: that point stays projected
//!   (fixed, still following), and the converted curve stays joined to it.
//! - A selected projected point (a projected vertex) converts the same way
//!   when no projected curve that stays uses it.
//! - The converted entities leave their linked projection; a projection
//!   with nothing left goes, the others keep following their sources with
//!   what is left. A projection made before projections followed by
//!   geometry (an import's, or one of a file of an earlier version) follows
//!   only a source whose curves come back as they were listed, so with some
//!   of its entities converted it keeps its geometry from then on; the
//!   command warns about it.
//! - Constraints and dimensions stay; region keys (made of curve ids) do not
//!   change. A stale curve converted is no longer stale: staleness is about
//!   a projection's entities.
//! - A selected curve an offset made (mitcad#1755) frees that offset: all
//!   of its curves become plain sketch geometry, no longer tied to the
//!   source nor made again from it ([`SketchEdit::free_offset`]).

use std::collections::BTreeSet;

use super::edit::SketchEdit;
use super::{ConstraintUid, Ref};
use crate::ids::EntityUid;

/// What [`SketchEdit::convert_projected`] did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Converted {
    /// The entities that became ordinary sketch geometry: curves, then
    /// points, in the definition's order.
    pub converted: Vec<Ref>,
    /// Points of converted curves, or selected points, that stay projected
    /// because a projected curve that stays uses them.
    pub kept: Vec<EntityUid>,
    /// Selected entities that are not projected, left as they are.
    pub ignored: Vec<Ref>,
    /// The offsets freed because a curve they made was selected
    /// (mitcad#1755); their curves are in `converted`.
    pub offsets: Vec<ConstraintUid>,
    /// The sources of projections that follow only a source like the one
    /// they were made from and lost entities: they keep their geometry from
    /// now on.
    pub unfollowing: Vec<String>,
    /// The linked Convert to Curve records unlinked because one of their
    /// splines was selected (mitcad#4153); their splines are in
    /// `converted`.
    pub curve_fits: Vec<ConstraintUid>,
    /// The airfoils made ordinary geometry (mitcad#6184).
    pub airfoils: Vec<ConstraintUid>,
}

impl SketchEdit<'_> {
    /// Whether an entity is projected geometry: reference geometry, or
    /// listed by a linked projection.
    pub(crate) fn projected(&self, id: EntityUid) -> bool {
        self.def.entity(id).is_some_and(|e| e.reference)
            || self
                .def
                .projections
                .iter()
                .any(|p| p.entities.iter().any(|r| r.uid() == id))
    }

    /// The projected points among `deleting` that a curve of the sketch's
    /// own (not projected) keeps (mitcad#3182): a line drawn from a
    /// projected point before lines got points of their own there uses the
    /// projected point as its end. The curve stays when it is not deleted
    /// and none of its other points is deleted, except other such projected
    /// points; its projected points then become ordinary points of it
    /// ([`SketchEdit::unproject_points`]) instead of going.
    pub(crate) fn projected_points_kept(
        &self,
        deleting: &BTreeSet<EntityUid>,
    ) -> BTreeSet<EntityUid> {
        let candidates: BTreeSet<EntityUid> = deleting
            .iter()
            .copied()
            .filter(|p| self.def.entity(*p).is_some_and(|e| e.is_point()) && self.projected(*p))
            .collect();
        let mut kept = BTreeSet::new();
        for e in &self.def.entities {
            if e.is_point() || deleting.contains(&e.id) || self.projected(e.id) {
                continue;
            }
            let points = e.kind.points();
            let stays = points
                .iter()
                .all(|q| !deleting.contains(q) || candidates.contains(q));
            if stays {
                kept.extend(points.into_iter().filter(|q| candidates.contains(q)));
            }
        }
        kept
    }

    /// Makes projected points ordinary sketch points (mitcad#3182): no
    /// longer reference geometry nor fixed, out of their projections; a
    /// projection with nothing left goes.
    pub(crate) fn unproject_points(&mut self, points: &BTreeSet<EntityUid>) {
        if points.is_empty() {
            return;
        }
        for e in &mut self.def.entities {
            if points.contains(&e.id) {
                e.reference = false;
                e.fixed = false;
            }
        }
        for projection in &mut self.def.projections {
            projection.entities.retain(|r| !points.contains(&r.uid()));
            projection.keep_listed_boundaries();
        }
        self.def.projections.retain(|p| !p.entities.is_empty());
        // Assembly projections (mitcad#3496) likewise, and projections with
        // Projection Link off (mitcad#3836).
        self.forget_in_assembly_projections(points);
        self.forget_in_unlinked_projections(points);
    }

    /// Turns the projected entities among `entities` into ordinary sketch
    /// geometry, and frees the offsets that made the curves among them
    /// (see the module documentation). Refused when none of them is
    /// projected or an offset's, or when nothing would change (every
    /// selected point is used by projected curves that stay).
    pub fn convert_projected(&mut self, entities: &[Ref]) -> Result<Converted, String> {
        let mut out = Converted::default();
        let mut curves: BTreeSet<EntityUid> = BTreeSet::new();
        let mut points: BTreeSet<EntityUid> = BTreeSet::new();
        let mut offset_curves: Vec<EntityUid> = Vec::new();
        let mut fitted: Vec<EntityUid> = Vec::new();
        let mut airfoils: BTreeSet<ConstraintUid> = BTreeSet::new();
        for r in entities {
            let e = self
                .def
                .entity(r.uid())
                .ok_or_else(|| format!("{r} does not exist"))?;
            if e.is_point() != r.is_point() {
                return Err(r.wrong_kind());
            }
            if !self.projected(e.id) {
                if let Some(airfoil) = self.airfoil_of(e.id) {
                    // An airfoil's curve or point (mitcad#6184).
                    airfoils.insert(airfoil.id);
                } else if !e.is_point() && !self.fits_using(&[e.id], false).is_empty() {
                    // A linked Convert to Curve's spline (mitcad#4153).
                    fitted.push(e.id);
                } else if !e.is_point() && !self.offsets_making(&[e.id]).is_empty() {
                    offset_curves.push(e.id);
                } else if !out.ignored.contains(r) {
                    out.ignored.push(*r);
                }
            } else if e.is_point() {
                points.insert(e.id);
            } else {
                curves.insert(e.id);
            }
        }
        if curves.is_empty()
            && points.is_empty()
            && offset_curves.is_empty()
            && fitted.is_empty()
            && airfoils.is_empty()
        {
            return Err(
                "nothing to convert: none of the selected entities is projected geometry, an \
                 offset's curve or an airfoil"
                    .to_owned(),
            );
        }
        // Every spline of each linked Convert to Curve whose spline was
        // selected becomes an ordinary spline (mitcad#4153).
        for id in self.fits_using(&fitted, false) {
            for spline in self.unlink_curve_fit(id)? {
                if let Some(e) = self.def.entity(spline) {
                    out.converted.push(e.as_ref());
                }
            }
            out.curve_fits.push(id);
        }
        // Every curve of each airfoil a curve or point of which was selected
        // (mitcad#6184).
        for id in airfoils {
            for curve in self.unlink_airfoil(id)? {
                out.converted.push(Ref::Curve(curve));
            }
            out.airfoils.push(id);
        }
        if curves.is_empty() && points.is_empty() && offset_curves.is_empty() {
            return Ok(out);
        }
        // Every curve of each offset that made a selected one (mitcad#1755).
        let freed: BTreeSet<EntityUid> = self
            .def
            .offsets
            .iter()
            .filter(|o| o.made().iter().any(|c| offset_curves.contains(c)))
            .flat_map(|o| o.made())
            .collect();
        out.offsets = self.free_offsets_of(&offset_curves)?;
        if curves.is_empty() && points.is_empty() {
            for e in &self.def.entities {
                if freed.contains(&e.id) {
                    out.converted.push(e.as_ref());
                }
            }
            return Ok(out);
        }
        // A projected curve that stays holds its points.
        let held = |p: EntityUid| {
            self.def.entities.iter().any(|e| {
                !e.is_point()
                    && !curves.contains(&e.id)
                    && self.projected(e.id)
                    && e.kind.points().contains(&p)
            })
        };
        let mut candidates: Vec<EntityUid> = Vec::new();
        for e in &self.def.entities {
            if curves.contains(&e.id) {
                for p in e.kind.points() {
                    if !candidates.contains(&p) {
                        candidates.push(p);
                    }
                }
            }
        }
        for e in &self.def.entities {
            if points.contains(&e.id) && !candidates.contains(&e.id) {
                candidates.push(e.id);
            }
        }
        let mut converting: BTreeSet<EntityUid> = curves.clone();
        for p in candidates {
            if !self.projected(p) {
                continue;
            }
            if held(p) {
                out.kept.push(p);
            } else {
                converting.insert(p);
            }
        }
        if converting.is_empty() && out.offsets.is_empty() {
            let names: Vec<String> = out.kept.iter().map(|p| format!("p{}", p.0)).collect();
            return Err(format!(
                "nothing to convert: projected curves that stay use {}; convert them too",
                names.join(", ")
            ));
        }
        // Curves first, then points, as the definition lists them.
        for e in &self.def.entities {
            if (converting.contains(&e.id) || freed.contains(&e.id)) && !e.is_point() {
                out.converted.push(e.as_ref());
            }
        }
        for e in &self.def.entities {
            if converting.contains(&e.id) && e.is_point() {
                out.converted.push(e.as_ref());
            }
        }
        for e in &mut self.def.entities {
            if converting.contains(&e.id) {
                e.reference = false;
                e.fixed = false;
            }
        }
        for projection in &mut self.def.projections {
            let before = projection.entities.len();
            projection
                .entities
                .retain(|r| !converting.contains(&r.uid()));
            // A converted curve is the user's: no longer chosen as a
            // boundary of the outline (mitcad#2551).
            projection.keep_listed_boundaries();
            let lost = projection.entities.len() < before;
            if lost && !projection.entities.is_empty() && !projection.by_geometry {
                out.unfollowing.push(projection.source.to_string());
            }
        }
        self.def.projections.retain(|p| !p.entities.is_empty());
        // A converted entity leaves its assembly projection too (mitcad#3496),
        // and its projection with Projection Link off (mitcad#3836).
        self.forget_in_assembly_projections(&converting);
        self.forget_in_unlinked_projections(&converting);
        Ok(out)
    }
}
