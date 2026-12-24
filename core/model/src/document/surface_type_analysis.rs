// SPDX-License-Identifier: MIT
//! Surface Type Analysis kept in the document (mitcad#5960): the faces of
//! bodies, or faces picked, by the type of their surface, listed in the
//! browser's Analysis folder and saved in the design file as the other
//! analyses (`analyses.rs`). The classes are worked out by the
//! `surface_type_analysis` query (`mitcad_model_api`'s `surface_types.rs`)
//! from what the kernel tells of each face
//! ([`crate::kernel::Kernel::face_surface_types`]); here are the
//! definition, its check, the classes and what it refers to at the
//! timeline marker.

use serde::{Deserialize, Serialize};

use super::{Document, SurfaceTarget};
use crate::features::geom_ref::GeomRef;
use crate::ids::BodyUid;
use crate::kernel::{FaceSurfaceType, Kernel};

/// Surface Type Analysis (mitcad#5960): each face colored by its surface's
/// class ([`SurfaceClass`]). On bodies (all their faces) or on faces of
/// other bodies, as the surface quality analyses take them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SurfaceTypeAnalysis {
    /// Bodies analysed whole.
    #[serde(default)]
    pub bodies: Vec<BodyUid>,
    /// Faces of other bodies, each analysed on its own; they follow the
    /// model by their topological names.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<GeomRef>,
}

impl SurfaceTypeAnalysis {
    /// Why the settings cannot be kept, if they cannot (not the geometry).
    pub(crate) fn check(&self) -> Result<(), String> {
        super::surface_analyses::check_targets("surface type analysis", &self.bodies, &self.faces)
    }
}

/// The classes of Surface Type Analysis, in the order the answers and the
/// legend list them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SurfaceClass {
    Planar,
    Cylindrical,
    Conical,
    Spherical,
    Toroidal,
    /// B-spline and Bezier surfaces on no analytic surface.
    Spline,
    /// Surfaces of revolution and of extrusion, offset surfaces, any other
    /// surface and a mesh body's facets.
    Other,
}

impl SurfaceClass {
    /// Every class, in the answers' order.
    pub const ALL: [Self; 7] = [
        Self::Planar,
        Self::Cylindrical,
        Self::Conical,
        Self::Spherical,
        Self::Toroidal,
        Self::Spline,
        Self::Other,
    ];

    /// The class in the answers' words: `planar`, `cylindrical`, `conical`,
    /// `spherical`, `toroidal`, `spline`, `other`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Planar => "planar",
            Self::Cylindrical => "cylindrical",
            Self::Conical => "conical",
            Self::Spherical => "spherical",
            Self::Toroidal => "toroidal",
            Self::Spline => "spline",
            Self::Other => "other",
        }
    }

    /// The class of an analytic surface's type (`plane` to `torus`).
    fn analytic(kind: &str) -> Option<Self> {
        match kind {
            "plane" => Some(Self::Planar),
            "cylinder" => Some(Self::Cylindrical),
            "cone" => Some(Self::Conical),
            "sphere" => Some(Self::Spherical),
            "torus" => Some(Self::Toroidal),
            _ => None,
        }
    }

    /// A face's class, and whether it is a spline face that lies on the
    /// class' analytic surface (within 1e-7 mm, the kernel's
    /// recognition): such a face is in that surface's class.
    pub fn of(face: &FaceSurfaceType) -> (Self, bool) {
        if let Some(class) = face.analytic.as_deref().and_then(Self::analytic) {
            return (class, true);
        }
        let class = Self::analytic(&face.surface).unwrap_or(match face.surface.as_str() {
            "spline" | "bspline" | "bezier" => Self::Spline,
            _ => Self::Other,
        });
        (class, false)
    }
}

impl<K: Kernel> Document<K> {
    /// The bodies of a Surface Type Analysis at the marker with their faces
    /// analysed (none: the whole body), as the surface quality analyses'
    /// ([`Document::surface_targets`]); or why a body or a face is not
    /// there.
    pub fn surface_type_targets(
        &self,
        def: &SurfaceTypeAnalysis,
    ) -> Result<Vec<SurfaceTarget>, String> {
        let targets = self.surface_targets(&def.bodies, &def.faces)?;
        for target in &targets {
            let Some(shape) = self.body_shape(target.body) else {
                return Err(format!(
                    "body {} does not exist at the timeline marker",
                    target.body
                ));
            };
            for face in &target.faces {
                // A kernel that cannot count faces leaves it to the query.
                if self.kernel().count_faces(shape, face).is_ok_and(|n| n == 0) {
                    return Err(format!(
                        "body {} has no face {face} at the timeline marker",
                        target.body
                    ));
                }
            }
        }
        Ok(targets)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(surface: &str, analytic: Option<&str>) -> FaceSurfaceType {
        FaceSurfaceType {
            surface: surface.to_owned(),
            analytic: analytic.map(str::to_owned),
        }
    }

    #[test]
    fn each_surface_type_has_its_class() {
        let cases = [
            ("plane", SurfaceClass::Planar),
            ("cylinder", SurfaceClass::Cylindrical),
            ("cone", SurfaceClass::Conical),
            ("sphere", SurfaceClass::Spherical),
            ("torus", SurfaceClass::Toroidal),
            ("spline", SurfaceClass::Spline),
            ("bspline", SurfaceClass::Spline),
            ("bezier", SurfaceClass::Spline),
            ("revolution", SurfaceClass::Other),
            ("extrusion", SurfaceClass::Other),
            ("offset", SurfaceClass::Other),
            ("other", SurfaceClass::Other),
            ("mesh", SurfaceClass::Other),
        ];
        for (surface, class) in cases {
            assert_eq!(
                SurfaceClass::of(&face(surface, None)),
                (class, false),
                "{surface}"
            );
        }
    }

    #[test]
    fn a_spline_on_an_analytic_surface_is_in_its_class() {
        assert_eq!(
            SurfaceClass::of(&face("spline", Some("cylinder"))),
            (SurfaceClass::Cylindrical, true)
        );
        assert_eq!(
            SurfaceClass::of(&face("spline", Some("torus"))),
            (SurfaceClass::Toroidal, true)
        );
        assert_eq!(
            SurfaceClass::of(&face("spline", Some("plane"))),
            (SurfaceClass::Planar, true)
        );
    }

    #[test]
    fn the_classes_have_their_words_in_order() {
        let names: Vec<&str> = SurfaceClass::ALL.iter().map(|c| c.name()).collect();
        assert_eq!(
            names,
            [
                "planar",
                "cylindrical",
                "conical",
                "spherical",
                "toroidal",
                "spline",
                "other"
            ]
        );
    }
}
