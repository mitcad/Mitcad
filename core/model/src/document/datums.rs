// SPDX-License-Identifier: MIT
//! The datums of construction features at the timeline marker, and
//! references resolved against the document (for analysis queries).

use std::sync::Arc;

use super::Document;
use crate::datum::{Datum, DatumAxis, DatumPlane, Vec3};
use crate::features::construction::drawn::DEFAULT_SIZE;
use crate::features::construction::{DisplaySize, DrawnExtent, DrawnSource};
use crate::features::geom_ref::{self, GeomRef, Resolver};
use crate::features::{Extras, SketchOutput};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::sweeps::PathCurve;
use mitcad_vec3::{add, scale};

/// The curve of a feature that makes one (an Intersection Curve's,
/// mitcad#1405, or any other curve feature's, see
/// [`Document::feature_curves`]), its pieces in order along it, in its
/// component's coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct FeatureCurveView {
    pub uid: FeatureUid,
    pub name: String,
    pub curve: Arc<Vec<PathCurve>>,
}

/// A construction feature's datum.
#[derive(Debug, Clone, PartialEq)]
pub struct DatumView {
    pub uid: FeatureUid,
    pub name: String,
    pub datum: Datum,
}

impl<K: Kernel> Document<K> {
    /// The datum of a construction feature before the marker, if it
    /// evaluated.
    pub fn datum(&self, uid: FeatureUid) -> Option<Datum> {
        self.result.datums.get(&uid).map(|d| d.value)
    }

    /// The datums before the marker, in timeline order.
    pub fn datums(&self) -> Vec<DatumView> {
        self.state
            .features
            .iter()
            .filter_map(|entry| {
                Some(DatumView {
                    uid: entry.uid,
                    name: entry.name.clone(),
                    datum: self.datum(entry.uid)?,
                })
            })
            .collect()
    }

    /// The curve of a feature that makes one before the marker (an
    /// Intersection Curve, mitcad#1405, or another curve feature, see
    /// [`Document::feature_curves`]), its pieces in order along it, in its
    /// component's coordinates; None when it did not evaluate or failed.
    pub fn feature_curve(&self, uid: FeatureUid) -> Option<Arc<Vec<PathCurve>>> {
        let output = self.feature_result(uid)?.output.as_deref()?;
        if output.result.is_err() {
            return None;
        }
        output.extras.curve.clone()
    }

    /// The curves of the features that make one before the marker
    /// (`FeatureDef::makes_curve`: Intersection Curve, mitcad#1405, Helix
    /// Curve, mitcad#1777, Isoparametric Curve, Blend Curve, Reference
    /// Edges, 3D Equation Curve, Curve on Face, Offset Curve, Composite
    /// Curve, Curve Through Points, Silhouette Curve, a cosmetic weld's
    /// runs and a Move of curves), in timeline order, with their names.
    /// A curve a Move before the marker moved without a copy (mitcad#3223)
    /// is not listed: it is drawn where the Move put it, as the Move's own.
    pub fn feature_curves(&self) -> Vec<FeatureCurveView> {
        let moved: Vec<FeatureUid> = self.moved_curves();
        self.state
            .features
            .iter()
            .filter(|entry| entry.def.makes_curve() && !moved.contains(&entry.uid))
            .filter_map(|entry| {
                Some(FeatureCurveView {
                    uid: entry.uid,
                    name: entry.name.clone(),
                    curve: self.feature_curve(entry.uid)?,
                })
            })
            .collect()
    }

    /// The curve features that Moves before the marker moved without a
    /// copy, where those Moves made their curves (mitcad#3223).
    fn moved_curves(&self) -> Vec<FeatureUid> {
        self.state
            .features
            .iter()
            .filter_map(|entry| match &entry.def {
                crate::features::FeatureDef::Move(m) if !m.copy && !m.curves.is_empty() => {
                    self.feature_curve(entry.uid).map(|_| &m.curves)
                }
                _ => None,
            })
            .flatten()
            .copied()
            .collect()
    }

    /// Where a construction plane or axis before the marker is drawn
    /// (mitcad#1827): at its resize handles' size where they set one
    /// (mitcad#1748), about the middle of what it is made from; else over
    /// what it is made from; else the default size
    /// ([`DEFAULT_SIZE`]) centred on its origin (or on the point a plane is
    /// made through). A plane's rectangle moved from there by its stored
    /// shift (mitcad#8084). None for another datum (a point, a joint
    /// origin) or a feature without a datum.
    pub fn datum_drawn(&self, uid: FeatureUid) -> Option<(DrawnExtent, DrawnSource)> {
        let entry = self.feature(uid)?;
        if !super::has_display_size(&entry.def) {
            return None;
        }
        let datum = self.datum(uid)?;
        let extras = self
            .feature_result(uid)
            .and_then(|result| result.output.as_deref())
            .map(|output| &output.extras);
        drawn_at(
            &datum,
            extras,
            self.datum_display_size(uid),
            self.datum_display_offset(uid),
        )
    }

    /// Where the previewed construction plane or axis is drawn, as
    /// [`Self::datum_drawn`] gives the finished one: an edited feature at
    /// its own display size where it has one. `size` is the display size
    /// the panel's Display Size gives instead (mitcad#4634): `Some(None)`
    /// draws it fitted (the field cleared), `Some(Some(size))` at that size,
    /// None at the edited feature's own; `offset` likewise the shift of a
    /// plane's rectangle (mitcad#8084).
    pub fn preview_drawn(
        &self,
        size: Option<Option<DisplaySize>>,
        offset: Option<Option<[f64; 2]>>,
    ) -> Option<(DrawnExtent, DrawnSource)> {
        let preview = self.preview.as_ref()?;
        let datum = preview.result.datums.get(&preview.uid).map(|d| d.value)?;
        let extras = preview
            .result
            .result(preview.uid)
            .and_then(|result| result.output.as_deref())
            .map(|output| &output.extras);
        let size = size.unwrap_or_else(|| self.datum_display_size(preview.uid));
        let offset = offset.unwrap_or_else(|| self.datum_display_offset(preview.uid));
        drawn_at(&datum, extras, size, offset)
    }

    /// Where the previewed Plane Along Path's path begins and ends as the
    /// plane reaches them (mitcad#3529), in the coordinates of its datum;
    /// the previewed Point Along Path's alike (mitcad#4639). None for
    /// another feature or when the preview failed.
    pub fn preview_path_limits(&self) -> Option<crate::features::construction::PathLimits> {
        let preview = self.preview.as_ref()?;
        let output = preview.result.result(preview.uid)?.output.as_deref()?;
        if output.result.is_err() {
            return None;
        }
        output.extras.path_limits
    }

    /// The datum of the previewed construction feature.
    pub fn preview_datum(&self) -> Option<Datum> {
        let preview = self.preview.as_ref()?;
        preview.result.datums.get(&preview.uid).map(|d| d.value)
    }

    /// The curve of the previewed Intersection Curve (mitcad#1496), as
    /// [`Self::feature_curve`] gives the finished one: its pieces in order
    /// along it, in its component's coordinates; None for another feature
    /// or when the preview failed.
    pub fn preview_curve(&self) -> Option<Arc<Vec<PathCurve>>> {
        let preview = self.preview.as_ref()?;
        let output = preview.result.result(preview.uid)?.output.as_deref()?;
        if output.result.is_err() {
            return None;
        }
        output.extras.curve.clone()
    }

    /// How the previewed Composite Curve runs (mitcad#3866): its length,
    /// whether it closes, its start and its direction there, for its
    /// panel's readout and start marker; None for another feature or when
    /// the preview failed.
    pub fn preview_composite_run(&self) -> Option<crate::features::CurveRun> {
        let preview = self.preview.as_ref()?;
        let entry = preview
            .state
            .features
            .iter()
            .find(|entry| entry.uid == preview.uid)?;
        if !matches!(entry.def, crate::features::FeatureDef::CompositeCurve(_)) {
            return None;
        }
        crate::features::curve_run(&self.preview_curve()?)
    }

    /// How the previewed Curve Through Points runs (mitcad#4130): its
    /// length, its start and end and its direction at the start, for its
    /// panel's readout and its Start and End markers; None for another
    /// feature or when the preview failed.
    pub fn preview_through_points_run(&self) -> Option<crate::features::CurveRun> {
        let preview = self.preview.as_ref()?;
        let entry = preview
            .state
            .features
            .iter()
            .find(|entry| entry.uid == preview.uid)?;
        if !matches!(
            entry.def,
            crate::features::FeatureDef::CurveThroughPoints(_)
        ) {
            return None;
        }
        crate::features::curve_run(&self.preview_curve()?)
    }

    /// Where the previewed Curve on Face's held ends lie (mitcad#4413): its
    /// curve's start and end where those are held, in its component's
    /// coordinates, for its panel's markers of the held ends; None for
    /// another feature, a curve with both ends free or when the preview
    /// failed.
    pub fn preview_curve_on_face_held(
        &self,
    ) -> Option<crate::features::curve_on_face::CurveOnFaceHeld> {
        let preview = self.preview.as_ref()?;
        let entry = preview
            .state
            .features
            .iter()
            .find(|entry| entry.uid == preview.uid)?;
        let crate::features::FeatureDef::CurveOnFace(def) = &entry.def else {
            return None;
        };
        crate::features::curve_on_face::held_ends(def, &self.preview_curve()?)
    }

    pub fn resolver(&self) -> DocResolver<'_, K> {
        DocResolver { document: self }
    }

    /// A plane reference at the marker (see [`GeomRef`]).
    pub fn resolve_plane(&self, reference: &GeomRef) -> Result<DatumPlane, String> {
        geom_ref::resolve_plane(&mut self.resolver(), reference)
    }

    /// An axis reference at the marker.
    pub fn resolve_axis(&self, reference: &GeomRef) -> Result<DatumAxis, String> {
        geom_ref::resolve_axis(&mut self.resolver(), reference)
    }

    /// A point reference at the marker.
    pub fn resolve_point(&self, reference: &GeomRef) -> Result<Vec3, String> {
        geom_ref::resolve_point(&mut self.resolver(), reference)
    }

    /// A point of a path and its tangent at the marker, as a Plane Along
    /// Path reads it (mitcad#3981: an import reads a curve's ends and its
    /// directions there).
    pub fn resolve_path_point(
        &self,
        path: &crate::features::PathRef,
        at: crate::datum::PathParameter,
    ) -> Result<crate::datum::PathPoint, String> {
        geom_ref::resolve_path(&mut self.resolver(), path, at)
    }

    /// The length of a path at the marker (mm), as
    /// [`Document::resolve_path_point`] measures along it (mitcad#7141: an
    /// import spreads a pattern's copies over it).
    pub fn resolve_path_length(&self, path: &crate::features::PathRef) -> Result<f64, String> {
        geom_ref::resolve_path_length(&mut self.resolver(), path)
    }
}

/// Where a datum is drawn: at the stored size about the middle of its
/// fitted extent (or its origin, or the point it is made through), else its
/// fitted extent, else the default size there (mitcad#1827); a plane's
/// rectangle moved from there by `offset` along the plane's x and y axes
/// (mitcad#8084).
fn drawn_at(
    datum: &Datum,
    extras: Option<&Extras>,
    stored: Option<DisplaySize>,
    offset: Option<[f64; 2]>,
) -> Option<(DrawnExtent, DrawnSource)> {
    use DrawnSource as S;
    let fitted = extras.and_then(|extras| extras.drawn);
    let centred = |size: DisplaySize| {
        let extent = DrawnExtent::centred(datum, size)?;
        Some(match extras.and_then(|extras| extras.drawn_about) {
            Some(point) => extent.about(point),
            None => extent,
        })
    };
    let (extent, source) = match (fitted, stored) {
        (Some(fitted), Some(size)) => (fitted.sized(size), S::DisplaySize),
        (None, Some(size)) => (centred(size)?, S::DisplaySize),
        (Some(fitted), None) => (fitted, S::Fitted),
        (None, None) => (centred(DEFAULT_SIZE.into())?, S::Default),
    };
    let extent = match (offset, datum) {
        (Some([x, y]), Datum::Plane(plane)) => {
            extent.moved(add(scale(plane.x_axis, x), scale(plane.y_axis, y)))
        }
        _ => extent,
    };
    Some((extent, source))
}

/// Resolves references at the timeline marker.
pub struct DocResolver<'a, K: Kernel> {
    document: &'a Document<K>,
}

impl<K: Kernel> Resolver for DocResolver<'_, K> {
    type Kernel = K;

    fn kernel(&self) -> &K {
        self.document.kernel()
    }

    fn sheets(&self) -> Option<&crate::sheet::SheetStates> {
        Some(&self.document.result.sheets)
    }

    fn name(&self, uid: FeatureUid) -> String {
        self.document
            .feature(uid)
            .map_or_else(|| uid.to_string(), |f| f.name.clone())
    }

    fn datum(&mut self, uid: FeatureUid) -> Result<Datum, String> {
        self.document.datum(uid).ok_or_else(|| {
            let name = self.name(uid);
            match self.document.feature(uid) {
                None => format!("feature {uid} does not exist"),
                Some(_) => format!("{name} has no result at the timeline marker"),
            }
        })
    }

    fn joint_origin(&self, uid: FeatureUid) -> bool {
        self.document
            .feature(uid)
            .is_some_and(|f| matches!(f.def, crate::features::FeatureDef::JointOrigin(_)))
    }

    fn shape(&mut self, body: BodyUid) -> Result<K::Shape, String> {
        self.document
            .body_shape(body)
            .cloned()
            .ok_or_else(|| format!("body {body} does not exist at the timeline marker"))
    }

    fn sketch(&mut self, uid: FeatureUid) -> Result<Arc<SketchOutput>, String> {
        self.document
            .result
            .sketches
            .get(&uid)
            .map(|s| s.value.clone())
            .ok_or_else(|| format!("{} has no result at the timeline marker", self.name(uid)))
    }

    fn mount(
        &mut self,
        feature: FeatureUid,
        name: &str,
    ) -> Result<crate::transform::Transform, String> {
        let label = self.name(feature);
        crate::features::derived_part::mount_frame(
            &self.document.result.results,
            feature,
            name,
            &label,
        )
    }

    fn feature_curve(&mut self, feature: FeatureUid) -> Result<Arc<Vec<PathCurve>>, String> {
        self.document
            .feature_curve(feature)
            .ok_or_else(|| format!("{} has no curve at the timeline marker", self.name(feature)))
    }

    // A 3D sketch's curves and points (mitcad#1550).
    fn spatial_path(
        &mut self,
        path: &crate::features::spatial_path::SpatialPath,
    ) -> Result<Vec<PathCurve>, String> {
        use crate::features::spatial_path::{pieces, route};
        let name = self.name(path.sketch);
        let (Some(def), Some(output)) = (
            self.document.spatial_sketch_def(path.sketch),
            self.document.spatial_sketch(path.sketch),
        ) else {
            return Err(format!("{name} has no result at the timeline marker"));
        };
        let legs = route(def, path, &name, &|p| output.point(p))?;
        pieces(output, &legs, &name)
    }

    fn spatial_entity(
        &mut self,
        sketch: FeatureUid,
        entity: crate::sketch::Ref,
    ) -> Option<Result<crate::kernel::Curve3, String>> {
        self.document.spatial_sketch_def(sketch)?;
        let name = self.name(sketch);
        Some(
            self.document
                .spatial_sketch(sketch)
                .and_then(|output| output.entity_curve(entity))
                .ok_or_else(|| format!("{name} has no {entity} at the timeline marker")),
        )
    }
}
