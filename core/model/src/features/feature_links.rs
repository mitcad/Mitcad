// SPDX-License-Identifier: MIT
//! Every link of a feature to geometry of other components (mitcad#6459),
//! in one place: what reads the links (the occurrences a feature refers
//! to, the design policy, the reference checks) and what rewrites them
//! (copies, occurrences and features moved to other components, a
//! component saved as a design or replaced by a link, history discarded)
//! goes through [`FeatureDef::links`], [`FeatureDef::links_mut`] and
//! [`FeatureDef::link_places_mut`] rather than through a list of feature
//! types of its own.
//!
//! The match names every feature type without a wildcard arm, so that a
//! new one says where it keeps its links before it compiles. Occurrence
//! paths that are no links (a joint's sides, an Envelope's source, a move's
//! points, a pattern's sources) are in `joints.rs`.

use std::collections::{BTreeMap, BTreeSet};

use super::sketch::{SketchPlane, topo_features};
use super::spatial_sketch::{SpatialSource, sources_of, sources_of_mut};
use super::{FeatureDef, GeomRef, LoftSectionDef, PatternBoundary, References};
use crate::datum::OriginDatum;
use crate::ids::{BodyUid, FeatureUid};
use crate::links::OccurrenceLink;
use crate::sketch::Projection;

/// What a link is to its feature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[doc(hidden)]
pub enum LinkKind {
    /// The plane a sketch lies on.
    Attachment,
    /// Any other geometry the feature reads.
    Reference,
    /// Where geometry was that the feature does not read now but can be
    /// linked to again: a projection with Projection Link off
    /// (mitcad#3836), a detached reference's source (mitcad#3200), a panel
    /// slot's profile. It follows what moves, and is neither a dependency
    /// nor governed by the design policy.
    Remembered,
}

/// What a link's geometry is, as the definition names it beside the link.
#[derive(Debug, Clone, PartialEq)]
#[doc(hidden)]
pub enum LinkKey {
    /// A body.
    Body(BodyUid),
    /// A sketch, construction geometry, a curve feature or a mated spline.
    Feature(FeatureUid),
    /// A face, edge or vertex, or bodies: the features their names hold.
    Geometry(BTreeSet<FeatureUid>),
    /// Another component's origin datum.
    Origin,
}

impl LinkKey {
    /// The features the geometry's name holds.
    #[doc(hidden)]
    pub fn features(&self) -> BTreeSet<FeatureUid> {
        match self {
            Self::Body(body) => BTreeSet::from([body.feature]),
            Self::Feature(uid) => BTreeSet::from([*uid]),
            Self::Geometry(features) => features.clone(),
            Self::Origin => BTreeSet::new(),
        }
    }
}

/// One link of a feature.
#[doc(hidden)]
pub struct FeatureLink<'a> {
    pub kind: LinkKind,
    pub key: LinkKey,
    pub link: &'a OccurrenceLink,
}

impl FeatureLink<'_> {
    /// Whether the feature reads geometry through it now.
    #[doc(hidden)]
    pub fn is_read(&self) -> bool {
        self.kind != LinkKind::Remembered
    }
}

/// [`FeatureLink`], to change.
#[doc(hidden)]
pub struct FeatureLinkMut<'a> {
    pub key: LinkKey,
    pub link: &'a mut OccurrenceLink,
}

/// Where a definition keeps links: a map, or a link of its own.
enum LinkPlace<'a> {
    Bodies(&'a BTreeMap<BodyUid, OccurrenceLink>),
    Features(&'a BTreeMap<FeatureUid, OccurrenceLink>),
    Origins(&'a BTreeMap<OriginDatum, OccurrenceLink>),
    One(LinkKind, LinkKey, &'a OccurrenceLink),
}

/// [`LinkPlace`], to change; what re-keys a map takes it whole.
#[doc(hidden)]
pub enum LinkPlaceMut<'a> {
    Bodies(&'a mut BTreeMap<BodyUid, OccurrenceLink>),
    Features(&'a mut BTreeMap<FeatureUid, OccurrenceLink>),
    Origins(&'a mut BTreeMap<OriginDatum, OccurrenceLink>),
    One(LinkKey, &'a mut OccurrenceLink),
}

fn one(kind: LinkKind, key: LinkKey, link: Option<&OccurrenceLink>) -> Option<LinkPlace<'_>> {
    link.map(|link| LinkPlace::One(kind, key, link))
}

fn one_mut(
    _: LinkKind,
    key: LinkKey,
    link: Option<&mut OccurrenceLink>,
) -> Option<LinkPlaceMut<'_>> {
    link.map(|link| LinkPlaceMut::One(key, link))
}

/// The features a sketch's plane names.
pub(crate) fn plane_features(plane: &SketchPlane) -> BTreeSet<FeatureUid> {
    match plane {
        SketchPlane::Face { face, body, .. } | SketchPlane::Developed { face, body, .. } => {
            let mut features = face.features();
            features.extend(body.map(|b| b.feature));
            features
        }
        SketchPlane::Construction(uid) => BTreeSet::from([*uid]),
        SketchPlane::Xy | SketchPlane::Xz | SketchPlane::Yz => BTreeSet::new(),
    }
}

fn plane_key(plane: &SketchPlane) -> LinkKey {
    LinkKey::Geometry(plane_features(plane))
}

/// Any geometry a feature refers to.
fn geometry_key(geometry: &GeomRef) -> LinkKey {
    let mut references = References::default();
    geometry.add_to(&mut references);
    LinkKey::Geometry(references.features)
}

fn projection_key(projection: &Projection) -> LinkKey {
    let mut features = topo_features(&projection.source);
    features.extend(projection.body.map(|b| b.feature));
    LinkKey::Geometry(features)
}

/// A 3D sketch's source (mitcad#1543): another sketch, a curve feature or a
/// construction point, or an element of a body.
fn source_key(source: &SpatialSource) -> LinkKey {
    match source {
        SpatialSource::Sketch { entity, .. } => LinkKey::Feature(entity.sketch),
        SpatialSource::Curve { feature, .. } | SpatialSource::Datum { feature, .. } => {
            LinkKey::Feature(*feature)
        }
        SpatialSource::Origin
        | SpatialSource::Vertex { .. }
        | SpatialSource::Edge { .. }
        | SpatialSource::Face { .. } => LinkKey::Geometry(source.features()),
    }
}

/// The places of a definition's links, read or to change: one match for
/// both, which names every feature type, those without links too. `$place` and `$one` are the kind of place, `$iter`, `$get`,
/// `$sources`, `$link` and `{mut}` how its fields are borrowed.
macro_rules! link_places {
    ($def:expr, $place:ident, $one:ident, $iter:ident, $get:ident, $sources:ident, $link:ident, {$($mutable:tt)?}) => {{
        use FeatureDef as D;
        use LinkKind::{Attachment, Reference, Remembered};
        let mut out = Vec::new();
        macro_rules! profiles {
            ($profiles:expr) => {
                for profile in $profiles {
                    let key = LinkKey::Feature(profile.sketch);
                    out.extend($one(Reference, key, profile.link.$get()));
                }
            };
        }
        macro_rules! bodies {
            ($links:expr) => {
                out.push($place::Bodies(& $($mutable)? $links))
            };
        }
        macro_rules! features {
            ($links:expr) => {
                out.push($place::Features(& $($mutable)? $links))
            };
        }
        macro_rules! seat {
            ($seat:expr) => {
                if let Some(seat) = $seat.$get()
                    && let Some(body) = seat.body()
                {
                    out.extend($one(Reference, LinkKey::Body(body), seat.link.$get()));
                }
            };
        }
        match $def {
            D::Sketch(d) => {
                for projection in d.projections.$iter() {
                    let key = projection_key(projection);
                    out.extend($one(Reference, key, projection.link.$get()));
                }
                // Projection Link off keeps where they were (mitcad#3836).
                for projection in d.unlinked_projections.$iter() {
                    let key = projection_key(projection);
                    out.extend($one(Remembered, key, projection.link.$get()));
                }
                let key = plane_key(&d.plane);
                out.extend($one(Attachment, key, d.plane_link.$get()));
            }
            // Its sources (mitcad#1543), and the plane and the projections
            // one converted from a planar sketch keeps (mitcad#1550).
            D::SpatialSketch(d) => {
                let sources = $sources(
                    & $($mutable)? d.curves,
                    & $($mutable)? d.constraints,
                );
                for source in sources {
                    let key = source_key(source);
                    out.extend($one(Reference, key, source.$link()));
                }
                for projection in d.planar.projections.$iter() {
                    let key = projection_key(projection);
                    out.extend($one(Reference, key, projection.link.$get()));
                }
                let key = plane_key(&d.support);
                out.extend($one(Attachment, key, d.planar.plane_link.$get()));
            }
            // What a profile feature builds up to or splits, and its sketch
            // profiles (mitcad#3553).
            D::Extrude(d) => {
                bodies!(d.object_links);
                profiles!(d.profiles.$iter());
            }
            D::Revolve(d) => {
                bodies!(d.object_links);
                profiles!(d.profiles.$iter());
            }
            D::Patch(d) => profiles!(d.profiles.$iter()),
            D::Emboss(d) => profiles!(d.profiles.$iter()),
            D::Helix(d) => profiles!(d.profiles.$iter()),
            // And its Keep-Out Profiles (mitcad#4775).
            D::CellGrid(d) => {
                profiles!(d.profiles.$iter());
                profiles!(d.keepouts.$iter());
            }
            D::LivingHinge(d) => profiles!(d.profiles.$iter()),
            D::SheetCut(d) => profiles!(d.profiles.$iter()),
            // A panel slot names its profile again, to keep the panel's
            // identity.
            D::SheetFace(d) => {
                profiles!(d.profiles.$iter());
                for slot in d.panel_slots.$iter() {
                    let key = LinkKey::Feature(slot.profile.sketch);
                    out.extend($one(Remembered, key, slot.profile.link.$get()));
                }
            }
            D::SheetPerforate(d) => {
                if let Some(outline) = d.outline.$get() {
                    profiles!(outline.profiles.$iter());
                }
            }
            // The curves of other components a path runs along
            // (mitcad#5438).
            D::Sweep(d) => {
                bodies!(d.body_links);
                profiles!(d.profiles.$iter());
                features!(d.datum_links);
            }
            D::Pipe(d) => features!(d.datum_links),
            D::Loft(d) => {
                for section in d.sections.$iter() {
                    if let LoftSectionDef::Profile { sketch, link, .. } = section {
                        out.extend($one(Reference, LinkKey::Feature(*sketch), link.$get()));
                    }
                }
                features!(d.datum_links);
            }
            // The sketch profile that keeps its copies inside (mitcad#7076).
            D::RectangularPattern(d) => {
                if let Some(boundary) = d.boundary.$get()
                    && let PatternBoundary::Profile { profile } = & $($mutable)? **boundary
                {
                    let key = LinkKey::Feature(profile.sketch);
                    out.extend($one(Reference, key, profile.link.$get()));
                }
            }
            // A tool by its body, or in an occurrence (mitcad#544).
            D::Combine(d) => {
                bodies!(d.tool_links);
                for tool in d.tools.$iter() {
                    let key = LinkKey::Body(tool.body);
                    out.extend($one(Reference, key, tool.link.$get()));
                }
            }
            D::SplitBody(d) => bodies!(d.tool_links),
            D::Derive(d) => bodies!(d.links),
            D::BodyTransfer(d) => {
                let key = LinkKey::Geometry(d.bodies.iter().map(|b| b.feature).collect());
                out.extend($one(Reference, key, Some(& $($mutable)? d.link)));
            }
            D::ConstructionPlane(d) => {
                bodies!(d.links);
                features!(d.datum_links);
                out.push($place::Origins(& $($mutable)? d.origin_links));
            }
            D::ConstructionAxis(d) => {
                bodies!(d.links);
                features!(d.datum_links);
            }
            D::ConstructionPoint(d) => {
                bodies!(d.links);
                features!(d.datum_links);
            }
            // A Flex item's nodes (mitcad#1713) and its custom profile
            // (mitcad#3585).
            D::Flex(d) => {
                bodies!(d.links);
                profiles!(d.profile.$iter());
                features!(d.datum_links);
            }
            D::IsoparametricCurve(d) => bodies!(d.links),
            D::BlendCurve(d) => bodies!(d.links),
            // Its face, and its ends at what other components hold
            // (mitcad#4183).
            D::CurveOnFace(d) => {
                bodies!(d.links);
                features!(d.datum_links);
            }
            // The external spline it mates (mitcad#2708).
            D::ShaftSpline(d) => {
                if let Some(mate) = d.mate {
                    out.extend($one(Reference, LinkKey::Feature(mate), d.mate_link.$get()));
                }
            }
            // A hub's keyway mating another component's (mitcad#6397).
            D::ShaftGroove(d) => {
                if let Some(mate) = d.mate {
                    out.extend($one(Reference, LinkKey::Feature(mate), d.mate_link.$get()));
                }
            }
            // And the second part's own, where it is a copy of the first's
            // component (mitcad#7511).
            D::Weld(d) => {
                bodies!(d.links);
                out.extend($one(Reference, LinkKey::Body(d.other), d.other_link.$get()));
            }
            // A frame plate's members and its level's plane, a plate cut's
            // members and those a coped end meets (mitcad#7286).
            D::FramePlate(d) => {
                bodies!(d.links);
                if let Some(plane) = &d.plane {
                    let key = geometry_key(plane);
                    out.extend($one(Reference, key, d.plane_link.$get()));
                }
            }
            D::PlateCut(d) => bodies!(d.links),
            D::Cope(d) => bodies!(d.links),
            D::ReferenceFaces(d) => {
                let kind = if d.detached.is_some() { Remembered } else { Reference };
                for source in d.sources.$iter() {
                    let key = LinkKey::Body(source.body);
                    out.extend($one(kind, key, source.link.$get()));
                }
            }
            D::ReferenceEdges(d) => {
                let kind = if d.detached.is_some() { Remembered } else { Reference };
                for source in d.sources.$iter() {
                    let key = LinkKey::Body(source.body);
                    out.extend($one(kind, key, source.link.$get()));
                }
            }
            // A seat on another component's shaft (mitcad#578).
            D::Pulley(d) => seat!(d.seat),
            D::Gear(d) => seat!(d.seat),
            D::PrintableBearing(d) => seat!(d.seat),
            // A primitive on another component's face (mitcad#4306).
            D::Box(d) => bodies!(d.links),
            D::Cylinder(d) => bodies!(d.links),
            D::Sphere(d) => bodies!(d.links),
            D::Torus(d) => bodies!(d.links),
            D::Cone(d) => bodies!(d.links),
            D::Tube(d) => bodies!(d.links),
            // Placed as they are (mitcad#6185).
            D::Wing(d) => bodies!(d.links),
            D::Propeller(d) => bodies!(d.links),
            D::Fan(d) => bodies!(d.links),
            // No links.
            D::Align(_)
            | D::AsBuiltJoint(_)
            | D::Base(_)
            | D::BendAgain(_)
            | D::BendBoard(_)
            | D::BlendSurface(_)
            | D::Boss(_)
            | D::BoundaryFill(_)
            | D::BoundarySurface(_)
            | D::BoundingSolid(_)
            | D::BoundLength(_)
            | D::CapturePosition(_)
            | D::Chamfer(_)
            | D::CircularPattern(_)
            | D::Coil(_)
            | D::ComponentFromBodies(_)
            | D::CompositeCurve(_)
            | D::ConstraintSet(_)
            | D::CoordinateSystem(_)
            | D::CurveThroughPoints(_)
            | D::DeleteFace(_)
            | D::DerivedPart(_)
            | D::Dogbone(_)
            | D::Draft(_)
            | D::EdgeFrame(_)
            | D::EndCap(_)
            | D::Envelope(_)
            | D::EquationCurve(_)
            | D::ExtendSurface(_)
            | D::FairSurface(_)
            | D::FillCavity(_)
            | D::Fillet(_)
            | D::FingerJoint(_)
            | D::FlatPack(_)
            | D::Flatten(_)
            | D::FlattenBoard(_)
            | D::Form(_)
            | D::Groove(_)
            | D::HelixCurve(_)
            | D::Hole(_)
            | D::InfillZones(_)
            | D::IntersectionCurve(_)
            | D::Joint(_)
            | D::JointOrigin(_)
            | D::KeepPieces(_)
            | D::KerfCuts(_)
            | D::Knurl(_)
            | D::Lip(_)
            | D::MatchSurface(_)
            | D::MeasuredParameter(_)
            | D::MeshAlign(_)
            | D::MeshCombine(_)
            | D::MeshConvert(_)
            | D::MeshDecimate(_)
            | D::MeshFitSurface(_)
            | D::MeshOffset(_)
            | D::MeshPlaneCut(_)
            | D::MeshRemove(_)
            | D::MeshRepair(_)
            | D::MeshSegment(_)
            | D::MeshSmooth(_)
            | D::Midsurface(_)
            | D::Mirror(_)
            | D::MortiseTenon(_)
            | D::MotionLink(_)
            | D::Move(_)
            | D::MoveFace(_)
            | D::MoveOccurrence(_)
            | D::OffsetCurve(_)
            | D::OffsetFace(_)
            | D::OffsetSurface(_)
            | D::Panelize(_)
            | D::PathPattern(_)
            | D::PatternAtPoints(_)
            | D::Placeholder(_)
            | D::PlasticRule(_)
            | D::PocketInsert(_)
            | D::PressPull(_)
            | D::PrintRegions(_)
            | D::RebuildSurface(_)
            | D::RemoveBody(_)
            | D::ReplaceFace(_)
            | D::Rest(_)
            | D::ReverseNormal(_)
            | D::Rib(_)
            | D::RigidGroup(_)
            | D::RouterEdge(_)
            | D::RuledSurface(_)
            | D::Scale(_)
            | D::ScalePattern(_)
            | D::SheetBead(_)
            | D::SheetBend(_)
            | D::SheetBumpBend(_)
            | D::SheetContour(_)
            | D::SheetContourFlange(_)
            | D::SheetContourRoll(_)
            | D::SheetConvert(_)
            | D::SheetCornerChamfer(_)
            | D::SheetCornerRelief(_)
            | D::SheetCornerRound(_)
            | D::SheetCornerSeam(_)
            | D::SheetExtend(_)
            | D::SheetFlange(_)
            | D::SheetFold(_)
            | D::SheetJog(_)
            | D::SheetLoftedFlange(_)
            | D::SheetPunch(_)
            | D::SheetRefold(_)
            | D::SheetRip(_)
            | D::SheetRules(_)
            | D::SheetSweptFlange(_)
            | D::SheetUnfold(_)
            | D::Shell(_)
            | D::SilhouetteCurve(_)
            | D::SnapFit(_)
            | D::SplitFace(_)
            | D::SplitForBed(_)
            | D::Stitch(_)
            | D::SupportRegions(_)
            | D::TablePattern(_)
            | D::Thicken(_)
            | D::Thread(_)
            | D::ThreadConversion(_)
            | D::TNutSlot(_)
            | D::TrimSurface(_)
            | D::Unstitch(_)
            | D::UntrimSurface(_)
            | D::Web(_)
            | D::WingStructure(_)
            | D::WoodJoint(_)
            | D::WrapBody(_)
            | D::LinearDimension(_)
            | D::RadialDimension(_)
            | D::RoundingRadius(_)
            | D::RemoveComponent(_) => {}
        }
        out
    }};
}

impl FeatureDef {
    /// Every link of the feature to geometry of other components, each with
    /// what it links; a sketch's plane last.
    #[doc(hidden)]
    pub fn links(&self) -> Vec<FeatureLink<'_>> {
        let places: Vec<LinkPlace<'_>> =
            link_places!(self, LinkPlace, one, iter, as_ref, sources_of, link, {});
        let mut out = Vec::new();
        let mut add = |kind, key, link| out.push(FeatureLink { kind, key, link });
        for place in places {
            match place {
                LinkPlace::Bodies(links) => links
                    .iter()
                    .for_each(|(body, link)| add(LinkKind::Reference, LinkKey::Body(*body), link)),
                LinkPlace::Features(links) => links
                    .iter()
                    .for_each(|(uid, link)| add(LinkKind::Reference, LinkKey::Feature(*uid), link)),
                LinkPlace::Origins(links) => links
                    .values()
                    .for_each(|link| add(LinkKind::Reference, LinkKey::Origin, link)),
                LinkPlace::One(kind, key, link) => add(kind, key, link),
            }
        }
        out
    }

    /// The places of the feature's links, to change: for what takes links
    /// out or keys them by other bodies.
    #[doc(hidden)]
    pub fn link_places_mut(&mut self) -> Vec<LinkPlaceMut<'_>> {
        link_places!(
            self,
            LinkPlaceMut,
            one_mut,
            iter_mut,
            as_mut,
            sources_of_mut,
            link_mut,
            {mut}
        )
    }

    /// [`FeatureDef::links`], to change: the remembered ones too.
    #[doc(hidden)]
    pub fn links_mut(&mut self) -> Vec<FeatureLinkMut<'_>> {
        let mut out = Vec::new();
        let mut add = |key, link| out.push(FeatureLinkMut { key, link });
        for place in self.link_places_mut() {
            match place {
                LinkPlaceMut::Bodies(links) => links
                    .iter_mut()
                    .for_each(|(body, link)| add(LinkKey::Body(*body), link)),
                LinkPlaceMut::Features(links) => links
                    .iter_mut()
                    .for_each(|(uid, link)| add(LinkKey::Feature(*uid), link)),
                LinkPlaceMut::Origins(links) => links
                    .values_mut()
                    .for_each(|link| add(LinkKey::Origin, link)),
                LinkPlaceMut::One(key, link) => add(key, link),
            }
        }
        out
    }

    /// The link kept for the feature `from`, kept for each of `to` instead;
    /// nothing where there is none. For Convert to Features, which is above
    /// the model (mitcad#6940).
    #[doc(hidden)]
    pub fn move_feature_link(&mut self, from: FeatureUid, to: &[FeatureUid]) {
        for place in self.link_places_mut() {
            if let LinkPlaceMut::Features(links) = place
                && let Some(link) = links.remove(&from)
            {
                links.extend(to.iter().map(|uid| (*uid, link.clone())));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Document;
    use crate::ids::OccurrenceUid;
    use crate::test_support::def;
    use crate::testing::MockKernel;
    use serde_json::json;

    /// A definition as a design stores it, every value the same parameter.
    fn stored(value: serde_json::Value) -> FeatureDef {
        let mut doc = Document::new(MockKernel::default());
        doc.add_parameter("size", 3.0, "").unwrap();
        let size = doc.parameters().find("size").unwrap();
        def(value)
            .map_params(&mut |_, _| Ok::<_, ()>(size))
            .unwrap()
    }

    /// Both lists give the same links, in the same order.
    fn check(def: &FeatureDef, sources: &[u32]) {
        let mut copy = def.clone();
        let changed: Vec<(LinkKey, OccurrenceLink)> = copy
            .links_mut()
            .into_iter()
            .map(|l| (l.key, l.link.clone()))
            .collect();
        let read: Vec<(LinkKey, OccurrenceLink)> = def
            .links()
            .into_iter()
            .map(|l| (l.key, l.link.clone()))
            .collect();
        assert_eq!(read, changed);
        let found: Vec<OccurrenceUid> = read.iter().map(|(_, l)| l.source.0[0]).collect();
        let wanted: Vec<OccurrenceUid> = sources.iter().copied().map(OccurrenceUid).collect();
        assert_eq!(found, wanted);
    }

    fn link(source: u32) -> serde_json::Value {
        json!({"source": format!("O{source}"), "target": ""})
    }

    /// Every link a 3D sketch has (mitcad#6459): its attachments', its
    /// reference curves', its points' on faces, its relation planes', its
    /// kept projections' and its plane's, the plane's the attachment.
    #[test]
    fn a_3d_sketchs_links_are_all_listed() {
        let face =
            |source: u32| json!({"body": "F2.b0", "face": "F2:end(r{c1})", "link": link(source)});
        let def = stored(json!({
            "type": "spatial_sketch",
            "support": {"face": "F3:end(r{c1})", "body": "F3.b0"},
            "points": [{"id": "p1", "at": [0, 0, 0]}, {"id": "p2", "at": [1, 0, 0]},
                       {"id": "p3", "at": [2, 0, 0]}],
            "curves": [{"id": "c4", "type": "reference",
                        "source": {"feature": "F4", "link": link(2)}}],
            "constraints": [
                {"id": "k5", "type": "attach", "point": "p1",
                 "source": {"datum": "F5", "link": link(1)}},
                {"id": "k6", "type": "on_face", "point": "p2", "source": face(3)},
                {"id": "k7", "type": "on_plane", "points": ["p3"], "plane": {"face": face(4)}}],
            "planar": {"plane_link": link(6),
                       "projections": [{"source": {"sketch": "F6", "curve": "c1"}, "entities": ["p3"],
                                        "link": link(5)}]}}));
        check(&def, &[1, 2, 3, 4, 5, 6]);
        let links = def.links();
        assert!(links.iter().all(FeatureLink::is_read));
        let kinds: Vec<LinkKind> = links.iter().map(|l| l.kind).collect();
        assert_eq!(kinds[5], LinkKind::Attachment);
        assert!(kinds[..5].iter().all(|k| *k == LinkKind::Reference));
        assert_eq!(links[0].key, LinkKey::Feature(FeatureUid(5)));
        assert_eq!(links[1].key, LinkKey::Feature(FeatureUid(4)));
        assert_eq!(links[2].key.features(), BTreeSet::from([FeatureUid(2)]));
        assert_eq!(links[4].key.features(), BTreeSet::from([FeatureUid(6)]));
        assert_eq!(links[5].key.features(), BTreeSet::from([FeatureUid(3)]));
    }

    /// A weld's parts, a mated spline and a reference's bodies; a detached
    /// reference only remembers its own.
    #[test]
    fn welds_mated_splines_and_references_have_links() {
        check(
            &stored(
                json!({"type": "weld", "kind": "fillet", "body": "F2.b0", "other": "F4.b0",
                           "size": 3, "links": {"F2.b0": link(1), "F4.b0": link(2)}}),
            ),
            &[1, 2],
        );
        // Two copies of one component (mitcad#7511).
        check(
            &stored(
                json!({"type": "weld", "kind": "groove", "body": "F2.b0", "other": "F2.b0",
                           "size": 3, "links": {"F2.b0": link(1)}, "other_link": link(2)}),
            ),
            &[1, 2],
        );
        check(
            &stored(
                json!({"type": "shaft_spline", "body": "F2.b0", "face": "F2:side(c1)",
                           "mate": "F9", "mate_link": link(3)}),
            ),
            &[3],
        );
        let mut reference = stored(json!({"type": "reference_edges", "sources": [
            {"body": "F2.b0", "link": link(1), "edges": ["E{F2:side(c1)|F2:side(c2)}"]},
            {"body": "F4.b0", "edges": ["E{F4:side(c1)|F4:side(c2)}"]}]}));
        check(&reference, &[1]);
        assert!(reference.links()[0].is_read());
        if let FeatureDef::ReferenceEdges(edges) = &mut reference {
            edges.detached =
                Some(super::super::reference_geometry::DetachedEdges { curves: Vec::new() });
        }
        check(&reference, &[1]);
        assert!(!reference.links()[0].is_read());
    }
}
