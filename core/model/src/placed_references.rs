// SPDX-License-Identifier: MIT
//! References kept beside the timeline as geometry with the occurrence it
//! was picked at (mitcad#6507): the plane of an image reference, what the
//! direction of gravity was taken from, and the bodies and picks of CAM
//! setups, operations and nests (`cam/references.rs`). Each is listed as a
//! [`PlacedReference`], so that Make Unique (`document/copy/beside.rs`) and
//! the moves (`document/follow_placed.rs`) rewrite them all alike: a store
//! that keeps such a reference is added to
//! `DocState::placed_references_mut`, and both follow it, and so do the
//! renames (mitcad#6508).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::features::OccurrencePath;
use crate::features::construction::plane::fixed_in;
use crate::features::geom_ref::GeomRef;
use crate::ids::{BodyUid, FeatureUid};
use crate::topo::{EdgeName, FaceName, RegionKey};
use crate::transform::Transform;

/// The body or the feature a reference is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum About {
    Body(BodyUid),
    /// A sketch, construction geometry or another feature.
    Feature(FeatureUid),
}

impl About {
    /// None for geometry that no feature made: origins and fixed geometry.
    pub(crate) fn geometry(geometry: &GeomRef) -> Option<Self> {
        match geometry {
            GeomRef::Face { body, .. }
            | GeomRef::Edge { body, .. }
            | GeomRef::Vertex { body, .. }
            | GeomRef::Body(body) => Some(Self::Body(*body)),
            GeomRef::Datum(feature)
            | GeomRef::SketchCurves {
                sketch: feature, ..
            }
            | GeomRef::SketchPoint {
                sketch: feature, ..
            }
            | GeomRef::Mount { feature, .. }
            | GeomRef::FeatureCurve(feature) => Some(Self::Feature(*feature)),
            GeomRef::Origin(_)
            | GeomRef::FixedPlane { .. }
            | GeomRef::FixedAxis { .. }
            | GeomRef::FixedPoint(_) => None,
        }
    }

    /// Whether it is one of `features`, one of `bodies` or a body that one
    /// of `features` made.
    pub(crate) fn is_among(self, features: &BTreeSet<FeatureUid>, bodies: &[BodyUid]) -> bool {
        match self {
            Self::Body(body) => bodies.contains(&body) || features.contains(&body.feature),
            Self::Feature(feature) => features.contains(&feature),
        }
    }
}

/// The names a reference holds, as one value: what renames the references
/// in a value's JSON form renames a face or an edge beside its body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) enum Named {
    Geometry(GeomRef),
    Point {
        geometry: GeomRef,
        copies_of: Vec<BodyUid>,
    },
    Body {
        body: BodyUid,
        face: Option<FaceName>,
        edges: Vec<EdgeName>,
    },
    Feature {
        feature: FeatureUid,
        region: Option<RegionKey>,
    },
}

/// Where a store keeps the names.
enum Names<'a> {
    Geometry(&'a mut GeomRef),
    /// A CAM operation's point, with the bodies whose copies on a nest's
    /// sheet a fixed one goes with (mitcad#6681).
    Point {
        geometry: &'a mut GeomRef,
        copies_of: &'a mut Vec<BodyUid>,
    },
    Body {
        body: &'a mut BodyUid,
        face: Option<&'a mut FaceName>,
        edges: Option<&'a mut Vec<EdgeName>>,
    },
    Feature {
        feature: &'a mut FeatureUid,
        region: Option<&'a mut RegionKey>,
    },
}

/// How a store keeps the occurrence, a path from the design's root.
enum Place<'a> {
    /// None: the only placement of the geometry's component.
    Chosen(&'a mut Option<OccurrencePath>),
    /// Empty: the root's own, or (CAM's) the only placement.
    Plain(&'a mut OccurrencePath),
    /// Not kept: the only placement.
    Only,
}

/// A reference where its store keeps it.
pub(crate) struct PlacedReference<'a> {
    names: Names<'a>,
    place: Place<'a>,
}

impl<'a> PlacedReference<'a> {
    pub(crate) fn chosen(
        geometry: &'a mut GeomRef,
        occurrence: &'a mut Option<OccurrencePath>,
    ) -> Self {
        Self {
            names: Names::Geometry(geometry),
            place: Place::Chosen(occurrence),
        }
    }

    pub(crate) fn geometry(geometry: &'a mut GeomRef, occurrence: &'a mut OccurrencePath) -> Self {
        Self {
            names: Names::Geometry(geometry),
            place: Place::Plain(occurrence),
        }
    }

    pub(crate) fn point(
        geometry: &'a mut GeomRef,
        copies_of: &'a mut Vec<BodyUid>,
        occurrence: &'a mut OccurrencePath,
    ) -> Self {
        Self {
            names: Names::Point {
                geometry,
                copies_of,
            },
            place: Place::Plain(occurrence),
        }
    }

    /// Geometry whose occurrence is not kept.
    pub(crate) fn only(geometry: &'a mut GeomRef) -> Self {
        Self {
            names: Names::Geometry(geometry),
            place: Place::Only,
        }
    }

    pub(crate) fn body(
        body: &'a mut BodyUid,
        face: Option<&'a mut FaceName>,
        occurrence: &'a mut OccurrencePath,
    ) -> Self {
        Self {
            names: Names::Body {
                body,
                face,
                edges: None,
            },
            place: Place::Plain(occurrence),
        }
    }

    pub(crate) fn edges(
        body: &'a mut BodyUid,
        edges: &'a mut Vec<EdgeName>,
        occurrence: &'a mut OccurrencePath,
    ) -> Self {
        Self {
            names: Names::Body {
                body,
                face: None,
                edges: Some(edges),
            },
            place: Place::Plain(occurrence),
        }
    }

    pub(crate) fn feature(
        feature: &'a mut FeatureUid,
        region: Option<&'a mut RegionKey>,
        occurrence: &'a mut OccurrencePath,
    ) -> Self {
        Self {
            names: Names::Feature { feature, region },
            place: Place::Plain(occurrence),
        }
    }

    /// A sketch's region without an occurrence.
    pub(crate) fn region(sketch: &'a mut FeatureUid, region: &'a mut RegionKey) -> Self {
        Self {
            names: Names::Feature {
                feature: sketch,
                region: Some(region),
            },
            place: Place::Only,
        }
    }

    pub(crate) fn about(&self) -> Option<About> {
        match &self.names {
            Names::Geometry(geometry) | Names::Point { geometry, .. } => About::geometry(geometry),
            Names::Body { body, .. } => Some(About::Body(**body)),
            Names::Feature { feature, .. } => Some(About::Feature(**feature)),
        }
    }

    pub(crate) fn named(&self) -> Named {
        match &self.names {
            Names::Geometry(geometry) => Named::Geometry((**geometry).clone()),
            Names::Point {
                geometry,
                copies_of,
            } => Named::Point {
                geometry: (**geometry).clone(),
                copies_of: (**copies_of).clone(),
            },
            Names::Body { body, face, edges } => Named::Body {
                body: **body,
                face: face.as_deref().cloned(),
                edges: edges.as_deref().cloned().unwrap_or_default(),
            },
            Names::Feature { feature, region } => Named::Feature {
                feature: **feature,
                region: region.as_deref().cloned(),
            },
        }
    }

    /// Takes the names of `named`, which [`PlacedReference::named`] gave.
    pub(crate) fn set_named(&mut self, named: Named) {
        match (&mut self.names, named) {
            (Names::Geometry(kept), Named::Geometry(geometry)) => **kept = geometry,
            (
                Names::Point {
                    geometry,
                    copies_of,
                },
                Named::Point {
                    geometry: new_geometry,
                    copies_of: new_copies_of,
                },
            ) => {
                **geometry = new_geometry;
                **copies_of = new_copies_of;
            }
            (
                Names::Body { body, face, edges },
                Named::Body {
                    body: new_body,
                    face: new_face,
                    edges: new_edges,
                },
            ) => {
                **body = new_body;
                if let (Some(face), Some(new)) = (face, new_face) {
                    **face = new;
                }
                if let Some(edges) = edges {
                    **edges = new_edges;
                }
            }
            (
                Names::Feature { feature, region },
                Named::Feature {
                    feature: new_feature,
                    region: new_region,
                },
            ) => {
                **feature = new_feature;
                if let (Some(region), Some(new)) = (region, new_region) {
                    **region = new;
                }
            }
            _ => {}
        }
    }

    /// An origin datum, or fixed geometry, becomes the fixed geometry where
    /// `place` takes it (mitcad#6508: its occurrence goes, and it is read in
    /// the coordinates of the component above); whether it was one.
    pub(crate) fn fix(&mut self, place: &Transform) -> bool {
        let (Names::Geometry(geometry) | Names::Point { geometry, .. }) = &mut self.names else {
            return false;
        };
        let Some(fixed) = fixed_in(geometry, place) else {
            return false;
        };
        **geometry = fixed;
        true
    }

    /// The geometry, for a reference that is kept as one.
    pub(crate) fn picked(&self) -> Option<&GeomRef> {
        match &self.names {
            Names::Geometry(geometry) | Names::Point { geometry, .. } => Some(&**geometry),
            Names::Body { .. } | Names::Feature { .. } => None,
        }
    }

    /// The fixed geometry `fixed`, taken by `place`, in place of a datum or
    /// a sketch line that is gone (mitcad#6512); whether it could be.
    pub(crate) fn freeze(&mut self, fixed: &GeomRef, place: &Transform) -> bool {
        let (Names::Geometry(geometry) | Names::Point { geometry, .. }, Some(fixed)) =
            (&mut self.names, fixed_in(fixed, place))
        else {
            return false;
        };
        **geometry = fixed;
        true
    }

    /// The bodies whose copies on a nest's sheet the point goes with when it
    /// is fixed (mitcad#6681); None for what is no such point.
    pub(crate) fn copies_of_mut(&mut self) -> Option<&mut Vec<BodyUid>> {
        match &mut self.names {
            Names::Point { copies_of, .. } => Some(&mut **copies_of),
            Names::Geometry(_) | Names::Body { .. } | Names::Feature { .. } => None,
        }
    }

    /// Whether it says where it was picked, or can: false when its store
    /// keeps no occurrence for it.
    pub(crate) fn keeps_place(&self) -> bool {
        !matches!(self.place, Place::Only)
    }

    /// Seen at `path` from now on.
    pub(crate) fn set_occurrence(&mut self, path: OccurrencePath) {
        match &mut self.place {
            Place::Chosen(kept) => **kept = Some(path),
            Place::Plain(kept) => **kept = path,
            Place::Only => {}
        }
    }

    /// The occurrence kept; None where none is.
    pub(crate) fn occurrence(&self) -> Option<&OccurrencePath> {
        match &self.place {
            Place::Chosen(path) => (**path).as_ref(),
            Place::Plain(path) => Some(&**path),
            Place::Only => None,
        }
    }

    pub(crate) fn occurrence_mut(&mut self) -> Option<&mut OccurrencePath> {
        match &mut self.place {
            Place::Chosen(path) => (**path).as_mut(),
            Place::Plain(path) => Some(&mut **path),
            Place::Only => None,
        }
    }
}
