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
//!   `from` and `from_occurrence`);
//! - the link its body or feature has in a map of links (`links`,
//!   `tool_links`, `object_links`, `body_links`, `datum_links`);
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
//! replaced occurrence and it is marked on the replacement.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde_json::{Map, Value};

use super::{Element, ReplaceMatch};
use crate::features::FeatureDef;
use crate::ids::{BodyUid, FeatureUid, OccurrenceUid};
use crate::topo::{EdgeName, FaceName, REPLACED_ROLE, RoleKey, TopoName, VertexName};

/// Where a feature type keeps the links and occurrence paths through which
/// it reads geometry of another component (mitcad#2707).
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Places {
    /// Fields that are the link or path of the object they are in: all the
    /// object's picks are seen through it.
    pub own: &'static [&'static str],
    /// Fields that are the link or path of another field of their object:
    /// (`plane`, `plane_link`).
    pub beside: &'static [(&'static str, &'static str)],
    /// Maps of links by body.
    pub bodies: &'static [&'static str],
    /// Maps of links by feature, each with the map by body that the link
    /// of a pick marked on the replacement's body moves to.
    pub features: &'static [(&'static str, &'static str)],
    /// Its `source` objects are projections' (a sketch's): one marked
    /// becomes the marker face's name, its body beside it, as a projection
    /// of a face is written.
    pub projections: bool,
}

impl Places {
    /// A field that is a link or a path.
    fn is_path(&self, key: &str) -> bool {
        self.own.contains(&key) || self.beside.iter().any(|(_, path)| *path == key)
    }

    fn is_map(&self, key: &str) -> bool {
        self.bodies.contains(&key) || self.features.iter().any(|(map, _)| *map == key)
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

const LINKS: &[&str] = &["links"];
const DATUM_LINKS: &[(&str, &str)] = &[("datum_links", "links")];
/// A Pipe's or a Loft's links of the curves of other components its paths
/// run along (mitcad#5438): by feature, with no map by body, so a marked
/// pick's link stays where it is.
const PATH_LINKS: &[(&str, &str)] = &[("datum_links", "")];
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
        // Each source's own link (mitcad#1543).
        D::SpatialSketch(_) => Links::At(Places {
            own: LINK,
            ..Places::default()
        }),
        // A weld's parts in other components (mitcad#2644) and a Blend
        // Curve's edges (mitcad#3118) too.
        // A primitive on another component's face (mitcad#4306).
        D::Derive(_)
        | D::IsoparametricCurve(_)
        | D::Weld(_)
        | D::BlendCurve(_)
        | D::Box(_)
        | D::Cylinder(_)
        | D::Sphere(_)
        | D::Torus(_)
        | D::Cone(_)
        | D::Tube(_) => Links::At(Places {
            bodies: LINKS,
            ..Places::default()
        }),
        D::ConstructionPlane(_) | D::ConstructionAxis(_) | D::ConstructionPoint(_) => {
            Links::At(Places {
                bodies: LINKS,
                features: DATUM_LINKS,
                ..Places::default()
            })
        }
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
        | D::SheetFace(_)
        | D::SheetCut(_)
        | D::SheetPerforate(_) => Links::At(Places {
            own: LINK,
            ..Places::default()
        }),
        // A cut scope's places; a pattern's points; the whole definition's
        // path (an edge frame's, an envelope's source).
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
                ("coordinate_system", "coordinate_system_occurrence"),
                ("origin", "origin_occurrence"),
                ("z_axis", "z_axis_occurrence"),
                ("x_axis", "x_axis_occurrence"),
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
        | D::RectangularPattern(_)
        | D::CircularPattern(_)
        | D::PathPattern(_)
        | D::Mirror(_)
        | D::Align(_)
        | D::Scale(_)
        | D::Coil(_)
        | D::Rib(_)
        | D::Web(_)
        | D::ComponentFromBodies(_)
        | D::CapturePosition(_)
        | D::JointOrigin(_)
        | D::RigidGroup(_)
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
        | D::ShaftSpline(_)
        | D::Midsurface(_)
        | D::TablePattern(_)
        | D::SplitForBed(_)
        | D::KerfCuts(_)
        | D::SheetContourRoll(_)
        | D::SheetExtend(_)
        | D::SheetPunch(_)
        | D::SheetContourFlange(_)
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
        // Flatten's body, faces, edges and seam are its component's
        // (mitcad#6260).
        D::Flatten(_) => Links::None,
        // Infill Zones' body is its component's (mitcad#6068).
        D::InfillZones(_) => Links::None,
        // A Bend Board's Kerf Cuts are its component's.
        D::BendBoard(_) => Links::None,
        // A Flatten Board's body is its component's.
        D::FlattenBoard(_) => Links::None,
        // A Bend Again's body and Flatten Board are its component's.
        D::BendAgain(_) => Links::None,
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
/// an unmatched face does ([`FaceName::replaced`]).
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
}

/// Fields that are texts, not references (as `save_component`'s).
const TEXTS: [&str; 4] = ["name", "text", "font", "brep"];

/// The fields of an object that names a sketch's geometry or a feature's
/// curve (`{"sketch": "F4", "curve": "c2"}`, `{"feature": "F5"}`), besides
/// its own link.
const FEATURE_OBJECT: [&str; 6] = ["sketch", "curve", "curves", "point", "feature", "at"];

fn path_of(text: &str) -> Option<Vec<OccurrenceUid>> {
    if text.trim().is_empty() {
        return Some(Vec::new());
    }
    text.split('/')
        .map(|part| part.trim().parse::<OccurrenceUid>().ok())
        .collect()
}

/// A link (`{"source": "O1/O4", "target": "O2"}`).
fn is_link(map: &Map<String, Value>) -> bool {
    !map.is_empty()
        && map.iter().all(|(key, value)| {
            (key == "source" || key == "target") && value.as_str().and_then(path_of).is_some()
        })
}

fn link_source(value: &Value) -> Option<Vec<OccurrenceUid>> {
    let map = value.as_object().filter(|m| is_link(m))?;
    Some(
        map.get("source")
            .and_then(Value::as_str)
            .and_then(path_of)
            .unwrap_or_default(),
    )
}

/// A link's source or an occurrence path.
fn path_value(value: &Value) -> Option<Vec<OccurrenceUid>> {
    match value {
        Value::String(text) => path_of(text),
        other => link_source(other),
    }
}

/// A top-level field's name for people: `plane`, `projections 2`.
fn slot_name(key: &str, item: Option<usize>) -> String {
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

/// Bodies a body became in one definition.
type Moves = BTreeMap<BodyUid, BTreeSet<BodyUid>>;

/// One definition's picks, read and re-pointed.
pub(super) struct Picks<'a> {
    scope: &'a Scope<'a>,
    places: Places,
    /// The paths of the maps of links by body.
    body_links: BTreeMap<BodyUid, Path>,
    /// The paths of the maps of links by feature.
    feature_links: BTreeMap<FeatureUid, Path>,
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
        };
        picks.read_maps(value);
        picks
    }

    fn path(&self, path: &[OccurrenceUid]) -> Path {
        match path.iter().position(|o| self.scope.replaced.contains(o)) {
            Some(at) if at + 1 == path.len() => Path::Replaced,
            Some(at) => Path::Inside(self.scope.tails.get(&path[at + 1..]).copied()),
            None => Path::Other,
        }
    }

    /// The maps of links by body and by feature of `value`.
    fn read_maps(&mut self, value: &Value) {
        match value {
            Value::Object(map) => {
                for (key, item) in map {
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

    /// The path of an object: its own link or path.
    fn own_path(&self, map: &Map<String, Value>) -> Option<Path> {
        self.places
            .own
            .iter()
            .find_map(|key| map.get(*key).and_then(path_value))
            .map(|p| self.path(&p))
    }

    /// The path of a field: the link or path beside it.
    fn beside(&self, map: &Map<String, Value>, key: &str) -> Option<Path> {
        self.places
            .beside
            .iter()
            .filter(|(field, _)| *field == key)
            .find_map(|(_, path)| map.get(*path).and_then(path_value))
            .map(|p| self.path(&p))
    }

    fn skipped(&self, key: &str) -> bool {
        TEXTS.contains(&key) || self.places.is_path(key) || self.places.is_map(key)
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
        let name = text.parse::<TopoName>().ok()?;
        let element = match name {
            // A mount frame names its feature, not a face.
            TopoName::Face(face) if face.role == "mount" => {
                return ours(&face.feature).then_some(Picked::Feature(face.feature));
            }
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
            Picked::Feature(uid) => inside(uid),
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
    /// its body's or feature's link; None: through an occurrence that keeps
    /// the component, or none (the feature's own component).
    fn through(
        &self,
        path: Option<Path>,
        picked: &Picked,
        body: Option<BodyUid>,
    ) -> Option<Through> {
        let keyed = match picked {
            Picked::Body(b) => self.body_links.get(b),
            Picked::Element { .. } => body.and_then(|b| self.body_links.get(&b)),
            Picked::Feature(uid) => self.feature_links.get(uid),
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
            let path = self.beside(map, key).or(path);
            match item {
                Value::String(text) => {
                    elements |= self.scan_text(text, path, &slot_of(slot, key, None), body, found);
                }
                Value::Array(items) => {
                    for (i, item) in items.iter().enumerate() {
                        let slot = slot_of(slot, key, Some(i));
                        match item {
                            Value::String(text) => {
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
        let mut moves = Moves::new();
        let mut changed = false;
        if let Value::Object(map) = value {
            changed |= self.apply_object(map, None, outcomes, &mut moves);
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
        match value {
            Value::String(text) => {
                let mut at = Landing::default();
                self.apply_text(text, path, &mut at, outcomes, moves)
            }
            Value::Array(items) => {
                let mut changed = false;
                for item in items {
                    if let Some((marker, kept)) = self.marker_of(item, path, outcomes) {
                        *item = marker.reference(kept);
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
                if (map.contains_key("sketch") || map.contains_key("feature"))
                    && map.keys().all(|k| {
                        FEATURE_OBJECT.contains(&k.as_str())
                            || self.places.own.contains(&k.as_str())
                    }) =>
            {
                let text = map
                    .get("sketch")
                    .or_else(|| map.get("feature"))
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
        let Some(Picked::Feature(uid)) = self.classify(text) else {
            return None;
        };
        let through = self.through(path, &Picked::Feature(uid), None)?;
        if outcomes.features.contains_key(&(uid, through)) {
            return None;
        }
        outcomes
            .marked
            .get(&(uid, through))
            .map(|marker| (marker.clone(), kept))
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
                moves.entry(*old).or_default().insert(*new);
                new.to_string()
            }
            Picked::Feature(old) => {
                let Some(new) = outcomes.features.get(&(*old, through)) else {
                    return false;
                };
                format!("{new}{}", &text[old.to_string().len()..])
            }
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
        let path = self.own_path(map).or(path);
        let mut at = Landing {
            body: self.object_body(map),
            ..Landing::default()
        };
        let mut changed = false;
        // A projection of a sketch's geometry without a counterpart: a
        // projection of the marker face, on its body.
        let mut marked_body: Option<BodyUid> = None;
        let keys: Vec<String> = map.keys().cloned().collect();
        for key in keys {
            if self.skipped(&key) || key == "body" {
                continue;
            }
            let path = self.beside(map, &key).or(path);
            let Some(item) = map.get_mut(&key) else {
                continue;
            };
            if let Some((marker, kept)) = self.marker_of(item, path, outcomes) {
                if key == "source" && self.places.projections && item.is_object() {
                    *item = Value::String(marker.face.to_string());
                    marked_body = Some(marker.body);
                } else {
                    *item = marker.reference(kept);
                }
                changed = true;
                continue;
            }
            match item {
                Value::String(text) => {
                    changed |= self.apply_text(text, path, &mut at, outcomes, moves);
                }
                Value::Array(items) => {
                    for item in items {
                        if let Some((marker, kept)) = self.marker_of(item, path, outcomes) {
                            *item = marker.reference(kept);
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
        }
        if let Some(old) = at.body
            && let Some(Value::String(text)) = map.get_mut("body")
        {
            if at.elements {
                // The body its faces, edges or vertices landed on.
                if let Some(new) = at.first
                    && new != old
                {
                    moves.entry(old).or_default().insert(new);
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
                let mut changed = self.move_marked(map, outcomes);
                for (key, item) in map.iter_mut() {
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
    /// a face of that body, read through the same link.
    fn move_marked(&self, map: &mut Map<String, Value>, outcomes: &Outcomes) -> bool {
        let mut changed = false;
        for (by_feature, by_body) in self.places.features {
            // No map by body (a path's links, mitcad#5438).
            if by_body.is_empty() {
                continue;
            }
            let mut moved: Vec<(BodyUid, Value)> = Vec::new();
            if let Some(Value::Object(links)) = map.get_mut(*by_feature) {
                let keys: Vec<String> = links.keys().cloned().collect();
                for key in keys {
                    let Ok(uid) = key.parse::<FeatureUid>() else {
                        continue;
                    };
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
        let tail = outcomes
            .tails
            .get(&path[at + 1..])
            .map_or(&[][..], Vec::as_slice);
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
            if let Value::Object(fields) = &mut link {
                changed |= self.shorten_link(fields, outcomes);
            }
            let new: Vec<String> = if let Ok(old) = key.parse::<BodyUid>() {
                let through = self
                    .body_links
                    .get(&old)
                    .and_then(|path| self.seen(*path, &Picked::Body(old)))
                    .filter(|_| self.scope.ours(&old.feature));
                match (through, moves.get(&old)) {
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
            } else if let Ok(old) = key.parse::<FeatureUid>() {
                self.feature_links
                    .get(&old)
                    .and_then(|path| self.seen(*path, &Picked::Feature(old)))
                    .filter(|_| self.scope.ours(&old))
                    .and_then(|through| outcomes.features.get(&(old, through)))
                    .map(ToString::to_string)
                    .into_iter()
                    .collect()
            } else {
                Vec::new()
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
                if TEXTS.contains(&key.as_str()) {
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
                    if !TEXTS.contains(&key.as_str()) {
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
                    if !TEXTS.contains(&key.as_str()) {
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
fn parse_name(text: &str) -> Option<TopoName> {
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
    fn links_and_paths_are_read_from_their_json() {
        assert!(is_link(
            json!({"source": "O1/O4", "target": "O2"})
                .as_object()
                .unwrap()
        ));
        assert!(is_link(json!({"source": "O1"}).as_object().unwrap()));
        assert!(!is_link(
            json!({"source": "F3:import(4)", "body": "F3.b0"})
                .as_object()
                .unwrap()
        ));
        assert_eq!(
            path_value(&json!({"source": "O1/O4", "target": "O2"})),
            Some(vec![OccurrenceUid(1), OccurrenceUid(4)])
        );
        assert_eq!(
            path_of("O1/O4"),
            Some(vec![OccurrenceUid(1), OccurrenceUid(4)])
        );
        assert_eq!(path_of(""), Some(Vec::new()));
        assert_eq!(path_of("F3"), None);
        assert_eq!(slot_name("projections", Some(0)), "projections 1");
        assert_eq!(slot_name("tool_links", None), "tool links");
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
}
