// SPDX-License-Identifier: MIT
//! The picks of features other than joints, constraints, bound lengths and
//! motion links on the replaced component's geometry (mitcad#2677): a
//! sketch's plane and projections, a derive's bodies, construction
//! geometry, a combine's or split's tools, a move's points, and the other
//! features that see another component through a link
//! ([`crate::links::OccurrenceLink`]) or an occurrence path.
//!
//! Such picks sit in many places of many definitions, so they are found in
//! a definition's JSON form, as `save_component` renames a saved
//! component's references: a body (`F3.b0`), a face, edge or vertex
//! (`F3:import(4)`, with the body of its object, `{"body": "F3.b0",
//! "face": …}`), or a feature (a sketch's curve, construction geometry, a
//! mount frame: `F4`, `F4/c2`, `F3:mount(slot)`) of the replaced component
//! or of a component inside it.
//!
//! Each feature type says where it keeps its links and paths ([`links_of`],
//! mitcad#2707), and a pick is seen through the one its evaluation reads it
//! through:
//!
//! - its object's own link or path (a projection's `link`, a combine
//!   tool's or a pattern point's `occurrence`; at the top level, the whole
//!   definition's: an edge frame's `occurrence`, a body transfer's `link`);
//! - the link or path beside its field (`plane` and `plane_link`, a move's
//!   `from` and `from_occurrence`), or in an object beside it (a converted
//!   3D sketch's `support` and `planar.plane_link`, mitcad#7076);
//! - the link its body or feature has in a map of links (`links`,
//!   `tool_links`, `object_links`, `body_links`, `datum_links`);
//! - the link of the feature's profiles of the same sketch: a surface
//!   sweep's `curves`, a revolution's axis, a path along it (mitcad#7075,
//!   as `EvalContext::new` reads them);
//! - else none: the feature reads it in its own component, so it is not
//!   seen through a replaced occurrence and stays as it is.
//!
//! So picks of the same component through the occurrence replaced and
//! through one that keeps it are told apart pick by pick, and none is
//! taken through a link by a guess.
//!
//! A pick seen through a replaced occurrence is re-pointed (the parent
//! module matches its face, edge or vertex by name, else by place, and
//! maps its body and feature by the feature map); one without a
//! counterpart is marked ([`Marker`]); one through an occurrence that
//! keeps the old component (This one) stays as it is. A pick through a
//! replaced occurrence into a component inside the old one (a board's
//! footprint: mitcad#4178) goes the same way to the replacement's component
//! paired with that one, its path then through the counterpart
//! ([`Outcomes::tails`]); without a counterpart its path is cut at the
//! replaced occurrence and it is marked on the replacement. A mount
//! frame's path goes to the occurrence of the replacement that has the
//! frame ([`Outcomes::frame_tails`], mitcad#6933): the path beside its
//! field, its object's own or its link in a map of links.
//!
//! The pattern a pattern of components follows (`follow`: its `feature`
//! and the `occurrence` that places it, mitcad#6583) is a pick of its own
//! kind ([`Picked::Pattern`], [`places_of`]): re-pointed by the feature
//! map, and without a counterpart [`FeatureUid::MISSING`], as it has no
//! place for the marker face.
//!
//! A mount frame picked as a derived part's own (`{"mount":
//! "F7:mount(end_b)"}`, mitcad#6937) is a pick of its own kind too
//! ([`Picked::Frame`]): it goes by the frame's name, as a joint's does, so
//! the frames of one part may go to several features, on several paths
//! ([`FrameTo`]), and the whole reference is written anew, not its text.
//!
//! An origin plane or axis of a component inside the old one, which a
//! construction plane names by its id (`"xy"`) and links in its
//! `origin_links` (mitcad#7081), is a pick of its own kind too
//! ([`Picked::Origin`]): every component has the same, so its link goes to
//! the replacement's component paired with that one, bodies in it or not
//! ([`Outcomes::origins`]). Without a counterpart it is marked as other
//! picks are, its link with the marker. The replaced component's own origin
//! is the occurrence's: it stays, and is no pick, as a joint's.
//!
//! So is one read through a link or an occurrence path (mitcad#7089): the
//! one beside its field (a sketch's `plane` and `plane_link`, the `axis` of
//! a move or a pattern of components, the `plane` of a mirror of
//! components), or its object's own (a point of a Pattern at Points, an
//! origin a sketch projects: [`ORIGIN_FIELDS`]). Its path leads to the
//! paired component; marked, it is cut at the replaced occurrence.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::Deserialize;
use serde_json::{Map, Value};

use super::{Element, ReplaceMatch};
use crate::datum::{DatumKind, OriginDatum};
use crate::def_json::TEXT_FIELDS;
use crate::features::{FeatureDef, GeomRef, component_pattern};
use crate::ids::{BodyUid, FeatureUid, OccurrenceUid};
use crate::links::OccurrenceLink;
use crate::topo::{EdgeName, FaceName, REPLACED_ROLE, RoleKey, TopoName, VertexName};

/// Where a feature type keeps the links and occurrence paths through which
/// it reads geometry of another component (mitcad#2707).
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Places {
    /// It follows a pattern (`follow`, mitcad#6583; [`places_of`]).
    pub follow: bool,
    /// Fields that are the link or path of the object they are in: all the
    /// object's picks are seen through it.
    pub own: &'static [&'static str],
    /// Fields that are the link or path of another field of their object:
    /// (`plane`, `plane_link`), or in an object beside that field, the names
    /// joined by a dot (`support`, `planar.plane_link`; [`field`]).
    pub beside: &'static [(&'static str, &'static str)],
    /// Maps of links by body.
    pub bodies: &'static [&'static str],
    /// Maps of links by feature, each with the map by body that the link
    /// of a pick marked on the replacement's body moves to.
    pub features: &'static [(&'static str, &'static str)],
    /// It has projections (a sketch's, and those a converted 3D sketch
    /// keeps; [`is_projection`]): the `source` of one marked becomes the
    /// marker face's name, its body beside it, as a projection of a face is
    /// written. Another `source` (a 3D sketch's attachment's) is a
    /// reference as any.
    pub projections: bool,
    /// Fields that are a path (`PathRef`), which has no place for a face:
    /// one marked becomes a path along the marker's edge (mitcad#6580).
    pub paths: &'static [&'static str],
    /// Fields that hold a feature's id alone (the `mate` of a Shaft Spline,
    /// mitcad#6486, or of a keyway, mitcad#6886), where no face can be
    /// written: one marked names the feature of the marker's body, which is
    /// of another type, so that its feature stays and fails.
    pub ids: &'static [&'static str],
    /// Maps of links by origin plane or axis (`xy`, `y`), each with the map
    /// by body that the link of one marked moves to (mitcad#7081).
    pub origins: &'static [(&'static str, &'static str)],
}

impl Places {
    /// A field that is a link or a path.
    fn is_path(&self, key: &str) -> bool {
        self.own.contains(&key)
            || self
                .beside
                .iter()
                .any(|(_, path)| path.rsplit('.').next() == Some(key))
    }

    fn is_map(&self, key: &str) -> bool {
        self.bodies.contains(&key) || self.features.iter().any(|(map, _)| *map == key)
    }

    fn is_origin_map(&self, key: &str) -> bool {
        self.origins.iter().any(|(map, _)| *map == key)
    }
}

/// How a feature type reads geometry of another component.
#[derive(Debug, Clone, Copy)]
pub(super) enum Links {
    /// Not through a link or an occurrence path.
    None,
    /// Through its origins, each with its occurrence path: joints,
    /// as-built joints, constraint sets, bound lengths and motion links
    /// (the parent module's `origins_mut`).
    Origins,
    /// Through the links and paths at these places.
    At(Places),
}

/// The field of the pattern a pattern of components follows.
const FOLLOW: &str = "follow";

/// Where the feature `def` keeps what it reads of other components, but
/// for origins: its type's links and paths ([`links_of`]) and the pattern
/// it follows (mitcad#6583). None: nowhere.
pub(super) fn places_of(def: &FeatureDef) -> Option<Places> {
    let places = match links_of(def) {
        Links::At(places) => Some(places),
        Links::None | Links::Origins => None,
    };
    if component_pattern::followed(def).is_none() {
        return places;
    }
    Some(Places {
        follow: true,
        ..places.unwrap_or_default()
    })
}

const LINKS: &[&str] = &["links"];
const DATUM_LINKS: &[(&str, &str)] = &[("datum_links", "links")];
/// A Pipe's or a Loft's links of the curves of other components its paths
/// run along (mitcad#5438): by feature, with no map by body, so a marked
/// pick's link goes: it may link only what a path runs along (mitcad#7062).
const PATH_LINKS: &[(&str, &str)] = &[("datum_links", "")];
const ORIGIN_LINKS: &[(&str, &str)] = &[("origin_links", "links")];
const LINK: &[&str] = &["link"];
const OCCURRENCE: &[&str] = &["occurrence"];

/// Where each feature type keeps its links (mitcad#2707). The match names
/// every type, so that a new one says where its links are rather than
/// being read by a guess.
pub(super) fn links_of(def: &FeatureDef) -> Links {
    use FeatureDef as D;
    match def {
        // Its plane's link beside it, each projection's its own.
        D::Sketch(_) => Links::At(Places {
            own: LINK,
            beside: &[("plane", "plane_link")],
            projections: true,
            ..Places::default()
        }),
        // Each source's own link (mitcad#1543), the plane's of a sketch
        // converted from a planar one, kept in its planar records
        // (mitcad#7076), and each projection's kept there (mitcad#7068).
        D::SpatialSketch(_) => Links::At(Places {
            own: LINK,
            beside: &[("support", "planar.plane_link")],
            projections: true,
            ..Places::default()
        }),
        // A weld's parts in other components (mitcad#2644), the second by a
        // link of its own beside it (mitcad#7511).
        D::Weld(_) => Links::At(Places {
            beside: &[("other", "other_link")],
            bodies: LINKS,
            ..Places::default()
        }),
        // A Blend Curve's edges (mitcad#3118) too.
        // A primitive on another component's face (mitcad#4306).
        D::Derive(_)
        | D::IsoparametricCurve(_)
        | D::PlateCut(_)
        | D::Cope(_)
        | D::BlendCurve(_)
        | D::Box(_)
        | D::Cylinder(_)
        | D::Sphere(_)
        | D::Torus(_)
        | D::Cone(_)
        | D::Tube(_)
        | D::Wing(_)
        | D::Propeller(_)
        | D::Fan(_) => Links::At(Places {
            bodies: LINKS,
            ..Places::default()
        }),
        // A frame plate's members, and the plane it is level with
        // (mitcad#7286).
        D::FramePlate(_) => Links::At(Places {
            bodies: LINKS,
            beside: &[("plane", "plane_link")],
            ..Places::default()
        }),
        // A plane's origin planes and axes of another component too
        // (mitcad#7081).
        D::ConstructionPlane(_) => Links::At(Places {
            bodies: LINKS,
            features: DATUM_LINKS,
            origins: ORIGIN_LINKS,
            ..Places::default()
        }),
        D::ConstructionAxis(_) | D::ConstructionPoint(_) => Links::At(Places {
            bodies: LINKS,
            features: DATUM_LINKS,
            ..Places::default()
        }),
        // And a Flex item's custom profile's own link (mitcad#3585).
        D::Flex(_) => Links::At(Places {
            own: LINK,
            bodies: LINKS,
            features: DATUM_LINKS,
            ..Places::default()
        }),
        // A tool in an occurrence carries its own; plain ids `tool_links`.
        D::Combine(_) => Links::At(Places {
            own: &["link", "occurrence"],
            bodies: &["tool_links"],
            ..Places::default()
        }),
        D::SplitBody(_) => Links::At(Places {
            bodies: &["tool_links"],
            ..Places::default()
        }),
        // Each profile's own link (mitcad#3585), as below.
        // And the curves of other components its paths run along
        // (mitcad#5438), as a Curve on Face's ends.
        D::Sweep(_) => Links::At(Places {
            own: LINK,
            bodies: &["body_links"],
            features: &[("datum_links", "body_links")],
            ..Places::default()
        }),
        // The objects' links, and a cut scope's places with their paths;
        // each profile's own link, a region of another component's sketch
        // where it was picked (mitcad#3553, mitcad#3585).
        D::Extrude(_) | D::Revolve(_) => Links::At(Places {
            own: &["occurrence", "link"],
            bodies: &["object_links"],
            ..Places::default()
        }),
        // Each profile's own link
        // (mitcad#3553, mitcad#3585).
        D::Patch(_)
        | D::Emboss(_)
        | D::Helix(_)
        | D::CellGrid(_)
        | D::LivingHinge(_)
        | D::SheetFace(_)
        | D::SheetCut(_)
        | D::SheetPerforate(_) => Links::At(Places {
            own: LINK,
            ..Places::default()
        }),
        // A cut scope's places; a pattern's points; the whole definition's
        // path (an edge frame's, with one beside each face its ends are cut
        // to; an envelope's source).
        D::Hole(_) | D::PatternAtPoints(_) | D::EdgeFrame(_) | D::Envelope(_) => {
            Links::At(Places {
                own: OCCURRENCE,
                ..Places::default()
            })
        }
        // A seat's link (mitcad#578); a body transfer's, the whole
        // definition's.
        D::Pulley(_) | D::Gear(_) | D::PrintableBearing(_) | D::BodyTransfer(_) => {
            Links::At(Places {
                own: LINK,
                ..Places::default()
            })
        }
        // A move's points and axes, each with its path (mitcad#699), and
        // the references of its frames, in the frames' objects
        // (mitcad#3432).
        D::Move(_) | D::MoveFace(_) | D::MoveOccurrence(_) => Links::At(Places {
            beside: &[
                ("axis", "axis_occurrence"),
                ("from", "from_occurrence"),
                ("to", "to_occurrence"),
                ("point", "point_occurrence"),
                ("pivot_point", "pivot_point_occurrence"),
                ("coordinate_system", "coordinate_system_occurrence"),
                ("origin", "origin_occurrence"),
                ("z_axis", "z_axis_occurrence"),
                ("x_axis", "x_axis_occurrence"),
            ],
            ..Places::default()
        }),
        // The axes, path and plane of a pattern or mirror of components,
        // each with its occurrence path (mitcad#6580); a second axis' is
        // beside it in its own object.
        D::CircularPattern(_) => Links::At(Places {
            beside: &[("axis", "axis_occurrence"), ("axis", "occurrence")],
            ..Places::default()
        }),
        D::PathPattern(_) => Links::At(Places {
            beside: &[("path", "path_occurrence")],
            paths: &["path"],
            ..Places::default()
        }),
        D::Mirror(_) => Links::At(Places {
            beside: &[("plane", "plane_occurrence")],
            ..Places::default()
        }),
        // A pattern of components' axes and the objects it measures from
        // and patterns to, each with its path (mitcad#6559); the link of
        // the sketch profile a boundary is (mitcad#7076).
        D::RectangularPattern(_) => Links::At(Places {
            own: LINK,
            beside: &[
                ("axis", "occurrence"),
                ("from", "from_occurrence"),
                ("to", "to_occurrence"),
            ],
            ..Places::default()
        }),
        D::Joint(_)
        | D::AsBuiltJoint(_)
        | D::ConstraintSet(_)
        | D::BoundLength(_)
        | D::MotionLink(_) => Links::Origins,
        D::Fillet(_)
        | D::Chamfer(_)
        | D::Shell(_)
        | D::Draft(_)
        | D::OffsetFace(_)
        | D::DeleteFace(_)
        | D::ReplaceFace(_)
        | D::SplitFace(_)
        | D::Base(_)
        | D::Thread(_)
        | D::Align(_)
        | D::Scale(_)
        | D::Coil(_)
        | D::Rib(_)
        | D::Web(_)
        | D::ComponentFromBodies(_)
        | D::CapturePosition(_)
        | D::JointOrigin(_)
        | D::RigidGroup(_)
        | D::RemoveComponent(_)
        | D::Placeholder(_)
        | D::SheetRules(_)
        | D::SheetFlange(_)
        | D::SheetBend(_)
        | D::SheetFold(_)
        | D::SheetCornerRound(_)
        | D::SheetCornerChamfer(_)
        | D::SheetUnfold(_)
        | D::SheetRefold(_)
        | D::RemoveBody(_)
        | D::SheetCornerRelief(_)
        | D::DerivedPart(_)
        | D::SheetContour(_)
        | D::SheetConvert(_)
        | D::BoundingSolid(_)
        | D::BoundaryFill(_)
        | D::MeshConvert(_)
        | D::Stitch(_)
        | D::Thicken(_)
        | D::OffsetSurface(_)
        | D::RuledSurface(_)
        | D::ExtendSurface(_)
        | D::TrimSurface(_)
        | D::UntrimSurface(_)
        | D::Unstitch(_)
        | D::ReverseNormal(_)
        | D::BlendSurface(_)
        | D::BoundarySurface(_)
        | D::MatchSurface(_)
        | D::FairSurface(_)
        | D::RebuildSurface(_)
        | D::PlasticRule(_)
        | D::Boss(_)
        | D::Lip(_)
        | D::Groove(_)
        | D::SnapFit(_)
        | D::Rest(_)
        | D::ScalePattern(_)
        | D::Dogbone(_)
        | D::MortiseTenon(_)
        | D::IntersectionCurve(_)
        | D::CoordinateSystem(_)
        | D::HelixCurve(_)
        | D::Form(_)
        | D::FillCavity(_)
        | D::PressPull(_)
        | D::FingerJoint(_)
        | D::TNutSlot(_)
        | D::FlatPack(_)
        | D::Panelize(_)
        | D::MeshDecimate(_)
        | D::MeshRepair(_)
        | D::MeshRemove(_)
        | D::MeshSegment(_)
        | D::MeshFitSurface(_)
        | D::EndCap(_)
        | D::SheetLoftedFlange(_)
        | D::MeshSmooth(_)
        | D::MeshCombine(_)
        | D::MeshOffset(_)
        | D::MeshAlign(_)
        | D::MeshPlaneCut(_)
        | D::WoodJoint(_)
        | D::SheetBead(_)
        | D::Midsurface(_)
        | D::TablePattern(_)
        | D::SplitForBed(_)
        | D::KerfCuts(_)
        | D::SheetContourRoll(_)
        | D::SheetExtend(_)
        | D::SheetPunch(_)
        | D::SheetContourFlange(_)
        | D::SheetSweptFlange(_)
        | D::SheetCornerSeam(_)
        | D::SheetRip(_)
        | D::KeepPieces(_)
        | D::EquationCurve(_) => Links::None,
        // Each source's own link, as a 3D sketch's (mitcad#3200).
        D::ReferenceFaces(_) | D::ReferenceEdges(_) => Links::At(Places {
            own: LINK,
            ..Places::default()
        }),
        // Router Edge's body, face, edges and path are its component's
        // (mitcad#2604).
        D::RouterEdge(_) | D::PocketInsert(_) => Links::None,
        // A Curve on Face's face on another component's body, as an
        // Isoparametric Curve's (mitcad#3532), and its ends at what other
        // components hold, as a construction point's (mitcad#4183).
        D::CurveOnFace(_) => Links::At(Places {
            bodies: LINKS,
            features: DATUM_LINKS,
            ..Places::default()
        }),
        // A Pipe's path along a curve of another component (mitcad#5438),
        // as a Curve on Face's ends.
        D::Pipe(_) => Links::At(Places {
            features: PATH_LINKS,
            ..Places::default()
        }),
        // A Loft's profile sections' own links (mitcad#3553, mitcad#3585)
        // and the curves of other components its centre line, rails and
        // auxiliary curve run along (mitcad#5438).
        D::Loft(_) => Links::At(Places {
            own: LINK,
            features: PATH_LINKS,
            ..Places::default()
        }),
        // An Offset Curve's source and face are its component's
        // (mitcad#3532).
        D::OffsetCurve(_) => Links::None,
        // A Composite Curve's sources are its component's (mitcad#3866).
        D::CompositeCurve(_) => Links::None,
        // Print Regions' body is its component's (mitcad#3837).
        D::PrintRegions(_) => Links::None,
        // A Curve Through Points' points and supports are its component's
        // (mitcad#4130).
        D::CurveThroughPoints(_) => Links::None,
        // A Measured Parameter's picks, each with its occurrence path
        // (mitcad#4708), as a bound length's.
        D::MeasuredParameter(_) => Links::Origins,
        // A Knurl's faces are its component's (mitcad#4614).
        D::Knurl(_) => Links::None,
        // Support Regions' body, faces and sketches are its component's
        // (mitcad#4406).
        D::SupportRegions(_) => Links::None,
        // Wrap Body's bodies, neutral face and axis are its component's
        // (mitcad#5024).
        D::WrapBody(_) => Links::None,
        // A Thread Conversion's body and faces are its component's
        // (mitcad#5749).
        D::ThreadConversion(_) => Links::None,
        // Bump Bending's bend, sketch and rules are its component's
        // (mitcad#5823).
        D::SheetBumpBend(_) => Links::None,
        // A Jog's body and line are its component's (mitcad#7240).
        D::SheetJog(_) => Links::None,
        // Flatten's body, faces, edges and seam are its component's
        // (mitcad#6260).
        D::Flatten(_) => Links::None,
        // Infill Zones' body is its component's (mitcad#6068).
        D::InfillZones(_) => Links::None,
        // A Silhouette Curve's faces, bodies and direction are its
        // component's (mitcad#7003).
        D::SilhouetteCurve(_) => Links::None,
        // A hub's spline mating a shaft component's (mitcad#6486), and its
        // keyway (mitcad#6886): the feature it names, its link beside it.
        D::ShaftSpline(_) | D::ShaftGroove(_) => Links::At(Places {
            beside: &[("mate", "mate_link")],
            ids: &["mate"],
            ..Places::default()
        }),
        // A Bend Board's Kerf Cuts are its component's.
        D::BendBoard(_) => Links::None,
        // A Flatten Board's body is its component's.
        D::FlattenBoard(_) => Links::None,
        // A Bend Again's body and Flatten Board are its component's.
        D::BendAgain(_) => Links::None,
        // A Wing Structure's wing and its spars' curves are its component's
        // (mitcad#7196).
        D::WingStructure(_) => Links::None,
        // Linear Dimension's and Radial Dimension's body and faces are their
        // component's (mitcad#7919).
        D::LinearDimension(_) | D::RadialDimension(_) => Links::None,
        // A Fillet Radius's body and roundings are its component's
        // (mitcad#8202).
        D::RoundingRadius(_) => Links::None,
    }
}

/// How a pick reaches the replaced component's geometry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum Through {
    /// Through a replaced occurrence: the replacement's geometry now.
    Replaced,
    /// Through a replaced occurrence into a component inside the old one:
    /// the index of its path inside the replaced occurrence among
    /// [`Scope::tails`] (mitcad#4178), None when the path is no path inside
    /// it (or ends at the replaced occurrence).
    Inside(Option<u32>),
}

/// What a pick names.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Picked {
    Body(BodyUid),
    /// A face, edge or vertex, with the body its object names, if any.
    Element {
        body: Option<BodyUid>,
        element: Element,
    },
    Feature(FeatureUid),
    /// A mount frame named on the derived part that has it (mitcad#6937).
    Frame {
        part: FeatureUid,
        name: String,
    },
    /// The pattern a pattern of components follows (mitcad#6583).
    Pattern(FeatureUid),
    /// An origin plane, an origin axis or the origin of a component inside
    /// the old one (mitcad#7081).
    Origin(OriginDatum),
}

/// A pick of the replaced component's geometry in a definition.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Pick {
    /// The definition's field it is in (`projections 1`, `plane`).
    pub slot: String,
    /// Its text as the definition has it.
    pub text: String,
    pub picked: Picked,
    pub through: Through,
}

/// The occurrences replaced and the features of the old component (and of
/// those inside it).
pub(super) struct Scope<'a> {
    pub replaced: &'a BTreeSet<OccurrenceUid>,
    /// The old component's own features.
    pub own: &'a BTreeSet<FeatureUid>,
    /// The features of the components inside it.
    pub inside: &'a BTreeSet<FeatureUid>,
    /// The derived parts among both, whose mount frames are picked by
    /// their names (mitcad#6937).
    pub parts: &'a BTreeSet<FeatureUid>,
    /// The paths inside the old component (`O7`, `O7/O9`), each with its
    /// index (mitcad#4178).
    pub tails: &'a HashMap<Vec<OccurrenceUid>, u32>,
}

impl Scope<'_> {
    fn ours(&self, feature: &FeatureUid) -> bool {
        self.own.contains(feature) || self.inside.contains(feature)
    }
}

/// Where an occurrence path leads, for the picks seen through it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Path {
    /// It ends at a replaced occurrence.
    Replaced,
    /// It goes through one, deeper: its path inside it by its index among
    /// [`Scope::tails`] (None: none of them).
    Inside(Option<u32>),
    /// Elsewhere: through an occurrence that keeps the old component, or
    /// to another component.
    Other,
}

/// What the scan found in a definition: its picks and the bodies and
/// features keyed in its maps of links.
#[derive(Debug, Default)]
pub(super) struct Found {
    pub picks: Vec<Pick>,
    /// The bodies of the old component its maps of links key, each with
    /// how it is seen.
    pub keyed: Vec<(BodyUid, Through)>,
    /// The features of the old component its maps of links key.
    pub keyed_features: Vec<(FeatureUid, Through)>,
}

/// Where a face, edge or vertex pick lands: its body and text on the
/// replacement and how it matched (None: marked).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Landed {
    pub body: BodyUid,
    pub text: String,
    pub matched: Option<ReplaceMatch>,
}

/// The key of a face, edge or vertex pick: its object's body (None: the
/// object names none), its text and how it is seen.
pub(super) type ElementKey = (Option<BodyUid>, String, Through);

/// What a pick of a sketch or construction geometry the replacement has
/// no counterpart for becomes (mitcad#2707): a face of the replacement's
/// body that no face is (`F9:replaced`), so that its feature stays and
/// fails, or its projection is lost, until it is given other geometry, as
/// an unmatched face does ([`FaceName::replaced`]). A field that takes no
/// face gets an edge instead (`marks::settle`, mitcad#7062).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Marker {
    pub body: BodyUid,
    pub face: FaceName,
}

impl Marker {
    /// The marker as a reference (`{"body": "F9.b0", "face":
    /// "F9:replaced"}`), with the fields `kept` of the object it takes the
    /// place of (its own link).
    fn reference(&self, kept: Map<String, Value>) -> Value {
        let mut map = kept;
        map.insert("body".to_owned(), Value::String(self.body.to_string()));
        map.insert("face".to_owned(), Value::String(self.face.to_string()));
        Value::Object(map)
    }

    /// The marker as a reference to its face.
    pub(super) fn geometry(self) -> GeomRef {
        let Self { body, face } = self;
        GeomRef::Face { body, face }
    }

    /// The marker as a path (mitcad#6580): along an edge of the
    /// replacement's body that no edge is, between the marker face and
    /// itself (`{"body": "F9.b0", "edges": ["E{F9:replaced|F9:replaced}"]}`,
    /// `PathRef::is_replaced`).
    fn path(&self) -> Value {
        let edge = EdgeName::new(self.face.clone(), self.face.clone());
        serde_json::json!({"body": self.body.to_string(), "edges": [edge.to_string()]})
    }
}

/// The key of a pick of a derived part's own mount frame: the part, the
/// frame's name and how it is seen.
pub(super) type FrameKey = (FeatureUid, String, Through);

/// Where a pick of a derived part's own mount frame goes (mitcad#6937).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct FrameTo {
    /// The frame on the replacement's derived part, or its joint origin;
    /// marked, a face of the replacement that is not there.
    pub to: GeomRef,
    /// The path inside the replacement to the component that has the frame
    /// (empty: the replacement itself). None: marked.
    pub tail: Option<Vec<OccurrenceUid>>,
}

/// Where every pick goes, worked out by the parent module.
#[derive(Debug, Default)]
pub(super) struct Outcomes {
    pub elements: HashMap<ElementKey, Landed>,
    pub bodies: HashMap<(BodyUid, Through), BodyUid>,
    pub features: HashMap<(FeatureUid, Through), FeatureUid>,
    /// The sketches and construction geometry without a counterpart.
    pub marked: HashMap<(FeatureUid, Through), Marker>,
    /// The paths inside a replaced occurrence whose picks went to the
    /// replacement's component paired with theirs (mitcad#4178), each with
    /// the replacement's path that takes its place; the others are cut at
    /// the replaced occurrence.
    pub tails: HashMap<Vec<OccurrenceUid>, Vec<OccurrenceUid>>,
    /// The mount frames re-pointed, each with the path inside the
    /// replacement to the component that has its counterpart (mitcad#6933;
    /// empty: the replacement itself).
    pub frame_tails: HashMap<(FeatureUid, Through), Vec<OccurrenceUid>>,
    /// The mount frames the feature being re-pointed picks as a derived
    /// part's own. Set for each feature.
    pub frames: HashMap<FrameKey, FrameTo>,
    /// The origins of components inside the old one (mitcad#7081): the path
    /// inside the replacement to the component paired with each, bodies in
    /// it or not. The others are marked ([`Outcomes::origin_marker`]).
    pub origins: HashMap<Through, Vec<OccurrenceUid>>,
    /// What an origin without a counterpart becomes, when there is one.
    pub origin_marker: Option<Marker>,
}

impl Outcomes {
    /// What an origin seen `through` becomes when the component it is of has
    /// no counterpart.
    fn marker_of_origin(&self, through: Through) -> Option<Marker> {
        self.origin_marker
            .clone()
            .filter(|_| !self.origins.contains_key(&through))
    }

    /// Whether a mount frame or an origin leads to `inside`, a path inside
    /// the replacement.
    fn leads(&self, inside: &[OccurrenceUid]) -> bool {
        self.frame_tails
            .values()
            .chain(self.origins.values())
            .any(|tail| tail == inside)
            || self
                .frames
                .values()
                .any(|frame| frame.tail.as_deref() == Some(inside))
    }
}

/// The fields of an object that names a sketch's geometry, a feature's
/// curve, a mount frame or a datum (`{"sketch": "F4", "curve": "c2"}`, a
/// path's `chain` and `reversed` too, `{"feature": "F5"}`, `{"mount":
/// "F7:mount(slot)"}`, a 3D sketch's `{"spatial_sketch": "F6", ...}`, a
/// projection's `{"datum": "F8"}`), besides its own link.
const FEATURE_OBJECT: [&str; 11] = [
    "sketch",
    "curve",
    "curves",
    "point",
    "feature",
    "at",
    "reversed",
    "mount",
    "chain",
    "spatial_sketch",
    "datum",
];

/// Those of them that name the feature.
const NAMES_FEATURE: [&str; 5] = ["sketch", "feature", "mount", "spatial_sketch", "datum"];

/// The fields whose text is an origin of the component their object's own
/// link or path leads to (mitcad#7089): a Pattern at Points' point, the
/// datum a sketch projects. Another text read through such a path need not
/// be (an Envelope's `orientation` is its own component's).
const ORIGIN_FIELDS: [&str; 2] = ["datum", "point"];

/// The lists of references whose texts are such origins too: the geometry
/// an Envelope's box holds (mitcad#7911).
const ORIGIN_LISTS: [&str; 1] = ["geometry"];

/// [`origin_path`] for a text in the list of the field `key`: only those of
/// [`ORIGIN_LISTS`].
fn listed_origin_path(key: &str, path: Option<Path>) -> Option<Path> {
    path.filter(|_| ORIGIN_LISTS.contains(&key))
}

/// The path the text of the field `key` is an origin through: the one
/// beside the field, else for [`ORIGIN_FIELDS`] the one it is read through.
fn origin_path(beside: Option<Path>, key: &str, path: Option<Path>) -> Option<Path> {
    beside.or(path.filter(|_| ORIGIN_FIELDS.contains(&key)))
}

/// Whether an object is a sketch's projection, not a 3D sketch's source.
fn is_projection(map: &Map<String, Value>) -> bool {
    map.contains_key("entities")
}

/// Whether `map` is a profile region (a profile reference or a Loft's
/// section, `{"sketch": "F4", "region": "r{c1}"}`) or a Loft's section of a
/// sketch's or a curve feature's curves.
fn is_profile(map: &Map<String, Value>) -> bool {
    map.contains_key("region")
        || matches!(
            map.get("type").and_then(Value::as_str),
            Some("curves" | "feature_curve")
        )
}

/// The sketch of a definition's `profiles`, as it names it.
fn profiles_sketch(map: &Map<String, Value>) -> Option<&str> {
    map.get("profiles")?
        .as_array()?
        .first()?
        .get("sketch")?
        .as_str()
}

fn path_of(text: &str) -> Option<Vec<OccurrenceUid>> {
    if text.trim().is_empty() {
        return Some(Vec::new());
    }
    text.split('/')
        .map(|part| part.trim().parse::<OccurrenceUid>().ok())
        .collect()
}

/// The link an object is (`{"source": "O1/O4", "target": "O2"}`, with the
/// saved `position` it is seen in, if any: mitcad#7094). Read as the type
/// itself, which refuses other fields, so that a field it gets is known
/// here too.
fn link_of(map: &Map<String, Value>) -> Option<OccurrenceLink> {
    if map.is_empty() {
        return None;
    }
    OccurrenceLink::deserialize(map).ok()
}

fn is_link(map: &Map<String, Value>) -> bool {
    link_of(map).is_some()
}

fn link_source(value: &Value) -> Option<Vec<OccurrenceUid>> {
    value
        .as_object()
        .and_then(link_of)
        .map(|link| link.source.0)
}

/// A link's source or an occurrence path.
fn path_value(value: &Value) -> Option<Vec<OccurrenceUid>> {
    match value {
        Value::String(text) => path_of(text),
        other => link_source(other),
    }
}

/// The field of `map` at a place of [`Places::beside`]: its own
/// (`plane_link`), or one of an object in it (`planar.plane_link`).
fn field<'v>(map: &'v Map<String, Value>, place: &str) -> Option<&'v Value> {
    let mut names = place.split('.');
    let first = map.get(names.next()?)?;
    names.try_fold(first, |value, name| value.get(name))
}

/// [`field`], to change.
fn field_mut<'v>(map: &'v mut Map<String, Value>, place: &str) -> Option<&'v mut Value> {
    let mut names = place.split('.');
    let first = map.get_mut(names.next()?)?;
    names.try_fold(first, |value, name| value.get_mut(name))
}

/// The text of a reference to a mount frame (`{"mount":
/// "F7:mount(end_b)"}`).
fn mount_text(value: &Value) -> Option<&str> {
    let map = value.as_object().filter(|map| map.len() == 1)?;
    map.get("mount")?.as_str()
}

/// A top-level field's name for people: `plane`, `projections 2`.
pub(super) fn slot_name(key: &str, item: Option<usize>) -> String {
    let key = key.replace('_', " ");
    match item {
        Some(i) => format!("{key} {}", i + 1),
        None => key,
    }
}

/// The slot of a field: the object's (`slot`) below the top level, else
/// the field's own.
fn slot_of(slot: Option<&str>, key: &str, item: Option<usize>) -> String {
    slot.map_or_else(|| slot_name(key, item), str::to_owned)
}

/// What one definition's picks became, for its links and paths.
#[derive(Debug, Default)]
struct Moves {
    /// The bodies a body became.
    bodies: BTreeMap<BodyUid, BTreeSet<BodyUid>>,
    /// The path inside the replacement of a mount frame
    /// ([`Outcomes::frame_tails`]) or an origin ([`Outcomes::origins`]) just
    /// re-pointed, for the path it was read through.
    frame: Option<Vec<OccurrenceUid>>,
    /// Where the frames of a derived part went that were read through the
    /// part's link in a map (mitcad#6937): the link goes with each.
    part_frames: BTreeMap<FeatureUid, Vec<FrameTo>>,
}

/// One definition's picks, read and re-pointed.
pub(super) struct Picks<'a> {
    scope: &'a Scope<'a>,
    places: Places,
    /// The paths of the maps of links by body.
    body_links: BTreeMap<BodyUid, Path>,
    /// The paths of the maps of links by feature.
    feature_links: BTreeMap<FeatureUid, Path>,
    /// The origin planes and axes of components inside the old one, and how
    /// each is seen (mitcad#7081).
    origins: BTreeMap<OriginDatum, Through>,
    /// The paths of the profiles' own links by their sketch (mitcad#7075):
    /// the feature's other picks in that sketch without a link are seen
    /// through it too.
    profile_links: BTreeMap<FeatureUid, Path>,
}

impl<'a> Picks<'a> {
    /// Reads the maps of links of `value`, a definition's JSON form, at the
    /// `places` its type keeps them.
    pub(super) fn new(scope: &'a Scope<'a>, places: Places, value: &Value) -> Self {
        let mut picks = Self {
            scope,
            places,
            body_links: BTreeMap::new(),
            feature_links: BTreeMap::new(),
            origins: BTreeMap::new(),
            profile_links: BTreeMap::new(),
        };
        picks.read_maps(value);
        picks.read_profiles(value);
        picks
    }

    fn path(&self, path: &[OccurrenceUid]) -> Path {
        match path.iter().position(|o| self.scope.replaced.contains(o)) {
            Some(at) if at + 1 == path.len() => Path::Replaced,
            Some(at) => Path::Inside(self.scope.tails.get(&path[at + 1..]).copied()),
            None => Path::Other,
        }
    }

    /// The maps of links by body, by feature and by origin of `value`.
    fn read_maps(&mut self, value: &Value) {
        match value {
            Value::Object(map) => {
                for (key, item) in map {
                    if self.places.is_origin_map(key) {
                        for (origin, link) in item.as_object().into_iter().flatten() {
                            let path = self.path(&link_source(link).unwrap_or_default());
                            if let Path::Inside(tail) = path
                                && let Some(origin) = OriginDatum::parse(origin)
                            {
                                self.origins.insert(origin, Through::Inside(tail));
                            }
                        }
                        continue;
                    }
                    let by_body = self.places.bodies.contains(&key.as_str());
                    let by_feature = self.places.features.iter().any(|(m, _)| m == key);
                    match item.as_object() {
                        Some(links) if by_body || by_feature => {
                            for (k, link) in links {
                                let path = self.path(&link_source(link).unwrap_or_default());
                                if by_body && let Ok(body) = k.parse::<BodyUid>() {
                                    self.body_links.insert(body, path);
                                } else if by_feature && let Ok(feature) = k.parse::<FeatureUid>() {
                                    self.feature_links.insert(feature, path);
                                }
                            }
                        }
                        _ => self.read_maps(item),
                    }
                }
            }
            Value::Array(items) => {
                for item in items {
                    self.read_maps(item);
                }
            }
            _ => {}
        }
    }

    /// The links of the profiles in `value`, each by its sketch; the first
    /// one, where a Loft's sections see one sketch at several places.
    fn read_profiles(&mut self, value: &Value) {
        match value {
            Value::Object(map) => {
                if map.contains_key("region")
                    && let Some(sketch) = map.get("sketch").and_then(Value::as_str)
                    && let Ok(sketch) = sketch.parse::<FeatureUid>()
                    && let Some(path) = self.own_path(map)
                {
                    self.profile_links.entry(sketch).or_insert(path);
                    return;
                }
                for item in map.values() {
                    self.read_profiles(item);
                }
            }
            Value::Array(items) => {
                for item in items {
                    self.read_profiles(item);
                }
            }
            _ => {}
        }
    }

    /// The path of an object: its own link or path.
    fn own_path(&self, map: &Map<String, Value>) -> Option<Path> {
        self.own_place(map).map(|(_, path)| path)
    }

    /// The field that is an object's own link or path, and its path.
    fn own_place(&self, map: &Map<String, Value>) -> Option<(&'static str, Path)> {
        self.places
            .own
            .iter()
            .find_map(|key| Some((*key, path_value(map.get(*key)?)?)))
            .map(|(key, p)| (key, self.path(&p)))
    }

    /// The path of a field: the link or path beside it.
    fn beside(&self, map: &Map<String, Value>, key: &str) -> Option<Path> {
        self.beside_place(map, key).map(|(_, path)| path)
    }

    /// The field that is the link or path beside the field `key`, and its
    /// path.
    fn beside_place(&self, map: &Map<String, Value>, key: &str) -> Option<(&'static str, Path)> {
        self.places
            .beside
            .iter()
            .filter(|(field, _)| *field == key)
            .find_map(|(_, path)| Some((*path, path_value(field(map, path)?)?)))
            .map(|(place, p)| (place, self.path(&p)))
    }

    fn skipped(&self, key: &str) -> bool {
        TEXT_FIELDS.contains(&key)
            || self.places.is_path(key)
            || self.places.is_map(key)
            || self.places.is_origin_map(key)
            || self.is_follow(key)
    }

    /// The origin plane or axis of a component inside the old one that
    /// `text`, a reference, is, and how it is seen: through `at`, the link
    /// or path it is read through (mitcad#7089, [`origin_path`]), else
    /// through its link in a map (mitcad#7081).
    fn origin(&self, text: &str, at: Option<Path>) -> Option<(OriginDatum, Through)> {
        let origin = OriginDatum::parse(text)?;
        let through = match at {
            Some(Path::Inside(tail)) => Through::Inside(tail),
            // The occurrence's own, or another component's.
            Some(Path::Replaced | Path::Other) => return None,
            None => *self.origins.get(&origin)?,
        };
        Some((origin, through))
    }

    /// Records the origin `text` is, read through `at`, if any.
    fn scan_origin(&self, text: &str, at: Option<Path>, slot: &str, found: &mut Found) -> bool {
        let Some((origin, through)) = self.origin(text, at) else {
            return false;
        };
        found.picks.push(Pick {
            slot: slot.to_owned(),
            text: text.to_owned(),
            picked: Picked::Origin(origin),
            through,
        });
        true
    }

    /// The marker that takes the place of the origin `text`, read through
    /// `at`, without a counterpart: a face for a plane, an edge for an axis
    /// or a point.
    fn marked_origin(&self, text: &str, at: Option<Path>, outcomes: &Outcomes) -> Option<Value> {
        let (origin, through) = self.origin(text, at)?;
        let marker = outcomes.marker_of_origin(through)?;
        let geometry = if origin.kind() == DatumKind::Plane {
            marker.geometry()
        } else {
            let edge = EdgeName::new(marker.face.clone(), marker.face.clone());
            GeomRef::Edge {
                body: marker.body,
                edge,
            }
        };
        serde_json::to_value(geometry).ok()
    }

    /// The pattern followed, read and re-pointed on its own
    /// ([`Picks::followed`], [`Picks::apply_followed`]).
    fn is_follow(&self, key: &str) -> bool {
        self.places.follow && key == FOLLOW
    }

    /// The pattern the definition `map` follows, when it is seen through a
    /// replaced occurrence, and how (mitcad#6583).
    fn followed(&self, map: &Map<String, Value>) -> Option<(FeatureUid, Through)> {
        if !self.places.follow {
            return None;
        }
        let follow = map.get(FOLLOW)?.as_object()?;
        let uid = follow
            .get("feature")?
            .as_str()?
            .parse::<FeatureUid>()
            .ok()
            .filter(|uid| self.scope.ours(uid))?;
        let path = self.path(&path_value(follow.get("occurrence")?)?);
        Some((uid, self.seen(path, &Picked::Pattern(uid))?))
    }

    /// Re-points the pattern the definition `map` follows, else marks it as
    /// missing, its occurrence path as [`Picks::shorten`] leaves it.
    fn apply_followed(&self, map: &mut Map<String, Value>, outcomes: &Outcomes) -> bool {
        let Some(key) = self.followed(map) else {
            return false;
        };
        let Some(Value::Object(follow)) = map.get_mut(FOLLOW) else {
            return false;
        };
        let to = outcomes
            .features
            .get(&key)
            .copied()
            .unwrap_or(FeatureUid::MISSING);
        follow.insert("feature".to_owned(), Value::String(to.to_string()));
        if let Some(Value::String(path)) = follow.get_mut("occurrence") {
            self.shorten(path, outcomes);
        }
        true
    }

    /// What `text` names of the old component or of one inside it (a
    /// parameter's marker, `\u{1}0`, names nothing).
    fn classify(&self, text: &str) -> Option<Picked> {
        if !text.starts_with(['F', 'E', 'V']) {
            return None;
        }
        let ours = |f: &FeatureUid| self.scope.ours(f);
        if let Ok(body) = text.parse::<BodyUid>() {
            return ours(&body.feature).then_some(Picked::Body(body));
        }
        if let Ok(uid) = text.parse::<FeatureUid>() {
            return ours(&uid).then_some(Picked::Feature(uid));
        }
        // A sketch's entity or an Intersection Curve's curve (`F4/c2`).
        if let Some((head, _)) = text.split_once('/')
            && let Ok(uid) = head.parse::<FeatureUid>()
        {
            return ours(&uid).then_some(Picked::Feature(uid));
        }
        // A mount frame names its feature, not a face; its name is no key
        // of a face's name (mitcad#6580).
        if text.contains(":mount(") {
            let (uid, name) = crate::features::geom_ref::parse_mount(text).ok()?;
            return ours(&uid).then(|| {
                if self.scope.parts.contains(&uid) {
                    Picked::Frame { part: uid, name }
                } else {
                    Picked::Feature(uid)
                }
            });
        }
        let name = text.parse::<TopoName>().ok()?;
        let element = match name {
            TopoName::Face(face) => Element::Face(face),
            TopoName::Edge(edge) => Element::Edge(edge),
            TopoName::Vertex(vertex) => Element::Vertex(vertex),
        };
        let features = element.features();
        (!features.is_empty() && features.iter().all(ours)).then_some(Picked::Element {
            body: None,
            element,
        })
    }

    fn is_inside(&self, picked: &Picked) -> bool {
        let inside = |f: &FeatureUid| self.scope.inside.contains(f);
        match picked {
            Picked::Body(body) => inside(&body.feature),
            Picked::Element { element, .. } => element.features().iter().any(inside),
            Picked::Feature(uid) | Picked::Pattern(uid) | Picked::Frame { part: uid, .. } => {
                inside(uid)
            }
            // Read only where it is ([`Picks::origin`]).
            Picked::Origin(_) => true,
        }
    }

    fn seen(&self, path: Path, picked: &Picked) -> Option<Through> {
        match path {
            Path::Replaced if self.is_inside(picked) => Some(Through::Inside(None)),
            Path::Replaced => Some(Through::Replaced),
            Path::Inside(tail) => Some(Through::Inside(tail)),
            Path::Other => None,
        }
    }

    /// How a pick is seen: through `path` (its object's or field's), else
    /// its body's or feature's link, else that of the profiles of the same
    /// sketch; None: through an occurrence that keeps the component, or none
    /// (the feature's own component).
    fn through(
        &self,
        path: Option<Path>,
        picked: &Picked,
        body: Option<BodyUid>,
    ) -> Option<Through> {
        let keyed = match picked {
            Picked::Body(b) => self.body_links.get(b),
            Picked::Element { .. } => body.and_then(|b| self.body_links.get(&b)),
            Picked::Feature(uid) | Picked::Frame { part: uid, .. } => self
                .feature_links
                .get(uid)
                .or_else(|| self.profile_links.get(uid)),
            // Through its own path alone ([`Picks::followed`]), or its own
            // link ([`Picks::origin`]).
            Picked::Pattern(_) | Picked::Origin(_) => None,
        };
        path.or_else(|| keyed.copied())
            .and_then(|path| self.seen(path, picked))
    }

    /// The picks of `value`, a definition's JSON form (see the module
    /// documentation).
    pub(super) fn scan(&self, value: &Value) -> Found {
        let mut found = Found::default();
        if let Value::Object(map) = value {
            self.scan_object(map, None, None, &mut found);
            if let Some((uid, through)) = self.followed(map) {
                found.picks.push(Pick {
                    slot: slot_name(FOLLOW, None),
                    text: uid.to_string(),
                    picked: Picked::Pattern(uid),
                    through,
                });
            }
        }
        // The bodies and features its maps of links key.
        for (body, path) in &self.body_links {
            if self.scope.ours(&body.feature)
                && let Some(through) = self.seen(*path, &Picked::Body(*body))
            {
                found.keyed.push((*body, through));
            }
        }
        for (feature, path) in &self.feature_links {
            if self.scope.ours(feature)
                && let Some(through) = self.seen(*path, &Picked::Feature(*feature))
            {
                found.keyed_features.push((*feature, through));
            }
        }
        found
    }

    fn scan_value(
        &self,
        value: &Value,
        path: Option<Path>,
        slot: &str,
        body: Option<BodyUid>,
        found: &mut Found,
    ) {
        match value {
            Value::String(text) => {
                self.scan_text(text, path, slot, body, found);
            }
            Value::Array(items) => {
                for item in items {
                    self.scan_value(item, path, slot, body, found);
                }
            }
            Value::Object(map) => self.scan_object(map, path, Some(slot), found),
            _ => {}
        }
    }

    /// Records the pick `text` is, if any; whether it is a face, edge or
    /// vertex of the old component.
    fn scan_text(
        &self,
        text: &str,
        path: Option<Path>,
        slot: &str,
        body: Option<BodyUid>,
        found: &mut Found,
    ) -> bool {
        if self.scan_origin(text, None, slot, found) {
            return false;
        }
        let Some(mut picked) = self.classify(text) else {
            return false;
        };
        if let Picked::Element { body: b, .. } = &mut picked {
            *b = body;
        }
        let is_element = matches!(picked, Picked::Element { .. });
        if let Some(through) = self.through(path, &picked, body) {
            found.picks.push(Pick {
                slot: slot.to_owned(),
                text: text.to_owned(),
                picked,
                through,
            });
        }
        is_element
    }

    /// An object's picks; `slot` None for the definition itself, whose
    /// fields are the slots.
    fn scan_object(
        &self,
        map: &Map<String, Value>,
        path: Option<Path>,
        slot: Option<&str>,
        found: &mut Found,
    ) {
        if is_link(map) {
            return;
        }
        let path = self.own_path(map).or(path);
        let body = self.object_body(map);
        let mut elements = false;
        for (key, item) in map {
            if self.skipped(key) || key == "body" {
                continue;
            }
            let beside = self.beside(map, key);
            let path = beside.or(path);
            match item {
                Value::String(text) => {
                    let slot = slot_of(slot, key, None);
                    if self.scan_origin(text, origin_path(beside, key, path), &slot, found) {
                        continue;
                    }
                    elements |= self.scan_text(text, path, &slot, body, found);
                }
                Value::Array(items) => {
                    for (i, item) in items.iter().enumerate() {
                        let slot = slot_of(slot, key, Some(i));
                        match item {
                            Value::String(text) => {
                                let origin_at = listed_origin_path(key, path);
                                if self.scan_origin(text, origin_at, &slot, found) {
                                    continue;
                                }
                                elements |= self.scan_text(text, path, &slot, body, found);
                            }
                            other => self.scan_value(other, path, &slot, None, found),
                        }
                    }
                }
                other => self.scan_value(other, path, &slot_of(slot, key, None), None, found),
            }
        }
        // A body alone (`{"body": "F3.b0"}`, a tool's).
        if !elements && let Some(text) = map.get("body").and_then(Value::as_str) {
            self.scan_text(text, path, &slot_of(slot, "body", None), None, found);
        }
    }

    /// The body an object names, when it is the old component's or one
    /// inside it.
    fn object_body(&self, map: &Map<String, Value>) -> Option<BodyUid> {
        map.get("body")
            .and_then(Value::as_str)
            .and_then(|t| match self.classify(t) {
                Some(Picked::Body(body)) => Some(body),
                _ => None,
            })
    }

    /// Re-points the picks of `value` as `outcomes` says, shortens the
    /// paths that went into a component inside the old one to the
    /// replaced occurrence, and renames the keys of the maps of links to
    /// the bodies and features they became. Returns whether anything
    /// changed.
    pub(super) fn apply(&self, value: &mut Value, outcomes: &Outcomes) -> bool {
        let mut moves = Moves::default();
        let mut changed = false;
        if let Value::Object(map) = value {
            changed |= self.apply_object(map, None, outcomes, &mut moves);
            changed |= self.apply_followed(map, outcomes);
        }
        changed |= self.fix_links(value, outcomes, &moves);
        changed
    }

    fn apply_value(
        &self,
        value: &mut Value,
        path: Option<Path>,
        outcomes: &Outcomes,
        moves: &mut Moves,
    ) -> bool {
        if self.apply_frame(value, path, outcomes, moves) {
            return true;
        }
        match value {
            Value::String(text) => {
                let mut at = Landing::default();
                self.apply_text(text, path, &mut at, outcomes, moves)
            }
            Value::Array(items) => {
                let mut changed = false;
                for item in items {
                    if let Some(marked) = self.marked_item(item, path, outcomes) {
                        *item = marked;
                        changed = true;
                        continue;
                    }
                    changed |= self.apply_value(item, path, outcomes, moves);
                }
                changed
            }
            Value::Object(map) => self.apply_object(map, path, outcomes, moves),
            _ => false,
        }
    }

    /// Re-points `value` when it is a reference to a mount frame of a
    /// derived part of the old component (mitcad#6937).
    fn apply_frame(
        &self,
        value: &mut Value,
        path: Option<Path>,
        outcomes: &Outcomes,
        moves: &mut Moves,
    ) -> bool {
        let Some(picked) = mount_text(value).and_then(|text| self.classify(text)) else {
            return false;
        };
        let Some(through) = self.through(path, &picked, None) else {
            return false;
        };
        let Picked::Frame { part, name } = picked else {
            return false;
        };
        let Some(frame) = outcomes.frames.get(&(part, name, through)) else {
            return false;
        };
        let Ok(new) = serde_json::to_value(&frame.to) else {
            return false;
        };
        // The path it is read through goes with it: its object's or the one
        // beside its field, else the part's link in a map.
        if path.is_none() {
            moves
                .part_frames
                .entry(part)
                .or_default()
                .push(frame.clone());
        } else if let Some(tail) = &frame.tail {
            moves.frame = Some(tail.clone());
        }
        if new == *value {
            return false;
        }
        *value = new;
        true
    }

    /// The marker that takes the place of `value` (a sketch's or
    /// construction geometry's pick, or an object naming a sketch's
    /// geometry) when it names a feature without a counterpart, with the
    /// fields of the object to keep (its own link).
    fn marker_of(
        &self,
        value: &Value,
        path: Option<Path>,
        outcomes: &Outcomes,
    ) -> Option<(Marker, Map<String, Value>)> {
        let (text, path, kept) = match value {
            Value::String(text) => (text.as_str(), path, Map::new()),
            Value::Object(map)
                if NAMES_FEATURE.iter().any(|k| map.contains_key(*k))
                    && map.keys().all(|k| {
                        FEATURE_OBJECT.contains(&k.as_str())
                            || self.places.own.contains(&k.as_str())
                    }) =>
            {
                let text = NAMES_FEATURE
                    .iter()
                    .find_map(|k| map.get(*k))
                    .and_then(Value::as_str)?;
                let kept: Map<String, Value> = map
                    .iter()
                    .filter(|(k, _)| self.places.own.contains(&k.as_str()))
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                (text, self.own_path(map).or(path), kept)
            }
            _ => return None,
        };
        // An origin a sketch projects (mitcad#7089); one that is a field's
        // text is [`Picks::marked_origin`]'s.
        if value.is_object()
            && let Some((_, through)) = self.origin(text, path)
        {
            return outcomes
                .marker_of_origin(through)
                .map(|marker| (marker, kept));
        }
        self.marked_feature(text, path, outcomes)
            .map(|marker| (marker.clone(), kept))
    }

    /// The marker of the sketch, construction geometry or curve feature
    /// `text` names, when it has no counterpart.
    fn marked_feature<'o>(
        &self,
        text: &str,
        path: Option<Path>,
        outcomes: &'o Outcomes,
    ) -> Option<&'o Marker> {
        let Some(Picked::Feature(uid)) = self.classify(text) else {
            return None;
        };
        let through = self.through(path, &Picked::Feature(uid), None)?;
        if outcomes.features.contains_key(&(uid, through)) {
            return None;
        }
        outcomes.marked.get(&(uid, through))
    }

    /// Marks `map`, a profile (a region, curves of a sketch as a profile, a
    /// Loft's section of curves), when its sketch or curve feature has no
    /// counterpart (mitcad#7075); whether it did. A profile has no place for
    /// a face or an edge, so it names [`FeatureUid::MISSING`] instead, its
    /// region or curves kept and its link gone, as there is nothing left to
    /// see through it.
    fn mark_profile(
        &self,
        map: &mut Map<String, Value>,
        path: Option<Path>,
        outcomes: &Outcomes,
    ) -> bool {
        let path = self.own_path(map).or(path);
        let Some(key) = ["sketch", "feature"]
            .into_iter()
            .find(|key| map.contains_key(*key))
        else {
            return false;
        };
        let marked = map
            .get(key)
            .and_then(Value::as_str)
            .is_some_and(|text| self.marked_feature(text, path, outcomes).is_some());
        if marked {
            map.insert(
                key.to_owned(),
                Value::String(FeatureUid::MISSING.to_string()),
            );
            for own in self.places.own {
                map.remove(*own);
            }
        }
        marked
    }

    /// What takes the place of `value`, an item of a list, when it has no
    /// counterpart.
    fn marked_item(&self, value: &Value, path: Option<Path>, outcomes: &Outcomes) -> Option<Value> {
        value
            .as_str()
            .and_then(|text| self.marked_origin(text, None, outcomes))
            .or_else(|| {
                let (marker, kept) = self.marker_of(value, path, outcomes)?;
                Some(marker.reference(kept))
            })
    }

    /// Re-points one text, as [`Picks::scan_text`] read it.
    fn apply_text(
        &self,
        text: &mut String,
        path: Option<Path>,
        at: &mut Landing,
        outcomes: &Outcomes,
        moves: &mut Moves,
    ) -> bool {
        let Some(mut picked) = self.classify(text) else {
            return false;
        };
        if let Picked::Element { body: b, .. } = &mut picked {
            *b = at.body;
            at.elements = true;
        }
        let Some(through) = self.through(path, &picked, at.body) else {
            return false;
        };
        let new = match &picked {
            Picked::Body(old) => {
                let Some(new) = outcomes.bodies.get(&(*old, through)) else {
                    return false;
                };
                moves.bodies.entry(*old).or_default().insert(*new);
                new.to_string()
            }
            Picked::Feature(old) | Picked::Pattern(old) => {
                let Some(new) = outcomes.features.get(&(*old, through)) else {
                    return false;
                };
                // The path it is read through goes with a mount frame; its
                // link in a map does in [`Picks::rekey`].
                if path.is_some()
                    && let Some(tail) = outcomes.frame_tails.get(&(*old, through))
                {
                    moves.frame = Some(tail.clone());
                }
                format!("{new}{}", &text[old.to_string().len()..])
            }
            // The whole reference is written anew ([`Picks::apply_frame`]).
            // An origin keeps its name; its link moves
            // ([`Picks::lead_origins`]).
            Picked::Frame { .. } | Picked::Origin(_) => return false,
            Picked::Element { element, .. } => {
                let Some(landed) = outcomes.elements.get(&(at.body, text.clone(), through)) else {
                    return false;
                };
                match at.first {
                    // An object with a body has its faces, edges and
                    // vertices on that one body: one that landed on
                    // another is marked on it.
                    Some(first) if at.body.is_some() && first != landed.body => {
                        super::geometry_text(&super::marked(&element.geom_ref(first), first))
                            .unwrap_or_else(|| landed.text.clone())
                    }
                    _ => {
                        at.first.get_or_insert(landed.body);
                        landed.text.clone()
                    }
                }
            }
        };
        if new == *text {
            return false;
        }
        *text = new;
        true
    }

    fn apply_object(
        &self,
        map: &mut Map<String, Value>,
        path: Option<Path>,
        outcomes: &Outcomes,
        moves: &mut Moves,
    ) -> bool {
        if is_link(map) {
            return false;
        }
        if is_profile(map) && self.mark_profile(map, path, outcomes) {
            return true;
        }
        let own = self.own_place(map);
        let path = own.map(|(_, path)| path).or(path);
        // The sketch of the profiles, which the curves swept beside them are
        // of too (mitcad#7075).
        let profiled = profiles_sketch(map).map(str::to_owned);
        let section_of_curves = map.get("type").and_then(Value::as_str) == Some("profile_curves");
        let mut at = Landing {
            body: self.object_body(map),
            ..Landing::default()
        };
        let mut changed = false;
        // A projection of a sketch's geometry without a counterpart: a
        // projection of the marker face, on its body.
        let mut marked_body: Option<BodyUid> = None;
        let projection = self.places.projections && is_projection(map);
        let keys: Vec<String> = map.keys().cloned().collect();
        for key in keys {
            if self.skipped(&key) || key == "body" {
                continue;
            }
            let beside = self.beside_place(map, &key);
            let beside_path = beside.map(|(_, path)| path);
            let path = beside_path.or(path);
            let Some(item) = map.get_mut(&key) else {
                continue;
            };
            // An origin of a component inside (mitcad#7089): marked, or
            // where its path leads now.
            let origin_at = origin_path(beside_path, &key, path);
            if let Some(marked) = item
                .as_str()
                .and_then(|text| self.marked_origin(text, origin_at, outcomes))
            {
                *item = marked;
                changed = true;
                continue;
            }
            let origin_tail = origin_at
                .and_then(|_| self.origin(item.as_str()?, origin_at))
                .and_then(|(_, through)| outcomes.origins.get(&through));
            // The curves beside marked profiles are marked as they are, so
            // that both stay of one sketch.
            if key == "curves"
                && let Value::Object(curves) = item
                && profiled.is_some()
                && curves.get("sketch").and_then(Value::as_str) == profiled.as_deref()
                && self.mark_profile(curves, path, outcomes)
            {
                changed = true;
                continue;
            }
            let profile_curves = key == "profile_curves" || (section_of_curves && key == "entries");
            if let Some((marker, kept)) = self.marker_of(item, path, outcomes) {
                if key == "source" && projection && item.is_object() {
                    *item = Value::String(marker.face.to_string());
                    marked_body = Some(marker.body);
                } else if self.places.paths.contains(&key.as_str()) {
                    *item = marker.path();
                } else if self.places.ids.contains(&key.as_str()) {
                    *item = Value::String(marker.body.feature.to_string());
                } else {
                    *item = marker.reference(kept);
                }
                changed = true;
                continue;
            }
            let outer = std::mem::replace(&mut moves.frame, origin_tail.cloned());
            match item {
                Value::String(text) => {
                    changed |= self.apply_text(text, path, &mut at, outcomes, moves);
                }
                Value::Array(items) => {
                    for item in items {
                        if profile_curves
                            && let Value::Object(entry) = item
                            && self.mark_profile(entry, path, outcomes)
                        {
                            changed = true;
                            continue;
                        }
                        // An origin in the list, marked, or where its path
                        // leads now, as one that is a field's text.
                        let listed_at = listed_origin_path(&key, path);
                        if let Some(text) = item.as_str()
                            && let Some((_, through)) = self.origin(text, listed_at)
                        {
                            if let Some(marked) = self.marked_origin(text, listed_at, outcomes) {
                                *item = marked;
                                changed = true;
                            } else if let Some(tail) = outcomes.origins.get(&through) {
                                moves.frame = Some(tail.clone());
                            }
                            continue;
                        }
                        if let Some(marked) = self.marked_item(item, path, outcomes) {
                            *item = marked;
                            changed = true;
                            continue;
                        }
                        match item {
                            Value::String(text) => {
                                changed |= self.apply_text(text, path, &mut at, outcomes, moves);
                            }
                            other => changed |= self.apply_value(other, path, outcomes, moves),
                        }
                    }
                }
                other => changed |= self.apply_value(other, path, outcomes, moves),
            }
            // The path a mount frame or an origin here was read through; one
            // of an object further out is that object's to change.
            if let Some((place, _)) = beside.or(own)
                && let Some(tail) = moves.frame.take()
            {
                changed |= self.lead_to(field_mut(map, place), &tail);
            }
            if moves.frame.is_none() {
                moves.frame = outer;
            }
        }
        if let Some(old) = at.body
            && let Some(Value::String(text)) = map.get_mut("body")
        {
            if at.elements {
                // The body its faces, edges or vertices landed on.
                if let Some(new) = at.first
                    && new != old
                {
                    moves.bodies.entry(old).or_default().insert(new);
                    *text = new.to_string();
                    changed = true;
                }
            } else {
                let mut alone = Landing::default();
                changed |= self.apply_text(text, path, &mut alone, outcomes, moves);
            }
        }
        if let Some(body) = marked_body {
            map.insert("body".to_owned(), Value::String(body.to_string()));
        }
        changed
    }

    /// Shortens the links and occurrence paths that went through a
    /// replaced occurrence into a component inside it, moves the links of
    /// marked features to their marker's body, and renames the keys of the
    /// maps of links to the bodies and features they became.
    fn fix_links(&self, value: &mut Value, outcomes: &Outcomes, moves: &Moves) -> bool {
        match value {
            Value::Object(map) => {
                let mut changed = self.move_marked(map, outcomes, moves);
                changed |= self.lead_origins(map, outcomes);
                for (key, item) in map.iter_mut() {
                    if self.is_follow(key) || self.places.is_origin_map(key) {
                        continue;
                    }
                    if self.places.is_map(key) {
                        if let Value::Object(links) = item {
                            changed |= self.rekey(links, outcomes, moves);
                        }
                        continue;
                    }
                    if self.places.is_path(key) {
                        changed |= match item {
                            Value::String(text) => self.shorten(text, outcomes),
                            Value::Object(link) if is_link(link) => {
                                self.shorten_link(link, outcomes)
                            }
                            _ => false,
                        };
                        continue;
                    }
                    changed |= self.fix_links(item, outcomes, moves);
                }
                changed
            }
            Value::Array(items) => {
                let mut changed = false;
                for item in items {
                    changed |= self.fix_links(item, outcomes, moves);
                }
                changed
            }
            _ => false,
        }
    }

    /// The links of marked features (in a map by feature) go to the map by
    /// body of the same object, keyed by their marker's body: the marker is
    /// a face of that body, read through the same link; without such a map
    /// they go. So does the link of a derived part for its marked frames; its
    /// key goes in [`Picks::rekey`].
    fn move_marked(
        &self,
        map: &mut Map<String, Value>,
        outcomes: &Outcomes,
        moves: &Moves,
    ) -> bool {
        let mut changed = false;
        for (by_feature, by_body) in self.places.features {
            let mut moved: Vec<(BodyUid, Value)> = Vec::new();
            if let Some(Value::Object(links)) = map.get_mut(*by_feature) {
                let keys: Vec<String> = links.keys().cloned().collect();
                for key in keys {
                    let Ok(uid) = key.parse::<FeatureUid>() else {
                        continue;
                    };
                    if let Some(frames) = moves.part_frames.get(&uid) {
                        for frame in frames {
                            if let GeomRef::Face { body, .. } = &frame.to
                                && let Some(link) = links.get(&key)
                            {
                                moved.push((*body, link.clone()));
                            }
                        }
                        continue;
                    }
                    let Some(through) = self
                        .feature_links
                        .get(&uid)
                        .and_then(|path| self.seen(*path, &Picked::Feature(uid)))
                        .filter(|_| self.scope.ours(&uid))
                    else {
                        continue;
                    };
                    if outcomes.features.contains_key(&(uid, through)) {
                        continue;
                    }
                    let Some(marker) = outcomes.marked.get(&(uid, through)) else {
                        continue;
                    };
                    if let Some(link) = links.remove(&key) {
                        moved.push((marker.body, link));
                    }
                }
            }
            if moved.is_empty() {
                continue;
            }
            changed = true;
            // No map by body (a path's links, mitcad#5438).
            if by_body.is_empty() {
                continue;
            }
            let target = map
                .entry((*by_body).to_owned())
                .or_insert_with(|| Value::Object(Map::new()));
            if let Value::Object(links) = target {
                for (body, mut link) in moved {
                    if let Value::Object(fields) = &mut link {
                        self.shorten_link(fields, outcomes);
                    }
                    links.entry(body.to_string()).or_insert(link);
                }
            }
        }
        changed
    }

    /// The links of the origins of components inside the old one
    /// (mitcad#7081): through the replacement's component paired with it;
    /// without one, in the map by body of the same object, keyed by the
    /// marker's body and cut at the replaced occurrence, as
    /// [`Picks::move_marked`] moves a feature's.
    fn lead_origins(&self, map: &mut Map<String, Value>, outcomes: &Outcomes) -> bool {
        let mut changed = false;
        for (by_origin, by_body) in self.places.origins {
            let mut marked: Vec<(BodyUid, Value)> = Vec::new();
            if let Some(Value::Object(links)) = map.get_mut(*by_origin) {
                let keys: Vec<String> = links.keys().cloned().collect();
                for key in keys {
                    let Some((_, through)) = self.origin(&key, None) else {
                        continue;
                    };
                    if let Some(tail) = outcomes.origins.get(&through) {
                        changed |= self.lead_to(links.get_mut(&key), tail);
                    } else if let Some(marker) = &outcomes.origin_marker
                        && let Some(mut link) = links.remove(&key)
                    {
                        self.lead_to(Some(&mut link), &[]);
                        marked.push((marker.body, link));
                    }
                }
            }
            if marked.is_empty() {
                continue;
            }
            changed = true;
            let target = map
                .entry((*by_body).to_owned())
                .or_insert_with(|| Value::Object(Map::new()));
            if let Value::Object(links) = target {
                for (body, link) in marked {
                    links.entry(body.to_string()).or_insert(link);
                }
            }
        }
        changed
    }

    /// An occurrence path into a component inside a replaced occurrence:
    /// through the replacement's component paired with it when its picks
    /// went there (mitcad#4178, [`Outcomes::tails`]), else cut at the
    /// replaced occurrence.
    fn shorten(&self, text: &mut String, outcomes: &Outcomes) -> bool {
        let Some(path) = path_of(text) else {
            return false;
        };
        let Some(at) = path.iter().position(|o| self.scope.replaced.contains(o)) else {
            return false;
        };
        if at + 1 == path.len() {
            return false;
        }
        let inside = &path[at + 1..];
        // Where a mount frame (mitcad#6933) or an origin (mitcad#7089) leads
        // already: a path inside the replacement, never one inside the old
        // component.
        if outcomes.leads(inside) {
            return false;
        }
        let tail = outcomes.tails.get(inside).map_or(&[][..], Vec::as_slice);
        self.set_tail(text, tail)
    }

    /// The link or path `place` through a replaced occurrence made to lead
    /// to `tail` inside the replacement.
    fn lead_to(&self, place: Option<&mut Value>, tail: &[OccurrenceUid]) -> bool {
        match place {
            Some(Value::String(text)) => self.set_tail(text, tail),
            Some(Value::Object(link)) => match link.get_mut("source") {
                Some(Value::String(text)) => self.set_tail(text, tail),
                _ => false,
            },
            _ => false,
        }
    }

    /// The path `text` up to the replaced occurrence, then `tail`.
    fn set_tail(&self, text: &mut String, tail: &[OccurrenceUid]) -> bool {
        let Some(path) = path_of(text) else {
            return false;
        };
        let Some(at) = path.iter().position(|o| self.scope.replaced.contains(o)) else {
            return false;
        };
        let new = path[..=at]
            .iter()
            .chain(tail)
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("/");
        if new == *text {
            return false;
        }
        *text = new;
        true
    }

    fn shorten_link(&self, map: &mut Map<String, Value>, outcomes: &Outcomes) -> bool {
        match map.get_mut("source") {
            Some(Value::String(text)) => self.shorten(text, outcomes),
            _ => false,
        }
    }

    /// The keys of a map of links renamed to the bodies (all of them) or
    /// the feature each became.
    fn rekey(&self, map: &mut Map<String, Value>, outcomes: &Outcomes, moves: &Moves) -> bool {
        let mut changed = false;
        let mut out = Map::new();
        for (key, mut link) in std::mem::take(map) {
            let feature = key.parse::<FeatureUid>().ok().and_then(|old| {
                let path = self.feature_links.get(&old)?;
                let through = self.seen(*path, &Picked::Feature(old))?;
                self.scope.ours(&old).then_some((old, through))
            });
            // A derived part's link leads to each of its frames
            // (mitcad#6937), under the feature the frame is on now.
            if let Some(frames) = feature.and_then(|(old, _)| moves.part_frames.get(&old)) {
                changed = true;
                for frame in frames {
                    let (Some(tail), GeomRef::Datum(to) | GeomRef::Mount { feature: to, .. }) =
                        (&frame.tail, &frame.to)
                    else {
                        continue;
                    };
                    let mut link = link.clone();
                    self.lead_to(Some(&mut link), tail);
                    out.insert(to.to_string(), link);
                }
                continue;
            }
            // A mount frame's link leads to where the frame is
            // (mitcad#6933).
            if let Some(tail) = feature.and_then(|key| outcomes.frame_tails.get(&key)) {
                changed |= self.lead_to(Some(&mut link), tail);
            } else if let Value::Object(fields) = &mut link {
                changed |= self.shorten_link(fields, outcomes);
            }
            let new: Vec<String> = if let Ok(old) = key.parse::<BodyUid>() {
                let through = self
                    .body_links
                    .get(&old)
                    .and_then(|path| self.seen(*path, &Picked::Body(old)))
                    .filter(|_| self.scope.ours(&old.feature));
                match (through, moves.bodies.get(&old)) {
                    (Some(_), Some(bodies)) if !bodies.is_empty() => {
                        bodies.iter().map(ToString::to_string).collect()
                    }
                    (Some(through), _) => outcomes
                        .bodies
                        .get(&(old, through))
                        .map(ToString::to_string)
                        .into_iter()
                        .collect(),
                    (None, _) => Vec::new(),
                }
            } else {
                feature
                    .and_then(|key| outcomes.features.get(&key))
                    .map(ToString::to_string)
                    .into_iter()
                    .collect()
            };
            if new.is_empty() {
                out.insert(key, link);
                continue;
            }
            for text in new {
                changed |= text != key;
                out.insert(text, link.clone());
            }
        }
        *map = out;
        changed
    }
}

/// Where an object's faces, edges and vertices landed while it is
/// re-pointed.
#[derive(Debug, Default)]
struct Landing {
    /// The body the object names (of the old component).
    body: Option<BodyUid>,
    /// The body its first face, edge or vertex landed on.
    first: Option<BodyUid>,
    /// It has a face, edge or vertex of the old component.
    elements: bool,
}

/// The bodies of a derive whose source was re-pointed to the replacement
/// (mitcad#2707): by the index of the derived body, the old component's
/// body it derived; `all`: every body of the derive.
#[derive(Debug, Default)]
pub(super) struct DerivedBodies {
    pub sources: BTreeMap<u32, BodyUid>,
    pub all: bool,
}

/// The derives whose bodies were re-pointed, by feature.
pub(super) type Derived = BTreeMap<FeatureUid, DerivedBodies>;

/// A face, edge or vertex of a re-pointed derived body named after faces
/// of the old component (`F20:inst1(F3:import(4))`) in a feature further
/// down: its slot, its text and the old faces inside it, each with the
/// old body it is on when the name tells.
#[derive(Debug, Clone)]
pub(super) struct DerivedName {
    pub slot: String,
    pub text: String,
    pub inner: Vec<(Option<BodyUid>, FaceName)>,
    /// The body its object names, if any.
    pub body: Option<BodyUid>,
}

/// The faces of a derive's body named after a face of the old component,
/// found and renamed in the definitions further down (mitcad#2707): the
/// derive names the faces of its copies after their source's
/// (`F20:inst1(F3:import(4))`), so once its source is the replacement's
/// body the names are the replacement's faces'.
pub(super) struct DerivedNames<'a> {
    pub derived: &'a Derived,
    /// The old component's own features.
    pub own: &'a BTreeSet<FeatureUid>,
}

impl DerivedNames<'_> {
    /// The old body an old face inside a derived face's name is on, when
    /// the derived body is known (`context`); None when the name does not
    /// tell; Err when that body is not one re-pointed.
    fn source(&self, outer: &FaceName, context: Option<BodyUid>) -> Result<Option<BodyUid>, ()> {
        let bodies = self.derived.get(&outer.feature).ok_or(())?;
        match context.filter(|b| b.feature == outer.feature) {
            Some(body) => bodies.sources.get(&body.index).copied().map(Some).ok_or(()),
            None if bodies.all && bodies.sources.len() == 1 => {
                Ok(bodies.sources.values().next().copied())
            }
            None if bodies.all => Ok(None),
            None => Err(()),
        }
    }

    /// Whether `outer` is a derived face named after `inner`, a face of the
    /// old component.
    fn is_derived(&self, outer: &FaceName, inner: &FaceName) -> bool {
        self.derived.contains_key(&outer.feature)
            && outer.role != "part"
            && outer.role != REPLACED_ROLE
            && self.own.contains(&inner.feature)
    }

    /// The names in `value` (a definition's JSON form) to rename.
    pub(super) fn find(&self, value: &Value) -> Vec<DerivedName> {
        let mut out = Vec::new();
        if let Value::Object(map) = value {
            let body = body_of_object(map);
            for (key, item) in map {
                if TEXT_FIELDS.contains(&key.as_str()) {
                    continue;
                }
                self.find_in(item, &slot_name(key, None), body, &mut out);
            }
        }
        out
    }

    fn find_in(
        &self,
        value: &Value,
        slot: &str,
        body: Option<BodyUid>,
        out: &mut Vec<DerivedName>,
    ) {
        match value {
            Value::String(text) => {
                let Some(name) = parse_name(text) else {
                    return;
                };
                let mut inner = Vec::new();
                let mut seen = |outer: &FaceName, old: &FaceName| -> Option<FaceName> {
                    if self.is_derived(outer, old)
                        && let Ok(source) = self.source(outer, body)
                    {
                        inner.push((source, old.clone()));
                    }
                    None
                };
                map_name(&name, &mut seen);
                if !inner.is_empty() {
                    out.push(DerivedName {
                        slot: slot.to_owned(),
                        text: text.clone(),
                        inner,
                        body,
                    });
                }
            }
            Value::Array(items) => {
                for item in items {
                    self.find_in(item, slot, body, out);
                }
            }
            Value::Object(map) => {
                let body = body_of_object(map).or(body);
                for (key, item) in map {
                    if !TEXT_FIELDS.contains(&key.as_str()) {
                        self.find_in(item, slot, body, out);
                    }
                }
            }
            _ => {}
        }
    }

    /// `text` with the old faces inside its derived faces' names renamed
    /// by `renamed`; None when nothing changes.
    pub(super) fn rename_text(
        &self,
        text: &str,
        body: Option<BodyUid>,
        renamed: &dyn Fn(&FaceName) -> Option<FaceName>,
    ) -> Option<String> {
        let name = parse_name(text)?;
        let mut rename = |outer: &FaceName, old: &FaceName| -> Option<FaceName> {
            (self.is_derived(outer, old) && self.source(outer, body).is_ok())
                .then(|| renamed(old))
                .flatten()
        };
        map_name(&name, &mut rename).map(|n| n.to_string())
    }

    /// Renames the names in `value` (see [`DerivedNames::rename_text`]);
    /// whether anything changed.
    pub(super) fn rename(
        &self,
        value: &mut Value,
        body: Option<BodyUid>,
        renamed: &dyn Fn(&FaceName) -> Option<FaceName>,
    ) -> bool {
        match value {
            Value::String(text) => match self.rename_text(text, body, renamed) {
                Some(new) if new != *text => {
                    *text = new;
                    true
                }
                _ => false,
            },
            Value::Array(items) => {
                let mut changed = false;
                for item in items {
                    changed |= self.rename(item, body, renamed);
                }
                changed
            }
            Value::Object(map) => {
                let body = body_of_object(map).or(body);
                let mut changed = false;
                for (key, item) in map.iter_mut() {
                    if !TEXT_FIELDS.contains(&key.as_str()) {
                        changed |= self.rename(item, body, renamed);
                    }
                }
                changed
            }
            _ => false,
        }
    }
}

/// The body an object names (`{"body": "F20.b0", …}`).
fn body_of_object(map: &Map<String, Value>) -> Option<BodyUid> {
    map.get("body")
        .and_then(Value::as_str)
        .and_then(|t| t.parse().ok())
}

/// A face, edge or vertex name (not a body's or feature's id).
pub(super) fn parse_name(text: &str) -> Option<TopoName> {
    if !text.starts_with(['F', 'E', 'V'])
        || text.parse::<BodyUid>().is_ok()
        || text.parse::<FeatureUid>().is_ok()
    {
        return None;
    }
    text.parse().ok()
}

/// The faces inside a face's name given by `f` (the face whose key it is,
/// and the face): `name` with each face `f` gives again, deep; None when
/// it gives none. A derived part's and a replaced face's keys name ids of
/// elsewhere and are left as they are.
type Rename<'a> = dyn FnMut(&FaceName, &FaceName) -> Option<FaceName> + 'a;

fn map_name(name: &TopoName, f: &mut Rename<'_>) -> Option<TopoName> {
    Some(match name {
        TopoName::Face(face) => TopoName::Face(map_face(face, f)?),
        TopoName::Edge(edge) => TopoName::Edge(map_edge(edge, f)?),
        TopoName::Vertex(vertex) => TopoName::Vertex(map_vertex(vertex, f)?),
    })
}

fn map_face(face: &FaceName, f: &mut Rename<'_>) -> Option<FaceName> {
    let key = match &face.key {
        Some(RoleKey::Face(_)) if face.role == "part" || face.role == REPLACED_ROLE => None,
        Some(RoleKey::Face(inner)) => match f(face, inner) {
            Some(new) => Some(RoleKey::Face(Box::new(new))),
            None => map_face(inner, f).map(|i| RoleKey::Face(Box::new(i))),
        },
        Some(RoleKey::Edge(edge)) => map_edge(edge, f).map(|e| RoleKey::Edge(Box::new(e))),
        Some(RoleKey::Vertex(vertex)) => {
            map_vertex(vertex, f).map(|v| RoleKey::Vertex(Box::new(v)))
        }
        _ => None,
    }?;
    Some(FaceName {
        key: Some(key),
        ..face.clone()
    })
}

fn map_edge(edge: &EdgeName, f: &mut Rename<'_>) -> Option<EdgeName> {
    let [a, b] = edge.faces();
    let (new_a, new_b) = (map_face(a, f), map_face(b, f));
    if new_a.is_none() && new_b.is_none() {
        return None;
    }
    let mapped = EdgeName::new(
        new_a.unwrap_or_else(|| a.clone()),
        new_b.unwrap_or_else(|| b.clone()),
    );
    Some(match edge.index {
        Some(k) => mapped.with_index(k),
        None => mapped,
    })
}

fn map_vertex(vertex: &VertexName, f: &mut Rename<'_>) -> Option<VertexName> {
    let mut changed = false;
    let faces: Vec<FaceName> = vertex
        .faces()
        .iter()
        .map(|face| match map_face(face, f) {
            Some(new) => {
                changed = true;
                new
            }
            None => face.clone(),
        })
        .collect();
    if !changed {
        return None;
    }
    let mapped = VertexName::new(faces)?;
    Some(match vertex.index {
        Some(k) => mapped.with_index(k),
        None => mapped,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_pick_without_a_counterpart_is_marked_in_the_form_its_field_takes() {
        // mitcad#6580: F4 and F7 of the component O1 places are not on its
        // replacement, whose body is F12's; O2 keeps the old component.
        let replaced = BTreeSet::from([OccurrenceUid(1)]);
        let own = BTreeSet::from([FeatureUid(4), FeatureUid(7)]);
        let (inside, tails) = (BTreeSet::new(), HashMap::new());
        let scope = Scope {
            replaced: &replaced,
            own: &own,
            inside: &inside,
            parts: &BTreeSet::new(),
            tails: &tails,
        };
        let marker = Marker {
            body: BodyUid::new(FeatureUid(12), 0),
            face: FaceName::new(FeatureUid(12), REPLACED_ROLE, None),
        };
        let outcomes = Outcomes {
            marked: own
                .iter()
                .map(|f| ((*f, Through::Replaced), marker.clone()))
                .collect(),
            ..Outcomes::default()
        };
        let places = Places {
            beside: &[
                ("axis", "axis_occurrence"),
                ("axis", "occurrence"),
                ("path", "path_occurrence"),
            ],
            paths: &["path"],
            ..Places::default()
        };
        let mut value = json!({
            "path": {"sketch": "F4", "curves": ["c1", "c2"], "reversed": true},
            "path_occurrence": "O1",
            "axis": {"mount": "F7:mount(slot)"},
            "axis_occurrence": "O1",
            "axis2": {"axis": "F7", "occurrence": "O2"},
        });
        let picks = Picks::new(&scope, places, &value);
        let mut slots: Vec<String> = picks
            .scan(&value)
            .picks
            .into_iter()
            .map(|p| p.slot)
            .collect();
        slots.sort();
        assert_eq!(slots, ["axis", "path"]);
        assert!(picks.apply(&mut value, &outcomes));
        assert_eq!(
            value,
            json!({
                "path": {"body": "F12.b0", "edges": ["E{F12:replaced|F12:replaced}"]},
                "path_occurrence": "O1",
                "axis": {"body": "F12.b0", "face": "F12:replaced"},
                "axis_occurrence": "O1",
                "axis2": {"axis": "F7", "occurrence": "O2"},
            })
        );
        let path = crate::features::PathRef::from_value(value["path"].take()).unwrap();
        assert!(path.is_replaced());
    }

    #[test]
    fn a_profile_without_a_counterpart_names_no_sketch_and_the_picks_beside_it_follow() {
        // mitcad#7075: F4 of the component O1 places is not on its
        // replacement, F5 is there as F15; O2 keeps the old component.
        let replaced = BTreeSet::from([OccurrenceUid(1)]);
        let own = BTreeSet::from([FeatureUid(4), FeatureUid(5)]);
        let (inside, tails) = (BTreeSet::new(), HashMap::new());
        let scope = Scope {
            replaced: &replaced,
            own: &own,
            inside: &inside,
            parts: &BTreeSet::new(),
            tails: &tails,
        };
        let marker = Marker {
            body: BodyUid::new(FeatureUid(12), 0),
            face: FaceName::new(FeatureUid(12), REPLACED_ROLE, None),
        };
        let outcomes = Outcomes {
            features: HashMap::from([((FeatureUid(5), Through::Replaced), FeatureUid(15))]),
            marked: HashMap::from([((FeatureUid(4), Through::Replaced), marker)]),
            ..Outcomes::default()
        };
        let places = Places {
            own: LINK,
            features: PATH_LINKS,
            ..Places::default()
        };
        let none = FeatureUid::MISSING.to_string();
        let apply = |mut value: Value| {
            Picks::new(&scope, places, &value).apply(&mut value, &outcomes);
            value
        };
        let profile = |sketch: &str, at: &str| json!({"sketch": sketch, "region": "r{c1}", "link": {"source": at}});
        // Both of a sketch without a counterpart; a panel's slot too.
        assert_eq!(
            apply(json!({"profiles": [profile("F4", "O1")],
                         "panel_slots": [{"profile": profile("F4", "O1"), "slot": 0}],
                         "curves": {"sketch": "F4", "curves": ["c3"], "chain": true}})),
            json!({"profiles": [{"sketch": none, "region": "r{c1}"}],
                   "panel_slots": [{"profile": {"sketch": none, "region": "r{c1}"}, "slot": 0}],
                   "curves": {"sketch": none, "curves": ["c3"], "chain": true}})
        );
        // Both to the sketch the replacement has, an axis there too.
        assert_eq!(
            apply(json!({"profiles": [profile("F5", "O1")],
                         "curves": {"sketch": "F5", "curves": ["c3"]},
                         "axis": {"sketch": "F5", "curve": "c4"}})),
            json!({"profiles": [profile("F15", "O1")],
                   "curves": {"sketch": "F15", "curves": ["c3"]},
                   "axis": {"sketch": "F15", "curve": "c4"}})
        );
        // Through an occurrence that keeps the component: as it was.
        let kept = json!({"profiles": [profile("F4", "O2")],
                          "curves": {"sketch": "F4", "curves": ["c3"]}});
        assert_eq!(apply(kept.clone()), kept);
        // Curves as a profile, seen through the link of a path.
        let link = json!({"F4": {"source": "O1"}});
        let portions = json!([{"curve": "c1", "at": [1.0, 2.0, 3.0]}]);
        let done = apply(json!({
            "datum_links": link,
            "profile_curves": [{"sketch": "F4", "curves": ["c1"], "portions": portions}],
            "sections": [
                {"type": "profile_curves", "entries": [{"sketch": "F4", "curves": ["c1"]}]},
                {"type": "curves", "sketch": "F4", "curves": ["c1"]},
                {"type": "feature_curve", "feature": "F4"}],
        }));
        assert_eq!(
            done["profile_curves"],
            json!([{"sketch": none, "curves": ["c1"], "portions": portions}])
        );
        assert_eq!(
            done["sections"],
            json!([
                {"type": "profile_curves", "entries": [{"sketch": none, "curves": ["c1"]}]},
                {"type": "curves", "sketch": none, "curves": ["c1"]},
                {"type": "feature_curve", "feature": none}])
        );
    }

    #[test]
    fn a_mount_frame_s_path_leads_to_the_occurrence_that_has_its_counterpart() {
        // mitcad#6933: O1 places the replacement of the component that F4
        // and F5 (mount frames) and F6 (a plane) are in, with F9 (a frame)
        // in the component of O3 inside it. F4's counterpart F14 is in the
        // component of the replacement's O7, F9's (F19) on the replacement
        // itself, F5's (F15) and F6's (F16) as well.
        let replaced = BTreeSet::from([OccurrenceUid(1)]);
        let own = BTreeSet::from([FeatureUid(4), FeatureUid(5), FeatureUid(6)]);
        let inside = BTreeSet::from([FeatureUid(9)]);
        let tails = HashMap::from([(vec![OccurrenceUid(3)], 0)]);
        let scope = Scope {
            replaced: &replaced,
            own: &own,
            inside: &inside,
            parts: &BTreeSet::new(),
            tails: &tails,
        };
        let within = Through::Inside(Some(0));
        let outcomes = Outcomes {
            features: HashMap::from([
                ((FeatureUid(4), Through::Replaced), FeatureUid(14)),
                ((FeatureUid(5), Through::Replaced), FeatureUid(15)),
                ((FeatureUid(6), Through::Replaced), FeatureUid(16)),
                ((FeatureUid(9), within), FeatureUid(19)),
            ]),
            frame_tails: HashMap::from([
                (
                    (FeatureUid(4), Through::Replaced),
                    vec![OccurrenceUid(7), OccurrenceUid(8)],
                ),
                ((FeatureUid(5), Through::Replaced), Vec::new()),
                ((FeatureUid(9), within), Vec::new()),
            ]),
            ..Outcomes::default()
        };
        let places = Places {
            own: LINK,
            beside: &[("plane", "plane_link"), ("axis", "axis_occurrence")],
            features: DATUM_LINKS,
            ..Places::default()
        };
        let link = |source: &str| json!({"source": source, "target": "O2"});
        let mut value = json!({
            "axis": "F9",
            "axis_occurrence": "O1/O3",
            "plane": "F4",
            "plane_link": link("O1"),
            "projections": [
                {"link": link("O1"), "source": "F4"},
                {"link": link("O1"), "source": "F6"},
                {"link": link("O1/O3"), "source": "F9"},
            ],
            "datum_links": {"F4": link("O1"), "F5": link("O1")},
            "through": ["F4", "F5"],
        });
        let picks = Picks::new(&scope, places, &value);
        assert!(picks.apply(&mut value, &outcomes));
        assert_eq!(
            value,
            json!({
                "axis": "F19",
                "axis_occurrence": "O1",
                "plane": "F14",
                "plane_link": link("O1/O7/O8"),
                "projections": [
                    {"link": link("O1/O7/O8"), "source": "F14"},
                    {"link": link("O1"), "source": "F16"},
                    {"link": link("O1"), "source": "F19"},
                ],
                "datum_links": {"F14": link("O1/O7/O8"), "F15": link("O1")},
                "through": ["F14", "F15"],
            })
        );
    }

    #[test]
    fn a_converted_sketch_s_plane_is_seen_through_its_kept_link() {
        // mitcad#7076: a planar sketch turned into a 3D sketch keeps the
        // link of its plane among its planar records. Every link such a
        // sketch can have is one its pick is seen through.
        let on = |source: u32| json!({"source": format!("O{source}"), "target": ""});
        let face =
            |source: u32| json!({"body": "F2.b0", "face": "F2:end(r{c1})", "link": on(source)});
        let def: FeatureDef = crate::test_support::def(json!({
            "type": "spatial_sketch",
            "support": {"face": "F3:end(r{c1})", "body": "F3.b0"},
            "points": [{"id": "p1", "at": [0, 0, 0]}, {"id": "p2", "at": [1, 0, 0]},
                       {"id": "p3", "at": [2, 0, 0]}],
            "curves": [{"id": "c4", "type": "reference",
                        "source": {"feature": "F4", "link": on(2)}}],
            "constraints": [
                {"id": "k5", "type": "attach", "point": "p1",
                 "source": {"datum": "F5", "link": on(1)}},
                {"id": "k6", "type": "on_face", "point": "p2", "source": face(3)},
                {"id": "k7", "type": "on_plane", "points": ["p3"], "plane": {"face": face(4)}}],
            "planar": {"plane_link": on(6),
                       "projections": [{"source": {"sketch": "F6", "curve": "c1"},
                                        "entities": ["p3"], "link": on(5)}]}}))
        .map_params(&mut |slot, _| Err::<crate::parameters::ParamId, _>(slot.to_owned()))
        .expect("no values");
        let places = places_of(&def).expect("its places");
        let (mut value, _) = crate::def_json::to_json(&def).expect("its JSON form");
        let own: BTreeSet<FeatureUid> = (2..=6).map(FeatureUid).collect();
        let (inside, tails) = (
            BTreeSet::new(),
            HashMap::from([(vec![OccurrenceUid(9)], 0)]),
        );
        let links = def.links();
        assert_eq!(links.len(), 6);
        for link in &links {
            let replaced = BTreeSet::from([link.link.source.0[0]]);
            let scope = Scope {
                replaced: &replaced,
                own: &own,
                inside: &inside,
                parts: &BTreeSet::new(),
                tails: &tails,
            };
            let found = Picks::new(&scope, places, &value).scan(&value).picks;
            assert_eq!(found.len(), 1, "{:?}: {found:?}", link.key);
            assert_eq!(found[0].through, Through::Replaced);
        }

        // Its plane goes to F13's face, the link with it; of a mount frame
        // the path leads to the occurrence that has its counterpart.
        let replaced = BTreeSet::from([OccurrenceUid(6)]);
        let scope = Scope {
            replaced: &replaced,
            own: &own,
            inside: &inside,
            parts: &BTreeSet::new(),
            tails: &tails,
        };
        let (old, new) = (
            BodyUid::new(FeatureUid(3), 0),
            BodyUid::new(FeatureUid(13), 0),
        );
        let outcomes = Outcomes {
            features: HashMap::from([((FeatureUid(5), Through::Replaced), FeatureUid(15))]),
            frame_tails: HashMap::from([(
                (FeatureUid(5), Through::Replaced),
                vec![OccurrenceUid(7), OccurrenceUid(8)],
            )]),
            elements: HashMap::from([(
                (Some(old), "F3:end(r{c1})".to_owned(), Through::Replaced),
                Landed {
                    body: new,
                    text: "F13:end(r{c1})".to_owned(),
                    matched: Some(ReplaceMatch::Name),
                },
            )]),
            ..Outcomes::default()
        };
        let kept = value["curves"].clone();
        assert!(Picks::new(&scope, places, &value).apply(&mut value, &outcomes));
        assert_eq!(
            value["support"],
            json!({"face": "F13:end(r{c1})", "body": "F13.b0"})
        );
        assert_eq!(value["planar"]["plane_link"]["source"], "O6");
        assert_eq!(value["curves"], kept);
        value["support"] = json!("F5");
        assert!(Picks::new(&scope, places, &value).apply(&mut value, &outcomes));
        assert_eq!(value["support"], "F15");
        assert_eq!(value["planar"]["plane_link"]["source"], "O6/O7/O8");
    }

    #[test]
    fn an_origin_s_link_goes_with_the_component_inside_or_to_its_marker() {
        // mitcad#7081: O1 places the replacement. Its O7 is paired with O3
        // inside the old one; O4 there has no counterpart. O2 keeps the old
        // component, and the origin of O1 itself is the occurrence's own.
        let replaced = BTreeSet::from([OccurrenceUid(1)]);
        let none = BTreeSet::new();
        let tails = HashMap::from([(vec![OccurrenceUid(3)], 0), (vec![OccurrenceUid(4)], 1)]);
        let scope = Scope {
            replaced: &replaced,
            own: &none,
            inside: &none,
            parts: &none,
            tails: &tails,
        };
        let outcomes = Outcomes {
            origins: HashMap::from([(Through::Inside(Some(0)), vec![OccurrenceUid(7)])]),
            origin_marker: Some(Marker {
                body: BodyUid::new(FeatureUid(12), 0),
                face: FaceName::new(FeatureUid(12), REPLACED_ROLE, None),
            }),
            ..Outcomes::default()
        };
        let places = Places {
            bodies: LINKS,
            origins: ORIGIN_LINKS,
            ..Places::default()
        };
        let link = |source: &str| json!({"source": source, "target": "O9"});
        let mut value = json!({
            "definition": {"type": "angle", "line": "y", "plane": "xy",
                           "others": ["yz", "xz", "x"]},
            "origin_links": {"xy": link("O1/O3"), "y": link("O1/O4"), "yz": link("O1"),
                             "xz": link("O2/O3")},
        });
        let picks = Picks::new(&scope, places, &value);
        let mut found: Vec<(OriginDatum, Through)> = picks
            .scan(&value)
            .picks
            .into_iter()
            .map(|p| {
                let Picked::Origin(origin) = p.picked else {
                    panic!("an origin: {p:?}");
                };
                assert_eq!(
                    (p.slot.as_str(), p.text.as_str()),
                    ("definition", origin.id())
                );
                (origin, p.through)
            })
            .collect();
        found.sort();
        assert_eq!(
            found,
            [
                (OriginDatum::Xy, Through::Inside(Some(0))),
                (OriginDatum::Y, Through::Inside(Some(1))),
            ]
        );
        assert!(picks.apply(&mut value, &outcomes));
        assert_eq!(
            value,
            json!({
                "definition": {"type": "angle",
                               "line": {"body": "F12.b0",
                                        "edge": "E{F12:replaced|F12:replaced}"},
                               "plane": "xy", "others": ["yz", "xz", "x"]},
                "origin_links": {"xy": link("O1/O7"), "yz": link("O1"), "xz": link("O2/O3")},
                "links": {"F12.b0": link("O1")},
            })
        );
    }

    #[test]
    fn an_origin_s_path_goes_with_the_component_inside_or_it_is_marked() {
        // mitcad#7089: O1 places the replacement. Its O7 is paired with O3
        // inside the old one; O4 there has no counterpart. O2 keeps the old
        // component.
        let replaced = BTreeSet::from([OccurrenceUid(1)]);
        let none = BTreeSet::new();
        let tails = HashMap::from([(vec![OccurrenceUid(3)], 0), (vec![OccurrenceUid(4)], 1)]);
        let scope = Scope {
            replaced: &replaced,
            own: &none,
            inside: &none,
            parts: &none,
            tails: &tails,
        };
        let outcomes = Outcomes {
            origins: HashMap::from([(Through::Inside(Some(0)), vec![OccurrenceUid(7)])]),
            origin_marker: Some(Marker {
                body: BodyUid::new(FeatureUid(12), 0),
                face: FaceName::new(FeatureUid(12), REPLACED_ROLE, None),
            }),
            ..Outcomes::default()
        };
        let link = |source: &str| json!({"source": source, "target": ""});
        let face = json!({"body": "F12.b0", "face": "F12:replaced"});
        let edge = json!({"body": "F12.b0", "edge": "E{F12:replaced|F12:replaced}"});
        let sketch = |plane: Value, at: &str, source: Value, from: &str| {
            let mut projection = json!({"source": source, "entities": ["p1"], "link": link(from)});
            if projection["source"].is_string() {
                projection["body"] = json!("F12.b0");
            }
            json!({"type": "sketch", "plane": plane, "plane_link": link(at),
                   "entities": [{"id": "p1", "type": "point", "at": [0, 0], "reference": true}],
                   "projections": [projection]})
        };
        let points = |first: Value, at: &str| {
            json!({"type": "pattern_at_points", "objects": {"type": "bodies", "bodies": ["F20.b0"]},
                   "targets": [{"point": "origin", "occurrence": "O1/O3"},
                               {"point": first, "occurrence": at},
                               {"point": "origin", "occurrence": "O1"},
                               {"point": "origin", "occurrence": "O2/O4"}]})
        };
        let frames = |from: Value, at: &str| {
            json!({"type": "move", "bodies": ["F20.b0"],
                   "transform": {"type": "frame_to_frame",
                        "from": {"coordinate_system": from, "coordinate_system_occurrence": at},
                        "to": {"origin": "origin", "origin_occurrence": "O1/O3",
                               "z_axis": "x"}}})
        };
        let turned = |axis: Value, at: &str| {
            json!({"type": "move", "bodies": ["F20.b0"],
                   "transform": {"type": "rotate", "axis": axis, "axis_occurrence": at,
                                 "angle": "30 deg"}})
        };
        let pivoted = |point: &str, at: &str| {
            json!({"type": "move", "bodies": ["F20.b0"],
                   "transform": {"type": "free_values", "x": 1, "y": 0, "z": 0, "x_angle": 0,
                                 "y_angle": 0, "z_angle": 0, "pivot_kind": "point",
                                 "pivot_point": point, "pivot_point_occurrence": at}})
        };
        // The box is square to its own component's plane, whatever it holds.
        let envelope = json!({"type": "envelope", "occurrence": "O1/O4", "shape": "box",
                              "orientation": "xz"});
        // The points it holds are the source's (mitcad#7911).
        let holding = |point: Value, at: &str| {
            json!({"type": "envelope", "occurrence": at, "shape": "box", "orientation": "xz",
                   "geometry": [point]})
        };
        let datum = |name: &str| json!({"datum": name});
        let cases: [(Value, &[&str], Value); 10] = [
            (
                sketch(json!("xy"), "O1/O3", datum("y"), "O1/O4"),
                &["plane", "projections 1"],
                sketch(json!("xy"), "O1/O7", json!("F12:replaced"), "O1"),
            ),
            (
                sketch(json!("xz"), "O1/O4", datum("origin"), "O1/O3"),
                &["plane", "projections 1"],
                sketch(face.clone(), "O1", datum("origin"), "O1/O7"),
            ),
            // The replaced component's own and that of one that stays.
            (
                sketch(json!("xy"), "O1", datum("y"), "O2/O3"),
                &[],
                sketch(json!("xy"), "O1", datum("y"), "O2/O3"),
            ),
            (
                points(json!("origin"), "O1/O4"),
                &["targets 1", "targets 2"],
                {
                    let mut after = points(edge.clone(), "O1");
                    after["targets"][0]["occurrence"] = json!("O1/O7");
                    after
                },
            ),
            (frames(json!("xy"), "O1/O4"), &["transform", "transform"], {
                let mut after = frames(face, "O1");
                after["transform"]["to"]["origin_occurrence"] = json!("O1/O7");
                after
            }),
            (
                holding(json!("origin"), "O1/O3"),
                &["geometry 1"],
                holding(json!("origin"), "O1/O7"),
            ),
            (
                holding(json!("origin"), "O1/O4"),
                &["geometry 1"],
                holding(edge.clone(), "O1"),
            ),
            (
                turned(json!("z"), "O1/O4"),
                &["transform"],
                turned(edge, "O1"),
            ),
            (
                pivoted("origin", "O1/O3"),
                &["transform"],
                pivoted("origin", "O1/O7"),
            ),
            (envelope.clone(), &[], envelope),
        ];
        let numbered = |value: &Value| -> FeatureDef {
            let id = crate::parameters::ParamId::from_raw(1);
            crate::test_support::def(value.clone())
                .map_params(&mut |_, _| Ok::<_, ()>(id))
                .expect("its values")
        };
        let written = |def: &FeatureDef| crate::def_json::to_json(def).unwrap().0;
        for (before, slots, after) in cases {
            let def = numbered(&before);
            let places = places_of(&def).expect("its places");
            let mut value = written(&def);
            let picks = Picks::new(&scope, places, &value);
            let found: Vec<String> = picks
                .scan(&value)
                .picks
                .into_iter()
                .map(|p| {
                    assert!(matches!(p.picked, Picked::Origin(_)), "{before}: {p:?}");
                    p.slot
                })
                .collect();
            assert_eq!(found, slots, "{before}");
            // Without a pick the definition is not touched at all.
            if !slots.is_empty() {
                assert!(picks.apply(&mut value, &outcomes), "{before}");
            }
            assert_eq!(value, written(&numbered(&after)));
        }
    }

    #[test]
    fn a_derived_part_s_frames_go_each_to_its_own_place_with_the_part_s_link() {
        // mitcad#6937: O1 places the replacement of the component of F7, a
        // derived part. Its end_a is on the replacement's derived part F13,
        // its end_b a joint origin (F14) in the component of O7/O8 inside
        // the replacement; side and bore are marked on the body of F12. O2
        // keeps the old component.
        let replaced = BTreeSet::from([OccurrenceUid(1)]);
        let own = BTreeSet::from([FeatureUid(7)]);
        let (inside, tails) = (BTreeSet::new(), HashMap::new());
        let scope = Scope {
            replaced: &replaced,
            own: &own,
            inside: &inside,
            parts: &own,
            tails: &tails,
        };
        let marker = Marker {
            body: BodyUid::new(FeatureUid(12), 0),
            face: FaceName::new(FeatureUid(12), REPLACED_ROLE, None),
        };
        let within = vec![OccurrenceUid(7), OccurrenceUid(8)];
        let on_part = GeomRef::Mount {
            feature: FeatureUid(13),
            name: "end_a".to_owned(),
        };
        let outcomes = Outcomes {
            frames: [
                ("end_a", on_part, Some(Vec::new())),
                ("end_b", GeomRef::Datum(FeatureUid(14)), Some(within)),
                ("side", marker.clone().geometry(), None),
                ("bore", marker.geometry(), None),
            ]
            .into_iter()
            .map(|(name, to, tail)| {
                let key = (FeatureUid(7), name.to_owned(), Through::Replaced);
                (key, FrameTo { to, tail })
            })
            .collect(),
            ..Outcomes::default()
        };
        let places = Places {
            beside: &[("plane", "plane_occurrence"), ("axis", "axis_occurrence")],
            bodies: LINKS,
            features: DATUM_LINKS,
            ..Places::default()
        };
        let link = |source: &str| json!({"source": source, "target": "O2"});
        let mount = |name: &str| json!({"mount": format!("F7:mount({name})")});
        let mut value = json!({
            "definition": {"plane1": mount("end_a"), "plane2": mount("end_b"),
                           "others": [mount("side"), mount("bore")]},
            "datum_links": {"F7": link("O1")},
            "plane": mount("end_b"),
            "plane_occurrence": "O1",
            "axis": mount("bore"),
            "axis_occurrence": "O2",
        });
        let picks = Picks::new(&scope, places, &value);
        let mut found: Vec<(String, String)> = picks
            .scan(&value)
            .picks
            .into_iter()
            .map(|p| {
                let Picked::Frame { part, name } = p.picked else {
                    panic!("a frame: {p:?}");
                };
                assert_eq!((part, p.through), (FeatureUid(7), Through::Replaced));
                (p.slot, name)
            })
            .collect();
        found.sort();
        let expected = [
            ("definition", "bore"),
            ("definition", "end_a"),
            ("definition", "end_b"),
            ("definition", "side"),
            ("plane", "end_b"),
        ];
        assert_eq!(found, expected.map(|(s, n)| (s.to_owned(), n.to_owned())));
        assert!(picks.apply(&mut value, &outcomes));
        assert_eq!(
            value,
            json!({
                "definition": {
                    "plane1": {"mount": "F13:mount(end_a)"},
                    "plane2": "F14",
                    "others": [
                        {"body": "F12.b0", "face": "F12:replaced"},
                        {"body": "F12.b0", "face": "F12:replaced"},
                    ],
                },
                "datum_links": {"F13": link("O1"), "F14": link("O1/O7/O8")},
                "links": {"F12.b0": link("O1")},
                "plane": "F14",
                "plane_occurrence": "O1/O7/O8",
                "axis": mount("bore"),
                "axis_occurrence": "O2",
            })
        );
    }

    #[test]
    fn a_derived_face_is_renamed_after_its_source_deep() {
        // mitcad#2707: F20 derives F3's body; a fillet (F25) on it names
        // its edge's faces after F3's.
        let derived = Derived::from([(
            FeatureUid(20),
            DerivedBodies {
                sources: BTreeMap::from([(0, BodyUid::new(FeatureUid(3), 0))]),
                all: true,
            },
        )]);
        let own = BTreeSet::from([FeatureUid(3)]);
        let names = DerivedNames {
            derived: &derived,
            own: &own,
        };
        let renamed = |old: &FaceName| -> Option<FaceName> {
            let mut new = old.clone();
            new.feature = FeatureUid(30);
            Some(new)
        };
        let text = "F25:fillet(E{F20:inst1(F3:import(1))|F20:inst1(F3:import(2))})";
        assert_eq!(
            names.rename_text(text, None, &renamed).as_deref(),
            Some("F25:fillet(E{F20:inst1(F30:import(1))|F20:inst1(F30:import(2))})")
        );
        // A derived part's names are its source's ids: left alone.
        assert_eq!(
            names.rename_text("F20:part(F3:import(1))", None, &renamed),
            None
        );
        // Another derive's or the old component's own faces: not derived.
        assert_eq!(
            names.rename_text("F21:inst1(F3:import(1))", None, &renamed),
            None
        );
        assert_eq!(names.rename_text("F3:import(1)", None, &renamed), None);
        // On a derived body of the derive whose source was not re-pointed.
        assert_eq!(
            names.rename_text(
                "F20:inst1(F3:import(1))",
                Some(BodyUid::new(FeatureUid(20), 1)),
                &renamed
            ),
            None
        );
        let mut value = json!({"edges": [text], "body": "F20.b0"});
        let found = names.find(&value);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].inner.len(), 2);
        assert!(names.rename(&mut value, None, &renamed));
        assert_eq!(
            value["edges"][0],
            "F25:fillet(E{F20:inst1(F30:import(1))|F20:inst1(F30:import(2))})"
        );
    }

    #[test]
    fn a_pattern_followed_goes_to_its_counterpart_with_the_picks_beside_it() {
        // mitcad#6583: O1 places the replacement of the component that F4
        // (an axis) and F7 (a hole pattern) are in, O2 still the old one;
        // the component of O3 inside O1, with F9 (a hole pattern), is
        // paired with that of the replacement's O5.
        let replaced = BTreeSet::from([OccurrenceUid(1)]);
        let own = BTreeSet::from([FeatureUid(4), FeatureUid(7)]);
        let inside = BTreeSet::from([FeatureUid(9)]);
        let tails = HashMap::from([(vec![OccurrenceUid(3)], 0)]);
        let scope = Scope {
            replaced: &replaced,
            own: &own,
            inside: &inside,
            parts: &BTreeSet::new(),
            tails: &tails,
        };
        let places = Places {
            follow: true,
            beside: &[("axis", "axis_occurrence"), ("axis", "occurrence")],
            ..Places::default()
        };
        let outcomes = Outcomes {
            features: HashMap::from([
                ((FeatureUid(4), Through::Replaced), FeatureUid(14)),
                ((FeatureUid(7), Through::Replaced), FeatureUid(17)),
                ((FeatureUid(9), Through::Inside(Some(0))), FeatureUid(19)),
            ]),
            tails: HashMap::from([(vec![OccurrenceUid(3)], vec![OccurrenceUid(5)])]),
            ..Outcomes::default()
        };
        let pattern = |axis: &str, feature: &str, occurrence: &str| {
            json!({
                "axis": axis,
                "axis_occurrence": "O1",
                "follow": {"feature": feature, "occurrence": occurrence},
            })
        };
        let cases: [(Value, &[&str], Value); 3] = [
            // The axis, unused, and the pattern followed together.
            (
                pattern("F4", "F7", "O1"),
                &["axis", "follow"],
                pattern("F14", "F17", "O1"),
            ),
            (
                pattern("z", "F9", "O1/O3"),
                &["follow"],
                pattern("z", "F19", "O1/O5"),
            ),
            // The pattern through the occurrence that keeps the old one.
            (
                pattern("F4", "F7", "O2"),
                &["axis"],
                pattern("F14", "F7", "O2"),
            ),
        ];
        for (before, slots, after) in cases {
            let picks = Picks::new(&scope, places, &before);
            let mut found: Vec<String> = picks
                .scan(&before)
                .picks
                .into_iter()
                .map(|p| p.slot)
                .collect();
            found.sort();
            assert_eq!(found, slots, "{before}");
            let mut value = before.clone();
            assert!(picks.apply(&mut value, &outcomes), "{before}");
            assert_eq!(value, after);
        }
        // Without a counterpart.
        let mut value = pattern("z", "F7", "O1");
        let picks = Picks::new(&scope, places, &value);
        assert!(picks.apply(&mut value, &Outcomes::default()));
        assert_eq!(value, pattern("z", &FeatureUid::MISSING.to_string(), "O1"));
    }
}
