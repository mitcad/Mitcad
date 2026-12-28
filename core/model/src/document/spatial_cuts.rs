// SPDX-License-Identifier: MIT
//! Trim, Extend, Break and Offset of 3D sketch curves in the document
//! (mitcad#6979; the edits themselves are in `mitcad_sketch::spatial_edit`).
//! Each starts from the sketch as it is shown, evaluated here, and is one
//! undo step ([`Document::edit_spatial_sketch`]); each has a preview that
//! changes nothing: the piece Trim would remove, what Extend would add, where
//! Break would split, the curves Offset would make.
//!
//! What an Extend runs to besides the sketch's own curves, a construction
//! plane, a face, another sketch's plane, is found as the On Plane or On Face
//! relation that will hold the new end finds it: a copy of the sketch with a
//! free point under that relation is evaluated. A plane, cylinder, cone,
//! sphere or torus comes back as itself. Of another kind of face comes the
//! plane that touches it next to the point, so the place is found by steps:
//! where the extension meets that plane, and the plane touching the face next
//! to there, until the two agree.

use std::sync::Arc;

use super::spatial_sketches::{SpatialEditError, place, refused};
use super::{DocState, Document, invalid};
use crate::features::FeatureDef;
use crate::features::spatial_sketch::{SpatialSketchDef, SpatialSketchOutput};
use crate::ids::{EntityUid, FeatureUid};
use crate::kernel::Kernel;
use crate::sketch::space_curve::SpaceCurve;
use crate::sketch::spatial::{SpatialConstraintDef, SpatialPlaneRef, SpatialPoint, SpatialSurface};
use crate::sketch::spatial_edit::{
    CutMade, ExtendMade, ShownSketch, SpatialBreakAt, SpatialEdit, SpatialEditReport,
    SpatialExtendTo, SpatialOffsetMade, SpatialOffsetRequest, TrimPick, break_places, extension,
    extension_piece, not_reached, trim_piece,
};

type V3 = [f64; 3];

/// How far the place found on a face may be from it (millimetres), and how
/// many touching planes are tried before it is said not to be met.
const ON_FACE: f64 = 1e-7;
const FACE_STEPS: usize = 32;

/// A 3D sketch as it is shown: its definition where the last solve left it,
/// and the evaluation.
struct Shown {
    position: usize,
    name: String,
    def: SpatialSketchDef,
    output: Arc<SpatialSketchOutput>,
    curves: ShownSketch,
}

impl<K: Kernel> Document<K> {
    fn shown_spatial(&mut self, sketch: FeatureUid) -> Result<Shown, SpatialEditError> {
        let (position, entry) = self.spatial_entry(sketch)?;
        let FeatureDef::SpatialSketch(def) = &entry.def else {
            unreachable!("spatial_entry gives 3D sketches");
        };
        let state = self.state.clone();
        let output = self.probe_spatial(&state, position)?;
        if let Some(failure) = &output.failure {
            return Err(refused(&entry.name, failure.clone()));
        }
        let mut def = def.clone();
        if let Some(solved) = &output.solved {
            def.store_solved(solved);
        }
        let curves = ShownSketch::of(Some(&output)).map_err(invalid)?;
        Ok(Shown {
            position,
            name: entry.name.clone(),
            def,
            output,
            curves,
        })
    }

    /// Trims the piece at each pick (Trim), in one undo step: what each left
    /// of its curve.
    pub fn trim_spatial_curves(
        &mut self,
        sketch: FeatureUid,
        picks: &[TrimPick],
    ) -> Result<(Vec<CutMade>, SpatialEditReport), SpatialEditError> {
        let mut shown = self.shown_spatial(sketch)?;
        self.edit_spatial_sketch(sketch, "Trim", |edit| {
            edit.start_from(Some(&shown.output));
            edit.trim(&mut shown.curves, picks)
        })
    }

    /// The piece Trim would remove at each pick, as points along it.
    pub fn preview_spatial_trim(
        &mut self,
        sketch: FeatureUid,
        picks: &[TrimPick],
    ) -> Result<Vec<Vec<V3>>, SpatialEditError> {
        let shown = self.shown_spatial(sketch)?;
        picks
            .iter()
            .map(|pick| trim_piece(&shown.def, &shown.curves, *pick).map_err(|e| invalid(e).into()))
            .collect()
    }

    /// Splits a curve into pieces that all stay (Break): the paths and curve
    /// lists of later features that name it take them.
    pub fn break_spatial_curve(
        &mut self,
        sketch: FeatureUid,
        curve: EntityUid,
        at: SpatialBreakAt,
    ) -> Result<(CutMade, SpatialEditReport), SpatialEditError> {
        let mut shown = self.shown_spatial(sketch)?;
        self.edit_spatial_sketch(sketch, "Break", |edit| {
            edit.start_from(Some(&shown.output));
            edit.break_curve(&mut shown.curves, curve, at)
        })
    }

    /// Where Break would split the curve.
    pub fn preview_spatial_break(
        &mut self,
        sketch: FeatureUid,
        curve: EntityUid,
        at: SpatialBreakAt,
    ) -> Result<Vec<V3>, SpatialEditError> {
        let shown = self.shown_spatial(sketch)?;
        break_places(&shown.def, &shown.curves, curve, at).map_err(|e| invalid(e).into())
    }

    /// Extends a curve at its end nearest to `at` (Extend) to the next curve
    /// of the sketch, or to a plane or face, which then holds its new end.
    pub fn extend_spatial_curve(
        &mut self,
        sketch: FeatureUid,
        curve: EntityUid,
        at: V3,
        to: Option<&SpatialExtendTo>,
    ) -> Result<(ExtendMade, SpatialEditReport), SpatialEditError> {
        let mut shown = self.shown_spatial(sketch)?;
        let place = match to {
            Some(to) => Some((to, self.extension_place(&shown, curve, at, to)?)),
            None => None,
        };
        self.edit_spatial_sketch(sketch, "Extend", |edit| {
            edit.start_from(Some(&shown.output));
            edit.extend(&mut shown.curves, curve, at, place)
        })
    }

    /// What Extend would add to the curve, as points along it.
    pub fn preview_spatial_extend(
        &mut self,
        sketch: FeatureUid,
        curve: EntityUid,
        at: V3,
        to: Option<&SpatialExtendTo>,
    ) -> Result<Vec<V3>, SpatialEditError> {
        let shown = self.shown_spatial(sketch)?;
        let place = match to {
            Some(to) => Some(self.extension_place(&shown, curve, at, to)?),
            None => None,
        };
        extension_piece(&shown.def, &shown.curves, curve, at, place).map_err(|e| invalid(e).into())
    }

    /// Where the curve's extension first meets `to`.
    fn extension_place(
        &mut self,
        shown: &Shown,
        curve: EntityUid,
        at: V3,
        to: &SpatialExtendTo,
    ) -> Result<V3, SpatialEditError> {
        let path = extension(&shown.def, &shown.curves, curve, at).map_err(invalid)?;
        let missed = || SpatialEditError::from(invalid(not_reached(curve)));
        if let SpatialExtendTo::Plane(SpatialPlaneRef::Frame(axis)) = to {
            let plane = SpatialPlaneRef::frame_surface(*axis);
            return path.first_on(&plane).ok_or_else(missed);
        }
        let mut near = path.from();
        let mut found: Option<V3> = None;
        for _ in 0..FACE_STEPS {
            let surface = self.surface_near(shown, to, near)?;
            if let Some(place) = found
                && surface.distance_to(place).abs() <= ON_FACE
            {
                return Ok(place);
            }
            let place = path.first_on(&surface).ok_or_else(missed)?;
            if !matches!(surface, SpatialSurface::Plane { .. }) {
                return Ok(place); // the face's own surface
            }
            // The next surface tells whether the place is on it.
            found = Some(place);
            near = place;
        }
        Err(missed())
    }

    /// The surface that an On Plane or On Face relation with `to` gives a
    /// point at `near`.
    fn surface_near(
        &mut self,
        shown: &Shown,
        to: &SpatialExtendTo,
        near: V3,
    ) -> Result<SpatialSurface, SpatialEditError> {
        let mut state: DocState = self.state.clone();
        let mut def = shown.def.clone();
        let (point, relation) = (def.next_entity(), def.next_constraint());
        def.points.push(SpatialPoint {
            id: point,
            at: near,
        });
        def.constraints.push(SpatialConstraintDef {
            id: relation,
            kind: to.relation(point),
        });
        place(&mut state, shown.position, def)?;
        let output = self.probe_spatial(&state, shown.position)?;
        if let Some(failure) = &output.failure {
            return Err(refused(&shown.name, failure.clone()));
        }
        output
            .surfaces
            .get(&relation)
            .copied()
            .ok_or_else(|| invalid("the plane or face to extend to was not found").into())
    }

    /// Offsets a chain that lies in one plane, in that plane (Offset).
    pub fn offset_spatial_curves(
        &mut self,
        sketch: FeatureUid,
        request: &SpatialOffsetRequest,
    ) -> Result<(SpatialOffsetMade, SpatialEditReport), SpatialEditError> {
        let shown = self.shown_spatial(sketch)?;
        self.edit_spatial_sketch(sketch, "Offset", |edit| {
            edit.start_from(Some(&shown.output));
            edit.offset(&shown.curves, request)
        })
    }

    /// The curves Offset would make, as points along each, and the normal of
    /// their plane.
    pub fn preview_spatial_offset(
        &mut self,
        sketch: FeatureUid,
        request: &SpatialOffsetRequest,
    ) -> Result<(Vec<Vec<V3>>, V3), SpatialEditError> {
        let shown = self.shown_spatial(sketch)?;
        let mut params = self.state.parameters.clone();
        let mut edit = SpatialEdit::new(shown.def.clone(), &mut params, sketch, &shown.name);
        let made = edit.offset(&shown.curves, request).map_err(invalid)?;
        let (def, _, _) = edit.finish().map_err(invalid)?;
        let mut value = |id| params.value(id).ok_or_else(|| "no value".to_owned());
        let solved = def
            .build_with(&mut value, &shown.output.inputs())
            .and_then(|mut model| model.solve())
            .map_err(|failure| refused(&shown.name, failure))?;
        let after = SpatialSketchOutput {
            curves: def.curves.iter().map(|c| (c.id, c.clone())).collect(),
            solved: Some(solved),
            ..(*shown.output).clone()
        };
        let lines = made
            .curves
            .iter()
            .filter_map(|c| SpaceCurve::of(&after.local_curve(*c)?))
            .map(|c| {
                let (lo, hi) = c.domain();
                c.points_between(lo, hi)
            })
            .collect();
        Ok((lines, made.normal))
    }
}
