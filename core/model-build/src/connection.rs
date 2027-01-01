// SPDX-License-Identifier: MIT
//! Ways of joining two profiles as real library parts (mitcad#7472;
//! `reference/build.md`, "Connections"; `docs/libraries.md`,
//! "Connections"): a profile's end on another's slot, held by a screw in
//! the end's core, alone or through a connector, or by a quick connector,
//! with every hole both profiles need.
//!
//! A connection is made once per core bore of profile a's end that lies on
//! one of b's slots. Its **lead** is the connector's body, or the screw
//! when there is none, on a's end frame; its other screws are on the lead.
//! Everything is planned in the **site**'s frame: its origin where the
//! bore's axis meets b's face, z into b, x along b.
//!
//! The holes follow the parts: a hole into a's end stands on the end's
//! frame, one across a on the end's and a side's, so that a's length moves
//! them; one through b stands on a point and a plane linked to the lead, so
//! that it stays on the screw's axis wherever a goes. Two connections that
//! need the same hole through b share it. Where a's core bore is as wide as
//! the thread's drill already, the thread goes on its wall (`bore_thread.rs`,
//! mitcad#8176).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::bore_thread::{BoreWall, Threaded};
use crate::clearance::{Solid, room};
use crate::connect::{
    ConnectInput, Hardware, Held, Piece, RemovePlan, apply_remove, bears_along_z, evaluated_bodies,
    make_piece, own_hold, request_of, wall_behind, world_of,
};
use crate::geometry::{
    V3, add, box_along, cross, dot, frame, inverse, moved_box, scale, sub, x_axis, z_axis,
};
use crate::holes::{one_axis, part_holes, segments_apart};
use crate::junctions::Junction;
use crate::mount::row_size_length;
use crate::parts::PartInfo;
use crate::place::{PartInput, PlaceInput, Placed, SourceUse, add_feature, bounds_of, refuse};
use crate::prelude::*;
use crate::{
    BoreThread, BuildItem, BuildRecord, BuildRole, ConnectionHole, ConnectionMeta,
    ConnectionRecord, FastenerMeta, HoleMeta, Machining, MetaValue,
};
use mitcad_model::features::{
    FeatureDef, FrameOverride, GeomRef, JointOrigin, OccurrencePath, ValueInput,
};
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::joints::{JointKind, SlideAxis};
use mitcad_model::kernel::{BoundingBox, Kernel};
use mitcad_model::library::LibraryRequest;
use mitcad_model::notice::{Notice, NoticePlace};
use mitcad_model::standards_region::StandardsRegion;
use mitcad_model::transform::Transform;
use mitcad_model::{DocState, Document, ModelError};

/// How many of its diameters a screw goes into the thread at least. The
/// suppliers' own screws go in 1.5 to 2: an M8x18 through a standard
/// connector's plate 11.9 mm.
const ENGAGEMENT: f64 = 1.4;
/// How far a core bore may differ from the thread's own hole, mm.
pub(crate) const BORE: f64 = 0.35;
/// The room a hex key needs before an access hole's mouth, mm.
const KEY: f64 = 20.0;

/// A connection a command names: one of a library.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectionInput {
    #[serde(default)]
    pub library: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub rev: String,
    pub id: String,
    /// Ordered mounted in the profile (a quick connector).
    #[serde(default)]
    pub mounted: bool,
    /// Its other way round: the hole across profile a from the other side.
    #[serde(default)]
    pub flip: bool,
    /// The region whose standards its parts are named by (mitcad#7938), as
    /// a part's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standards_region: Option<StandardsRegion>,
}

/// A hole of a planned connection.
#[derive(Debug, Clone)]
pub struct PlannedHole {
    pub component: ComponentUid,
    /// In the BUILD host: where it starts and the way it goes.
    pub origin: V3,
    pub direction: V3,
    pub diameter: f64,
    /// None: through.
    pub depth: Option<f64>,
    pub thread: Option<String>,
    /// The mouth as the Hole feature's `kind`.
    pub kind: Option<Value>,
    stand: Stand,
    /// The core bore's wall that its thread goes on without drilling
    /// (mitcad#8176).
    wall: Option<BoreWall>,
    /// Another connection's hole that is this one too.
    pub shared: Option<ConnectionHole>,
}

/// What a hole stands on.
#[derive(Debug, Clone)]
enum Stand {
    /// A frame of its profile, at a point in the profile's coordinates.
    Frame {
        part: FeatureUid,
        name: String,
        point: V3,
    },
    /// The profile's end frame (coordinates in it) and one of its sides.
    Side {
        part: FeatureUid,
        end: String,
        at: V3,
        side: String,
        /// The side named is the one the hole goes towards.
        opposite: bool,
    },
    /// The lead's own frame: coordinates in it, and whether the hole goes
    /// along its z (else against it).
    Lead { at: V3, along: bool },
}

/// One connection planned: at one core bore.
#[derive(Debug, Clone)]
pub struct ConnectionPlan {
    pub meta: ConnectionMeta,
    pub record: ConnectionRecord,
    pub junction: Junction,
    /// The connector's body or the screw alone, and where it goes in the
    /// BUILD host.
    pub lead: Piece,
    pub lead_at: Transform,
    /// Its own frame it is held by.
    lead_frame: String,
    pub screws: Vec<(Piece, Transform)>,
    pub holes: Vec<PlannedHole>,
    pub warnings: Vec<Notice>,
}

/// A screw read from its library, in the row that fits.
struct Screw {
    used: SourceUse,
    own: String,
    along: bool,
    frame: Transform,
    /// In its own frame's coordinates.
    bounds: BoundingBox,
}

impl Screw {
    fn length(&self) -> f64 {
        if self.along {
            self.bounds.max[2]
        } else {
            -self.bounds.min[2]
        }
    }

    fn head(&self) -> f64 {
        if self.along {
            -self.bounds.min[2]
        } else {
            self.bounds.max[2]
        }
        .max(0.0)
    }

    fn head_width(&self) -> f64 {
        (self.bounds.max[0] - self.bounds.min[0]).max(self.bounds.max[1] - self.bounds.min[1])
    }
}

/// Where a connection is made: one bore over one slot.
struct Site {
    /// Its origin on b's face, z into b, x along b (BUILD host).
    at: Transform,
    /// Which of a's bores it is.
    index: usize,
    /// The thickness of b there, and of its slot's lips.
    thick: f64,
    lip: f64,
}

/// What planning reads of the junction once.
struct Place {
    a: PartInfo,
    b: PartInfo,
    a_path: Vec<OccurrenceUid>,
    to_a: Transform,
    to_b: Transform,
    end: String,
    b_bounds: BoundingBox,
    a_bounds: BoundingBox,
}

/// The document's connections (mitcad#7472).
pub trait ConnectionBuild<K: Kernel> {
    /// Plans a connection at a junction: one for each core bore of a's end
    /// on a slot of b. Refused with its reason in words.
    fn plan_connection(
        &self,
        connection: &ConnectionInput,
        junction: &str,
    ) -> Result<Vec<ConnectionPlan>, ModelError>;

    /// [`Self::plan_connection`] from a definition already read, as though
    /// the connections led by `gone` were not there.
    fn plan_connection_by(
        &self,
        record: &ConnectionRecord,
        flip: bool,
        junction: &Junction,
        gone: &BTreeSet<ComponentUid>,
    ) -> Result<Vec<ConnectionPlan>, ModelError>;

    /// Makes the connection at each junction given, in one undo step; with
    /// `replace` what connects them now goes first.
    /// Without a connection its `part` goes there, or nothing (`disconnect`).
    fn build_connection(&mut self, input: &ConnectInput) -> Result<Placed, ModelError>;

    /// Places a profile with its `connection` where it meets the others,
    /// in one undo step; a place that does not take it is named in the
    /// warnings and stays without.
    fn build_place_connected(&mut self, input: &PlaceInput) -> Result<Placed, ModelError>;

    /// The parts that lead the connection at a junction (`build_junctions`'
    /// id), in the order they were made.
    fn connection_at(&self, junction: &str) -> Vec<ComponentUid>;

    /// The junctions like this one: of its kind, a's end on b's slot, with
    /// profiles of the same two systems. This one first.
    fn similar_junctions(&self, junction: &str) -> Vec<Junction>;

    /// The connections of the profiles `components` planned again where the
    /// profiles stand now; those that changed are made anew. The warnings
    /// of those that no longer fit, which stay as they are.
    fn refresh_connections(
        &mut self,
        components: &BTreeSet<ComponentUid>,
    ) -> Result<Vec<String>, ModelError>;
}

impl<K: Kernel> ConnectionBuild<K> for Document<K> {
    fn plan_connection(
        &self,
        connection: &ConnectionInput,
        junction: &str,
    ) -> Result<Vec<ConnectionPlan>, ModelError> {
        let found = junction_of(self, junction)?;
        let record = read_connection(self, connection)?;
        let gone = self.connection_at(junction).into_iter().collect();
        self.plan_connection_by(&record, connection.flip, &found, &gone)
    }

    fn plan_connection_by(
        &self,
        record: &ConnectionRecord,
        flip: bool,
        junction: &Junction,
        gone: &BTreeSet<ComponentUid>,
    ) -> Result<Vec<ConnectionPlan>, ModelError> {
        let meta = ConnectionMeta::read(&record.definition).map_err(refuse)?;
        let place = place_of(self, &meta, junction)?;
        let mut sites = sites_of(self, &meta, &place, junction, flip)?;
        from_the_nearer_sides(&meta, &place, &mut sites);
        let mut plans: Vec<ConnectionPlan> = Vec::new();
        for site in &sites {
            let plan = plan_site(
                self, &meta, record, flip, &place, site, junction, gone, &plans,
            )?;
            plans.push(plan);
        }
        Ok(plans)
    }

    fn build_connection(&mut self, input: &ConnectInput) -> Result<Placed, ModelError> {
        let way = match &input.connection {
            Some(connection) => {
                if input.part != PartInput::default() || input.slot.is_some() || input.flip {
                    return Err(refuse(
                        "a connection takes no part, flip or slot of its own: give them in the \
                         connection",
                    ));
                }
                Some(read_way(self, connection)?)
            }
            None => None,
        };
        if input.disconnect && (way.is_some() || input.part != PartInput::default()) {
            return Err(refuse("taking a connection away takes no other one"));
        }
        let mut junctions: Vec<String> = input.junctions.clone();
        if !input.junction.is_empty() && !junctions.contains(&input.junction) {
            junctions.insert(0, input.junction.clone());
        }
        if junctions.is_empty() {
            return Err(refuse("a connection goes where two profiles meet"));
        }
        let active = self.build_host();
        self.state().editable(active)?;
        let label = match (&way, input.disconnect) {
            (_, true) => "Remove Connection".to_owned(),
            (Some(Way::Connection(record)), _) => format!(
                "Connect {}",
                ConnectionMeta::read(&record.definition)
                    .map(|m| m.name)
                    .unwrap_or_default()
            ),
            _ => "Connect Profiles".to_owned(),
        };
        let depth = self.undo_depth();
        self.taken_back_if_failed(|doc| {
            let mut out = Placed {
                place: "junction",
                ..Placed::default()
            };
            for junction in &junctions {
                let found = junction_of(doc, junction)?;
                let old = found.connectors.clone();
                let replaces = input.replace || input.disconnect;
                if !old.is_empty() && !replaces {
                    return Err(refuse(
                        "the profiles are already connected there: replace the connection",
                    ));
                }
                let removals = old
                    .iter()
                    .map(|c| doc.plan_remove(*c))
                    .collect::<Result<Vec<_>, _>>()?;
                if let Some(Way::Connection(record)) = &way {
                    let flip = input.connection.as_ref().is_some_and(|c| c.flip);
                    let gone: BTreeSet<ComponentUid> = old.iter().copied().collect();
                    let plans = doc.plan_connection_by(record, flip, &found, &gone)?;
                    let made = make(doc, &plans, &removals, active, &label)?;
                    for plan in &plans {
                        out.warnings
                            .extend(plan.warnings.iter().map(|w| w.message.clone()));
                        out.notices.extend(plan.warnings.iter().cloned());
                    }
                    for (component, occurrence, adds) in made {
                        take_lead(doc, &mut out, component, occurrence, adds);
                    }
                    continue;
                }
                if !removals.is_empty() {
                    // The edit takes a library source with its last part,
                    // also the one that the new connector is made from.
                    let source = input
                        .part
                        .source
                        .and_then(|id| doc.state().library_sources.get(id).cloned());
                    doc.apply(|state| {
                        for removal in &removals {
                            apply_remove(state, removal)?;
                        }
                        Ok((label.clone(), ()))
                    })?;
                    if let Some(source) =
                        source.filter(|s| doc.state().library_sources.get(s.id).is_none())
                    {
                        doc.apply(|state| {
                            state.library_sources.keep(&source);
                            Ok((label.clone(), ()))
                        })?;
                    }
                }
                if input.disconnect {
                    continue;
                }
                // A connector's component, on its own rules.
                let part = match &way {
                    Some(Way::Part(part)) => part.clone(),
                    _ => input.part.clone(),
                };
                let made = doc.build_connect(&ConnectInput {
                    junction: junction.clone(),
                    part,
                    flip: input.connection.as_ref().map_or(input.flip, |c| c.flip),
                    connection: None,
                    junctions: Vec::new(),
                    replace: false,
                    ..input.clone()
                })?;
                out.warnings.extend(made.warnings.iter().cloned());
                let leads = if made.members.is_empty() {
                    made.component.into_iter().collect()
                } else {
                    made.members.clone()
                };
                if out.component.is_none() {
                    let members = std::mem::take(&mut out.members);
                    let warnings = std::mem::take(&mut out.warnings);
                    out = Placed {
                        members,
                        warnings,
                        ..made
                    };
                } else {
                    out.adds.extend(made.adds);
                }
                out.members.extend(leads);
            }
            if doc.undo_depth() > depth {
                doc.merge_undo(depth, &label);
            }
            Ok(out)
        })
    }

    fn build_place_connected(&mut self, input: &PlaceInput) -> Result<Placed, ModelError> {
        let bare = PlaceInput {
            connection: None,
            both_ends: None,
            ..input.clone()
        };
        let Some(connection) = &input.connection else {
            return self.build_place(&bare);
        };
        // An unreadable library is refused before anything is placed.
        read_way(self, connection)?;
        let depth = self.undo_depth();
        self.taken_back_if_failed(|doc| {
            let mut placed = doc.build_place(&bare)?;
            let label = doc.undo_label().unwrap_or("Place").to_owned();
            let mut parts: BTreeSet<ComponentUid> = placed.component.into_iter().collect();
            parts.extend(placed.members.iter().chain(&placed.set));
            let several = parts.len() > 1;
            let only: Vec<ComponentUid> = parts.iter().copied().collect();
            let found: Vec<Junction> = doc
                .build_junctions(Some(&only))
                .into_iter()
                .filter(|j| j.connectors.is_empty())
                .collect();
            // The profile it was placed on first; the rest are met by its
            // other end.
            let host = placed.component.and_then(|c| placed_on(doc, c));
            let (first, other): (Vec<Junction>, Vec<Junction>) = if several {
                (found, Vec::new())
            } else {
                found
                    .into_iter()
                    .partition(|j| host.is_some_and(|h| h == j.a.component || h == j.b.component))
            };
            placed.other_end = !several && !other.is_empty();
            if first.is_empty() && other.is_empty() {
                placed.warnings.push(
                    "The profile is placed without a connection: it meets no other profile."
                        .to_owned(),
                );
            }
            let other = other
                .into_iter()
                .filter(|_| input.both_ends.unwrap_or(true));
            for junction in first.into_iter().chain(other) {
                let one = ConnectInput {
                    junction: junction.id.clone(),
                    fasteners: true,
                    machining: true,
                    connection: Some(connection.clone()),
                    ..ConnectInput::default()
                };
                match doc.build_connection(&one) {
                    Ok(made) => {
                        placed.connections.extend(if made.members.is_empty() {
                            made.component.into_iter().collect()
                        } else {
                            made.members
                        });
                        placed.warnings.extend(made.warnings);
                        placed.notices.extend(made.notices);
                    }
                    Err(e) => {
                        let message = not_connected(doc, &junction, &e);
                        placed.notices.push(
                            Notice::warning(message.clone())
                                .with_places([NoticePlace::point(junction.a.frame.translation)]),
                        );
                        placed.warnings.push(message);
                    }
                }
            }
            doc.merge_undo(depth, &label);
            Ok(placed)
        })
    }

    fn connection_at(&self, junction: &str) -> Vec<ComponentUid> {
        self.assembly()
            .components
            .iter()
            .filter(|c| {
                c.build.as_ref().is_some_and(|b| {
                    b.connection.is_some() && b.junction.as_deref() == Some(junction)
                })
            })
            .map(|c| c.uid)
            .collect()
    }

    fn similar_junctions(&self, junction: &str) -> Vec<Junction> {
        let mut all = self.build_junctions(None);
        let Some(at) = all.iter().position(|j| j.id == junction) else {
            return Vec::new();
        };
        let first = all.remove(at);
        let labels = |j: &Junction| {
            j.systems
                .clone()
                .map(|s| s.map(|s| s.label()).unwrap_or_default())
        };
        let on_end = |j: &Junction| j.b.at.starts_with("end_");
        let (kind, systems, end) = (first.kind, labels(&first), on_end(&first));
        let mut out = vec![first];
        out.extend(
            all.into_iter()
                .filter(|j| j.kind == kind && labels(j) == systems && on_end(j) == end),
        );
        out
    }

    fn refresh_connections(
        &mut self,
        components: &BTreeSet<ComponentUid>,
    ) -> Result<Vec<String>, ModelError> {
        crate::bore_thread::refresh_own(self, components, "Edit")?;
        // The leads that stand between this profile and another, by the two
        // profiles and a's end.
        let mut groups: BTreeMap<String, Vec<ComponentUid>> = BTreeMap::new();
        for c in &self.assembly().components {
            let Some(record) = c.build.as_ref().filter(|r| r.connection.is_some()) else {
                continue;
            };
            let Some(id) = &record.junction else {
                continue;
            };
            if members_of(id).iter().any(|c| components.contains(c)) {
                groups.entry(id.clone()).or_default().push(c.uid);
            }
        }
        let mut warnings = Vec::new();
        if groups.is_empty() {
            return Ok(warnings);
        }
        let only: Vec<ComponentUid> = components.iter().copied().collect();
        let junctions = self.build_junctions(Some(&only));
        let active = self.build_host();
        for (id, leads) in groups {
            // The same end on the same profile, whichever side it is on now.
            let key = |id: &str| {
                let mut sides = id.split('|');
                let a = sides.next().unwrap_or_default().to_owned();
                let b = sides
                    .next()
                    .and_then(|b| b.split(':').next())
                    .unwrap_or_default()
                    .to_owned();
                (a, b)
            };
            let Some(lead) = leads
                .first()
                .and_then(|c| self.assembly().component(*c)?.build.clone())
            else {
                continue;
            };
            let Some(record) = lead.connection.clone() else {
                continue;
            };
            let said = |doc: &Self, why: &str| {
                format!(
                    "The connection {} stays as it was: {why}.",
                    leads
                        .first()
                        .map(|c| doc.assembly().name(*c))
                        .unwrap_or_default()
                )
            };
            let Some(junction) = junctions.iter().find(|j| key(&j.id) == key(&id)) else {
                warnings.push(said(self, "the profiles no longer meet there"));
                continue;
            };
            let gone: BTreeSet<ComponentUid> = leads.iter().copied().collect();
            let plans = match self.plan_connection_by(&record, lead.connector_flip, junction, &gone)
            {
                Ok(plans) => plans,
                Err(e) => {
                    warnings.push(said(self, &e.to_string()));
                    continue;
                }
            };
            if stands(self, &leads, &plans, junction) {
                continue;
            }
            let removals = leads
                .iter()
                .map(|c| self.plan_remove(*c))
                .collect::<Result<Vec<_>, _>>()?;
            make(self, &plans, &removals, active, "Edit")?;
        }
        Ok(warnings)
    }
}

/// What a command says of a junction it could not connect, in words.
fn not_connected<K: Kernel>(doc: &Document<K>, junction: &Junction, why: &ModelError) -> String {
    let names = [&junction.a, &junction.b].map(|side| doc.assembly().name(side.component));
    format!(
        "{} and {} are not connected: {}.",
        names[0],
        names[1],
        Notice::warning(why.to_string()).message
    )
}

/// The joints between `members` (a frame's profiles) with this connection
/// in place of what connects them now, or with none; the warnings of those
/// that cannot take it, which stay as they were.
pub(crate) fn connect_members<K: Kernel>(
    doc: &mut Document<K>,
    members: &[ComponentUid],
    connection: Option<&ConnectionInput>,
) -> Result<Vec<String>, ModelError> {
    // An unreadable library is refused before anything changes.
    if let Some(connection) = connection {
        read_way(doc, connection)?;
    }
    let joints: Vec<Junction> = doc
        .build_junctions(Some(members))
        .into_iter()
        .filter(|j| members.contains(&j.a.component) && members.contains(&j.b.component))
        .filter(|j| connection.is_some() || !j.connectors.is_empty())
        .collect();
    let mut warnings = Vec::new();
    for joint in &joints {
        let one = ConnectInput {
            junction: joint.id.clone(),
            fasteners: true,
            machining: true,
            connection: connection.cloned(),
            replace: connection.is_some(),
            disconnect: connection.is_none(),
            ..ConnectInput::default()
        };
        match doc.build_connection(&one) {
            Ok(made) => warnings.extend(made.warnings),
            Err(e) => warnings.push(not_connected(doc, joint, &e)),
        }
    }
    Ok(warnings)
}

/// What a command's `connection` names: a library's connection, or a
/// component with a `connector` block, which is one as it is.
enum Way {
    Connection(Box<ConnectionRecord>),
    Part(PartInput),
}

fn read_way<K: Kernel>(doc: &Document<K>, input: &ConnectionInput) -> Result<Way, ModelError> {
    let refused = match read_connection(doc, input) {
        Ok(record) => return Ok(Way::Connection(Box::new(record))),
        Err(e) => e,
    };
    let part = PartInput {
        library: Some(input.library.clone()),
        url: input.url.clone(),
        rev: Some(if input.rev.is_empty() {
            "HEAD".to_owned()
        } else {
            input.rev.clone()
        }),
        component: Some(input.id.clone()),
        standards_region: input.standards_region,
        ..PartInput::default()
    };
    match doc.source_use(&part) {
        Ok(used) if used.meta.role == BuildRole::Connector => Ok(Way::Part(part)),
        _ => Err(refused),
    }
}

/// Adds a lead made to what a command answers.
fn take_lead<K: Kernel>(
    doc: &Document<K>,
    out: &mut Placed,
    component: ComponentUid,
    occurrence: OccurrenceUid,
    adds: Vec<BuildItem>,
) {
    if out.component.is_none() {
        out.component = Some(component);
        out.occurrence = Some(occurrence);
        out.name = doc.assembly().name(component);
        let record = doc
            .assembly()
            .component(component)
            .and_then(|c| c.build.clone())
            .unwrap_or_default();
        out.joint = record.joint;
        out.features = record.part.into_iter().collect();
    }
    out.adds.extend(adds);
    out.members.push(component);
}

/// The component a placed part's joint puts it on.
fn placed_on<K: Kernel>(doc: &Document<K>, component: ComponentUid) -> Option<ComponentUid> {
    let joint = doc.part_info(component)?.record.joint?;
    let entry = doc.feature(joint)?;
    let FeatureDef::Joint(def) = &entry.def else {
        return None;
    };
    mitcad_model::internal::joints::path_component(
        doc.assembly(),
        entry.component,
        &def.b.occurrence.0,
    )
    .ok()
}

/// The two profiles of a junction's id.
fn members_of(id: &str) -> Vec<ComponentUid> {
    id.split('|')
        .filter_map(|side| side.split(':').next()?.parse().ok())
        .collect()
}

fn junction_of<K: Kernel>(doc: &Document<K>, id: &str) -> Result<Junction, ModelError> {
    doc.build_junctions(None)
        .into_iter()
        .find(|j| j.id == id)
        .ok_or_else(|| {
            mitcad_model::notice::said(
                "the profiles do not meet there",
                format!("no junction {id}"),
            )
        })
        .map_err(refuse)
}

/// The library's connection, read, as a record keeps it.
fn read_connection<K: Kernel>(
    doc: &Document<K>,
    input: &ConnectionInput,
) -> Result<ConnectionRecord, ModelError> {
    // One the design has already: read without the library.
    if let Some(known) = doc
        .assembly()
        .components
        .iter()
        .filter_map(|c| c.build.as_ref()?.connection.as_deref())
        .find(|c| {
            c.id == input.id
                && c.library == input.library
                && (input.rev.is_empty() || c.rev == input.rev)
        })
    {
        return Ok(ConnectionRecord {
            mounted: input.mounted,
            bore: 0,
            holes: Vec::new(),
            standards_region: input.standards_region,
            ..known.clone()
        });
    }
    let resolver = doc
        .link_resolver()
        .ok_or_else(|| refuse("no component libraries are set up here"))?;
    let read = resolver
        .library_connection(&LibraryRequest {
            library: input.library.clone(),
            url: input.url.clone(),
            rev: input.rev.clone(),
            component: input.id.clone(),
        })
        .map_err(refuse)?;
    Ok(ConnectionRecord {
        library: read.library,
        url: read.url,
        rev: read.rev,
        id: input.id.clone(),
        definition: read.definition,
        mounted: input.mounted,
        bore: 0,
        holes: Vec::new(),
        standards_region: input.standards_region,
    })
}

fn mm(value: &Option<MetaValue>) -> Option<f64> {
    value.as_ref().and_then(MetaValue::millimetres)
}

/// Reads the junction and refuses one the connection does not go on.
fn place_of<K: Kernel>(
    doc: &Document<K>,
    meta: &ConnectionMeta,
    junction: &Junction,
) -> Result<Place, ModelError> {
    if !meta.junctions.is_empty() && !meta.junctions.iter().any(|k| k == junction.kind) {
        return Err(refuse(format!(
            "{} does not join profiles that meet this way",
            meta.name
        )));
    }
    let read = |c: ComponentUid| {
        let info = doc
            .part_info(c)
            .ok_or_else(|| refuse("the junction's parts are gone"))?;
        let path = doc
            .placed_in_host(c)
            .ok_or_else(|| refuse(format!("{} is not placed in the BUILD host", info.name)))?;
        let bounds = doc
            .part_bounds(c)
            .ok_or_else(|| refuse(format!("{} has no body", info.name)))?;
        Ok::<_, ModelError>((info, path, bounds))
    };
    let (a, a_path, a_bounds) = read(junction.a.component)?;
    let (b, b_path, b_bounds) = read(junction.b.component)?;
    for profile in [&a, &b] {
        let id = profile
            .source
            .as_ref()
            .map_or("", |s| s.library.component.as_str());
        if !meta.fits(profile.meta.system.as_ref(), id) {
            return Err(refuse(format!(
                "{} does not fit {}",
                meta.name, profile.name
            )));
        }
    }
    let end = junction.a.at.clone();
    if a.frame_kind(&end) != "end" {
        return Err(refuse(format!(
            "{} needs the end of one profile on the side of the other",
            meta.name
        )));
    }
    let square = |cut: Option<&mitcad_model::features::derived_part::EndCut>| {
        cut.and_then(|c| doc.parameters().value(c.angle))
            .is_none_or(|angle| angle.abs() <= 1e-9)
    };
    if a.def
        .as_ref()
        .is_some_and(|d| !square(d.ends.end(end == "end_b")))
    {
        return Err(refuse(format!(
            "the end of {} is not square: {} needs a square end",
            a.name, meta.name
        )));
    }
    if b.frame_kind(&junction.b.at) != "slot" {
        return Err(refuse(format!(
            "{} has no slot on the side the other profile meets",
            b.name
        )));
    }
    Ok(Place {
        to_a: doc.path_transform(&a_path),
        to_b: doc.path_transform(&b_path),
        a,
        b,
        a_path,
        end,
        a_bounds,
        b_bounds,
    })
}

/// The end hole with a thread that the connection makes in a.
fn thread_of(meta: &ConnectionMeta) -> Option<&HoleMeta> {
    meta.machining
        .iter()
        .find(|m| m.on != "b" && m.frame == "end")
        .map(|m| &m.hole)
        .filter(|h| h.thread.is_some())
}

/// The bores of a's end that lie on a slot of b (one site each), refused
/// in words when there is none.
fn sites_of<K: Kernel>(
    doc: &Document<K>,
    meta: &ConnectionMeta,
    place: &Place,
    junction: &Junction,
    flip: bool,
) -> Result<Vec<Site>, ModelError> {
    let (a, b) = (&place.a, &place.b);
    let end = place.to_a.after(
        a.mount(&place.end)
            .ok_or_else(|| refuse(format!("{} has no end there", a.name)))?,
    );
    let into = z_axis(&end);
    let mut bores: Vec<(usize, V3, Option<f64>)> = a
        .mounts
        .iter()
        .filter(|(n, _)| a.frame_kind(n) == "bore")
        .enumerate()
        .map(|(i, (n, t))| {
            (
                i,
                t.translation,
                a.meta.frame(n).and_then(|f| mm(&f.diameter)),
            )
        })
        .collect();
    let thread = thread_of(meta);
    if let Some(hole) = thread {
        if bores.is_empty() {
            return Err(refuse(format!(
                "{} has no core bore for the thread of {}",
                a.name, meta.name
            )));
        }
        let wanted = mm(&hole.diameter).unwrap_or(f64::NAN);
        bores.retain(|(_, _, d)| d.is_none_or(|d| (d - wanted).abs() <= BORE));
        if bores.is_empty() {
            return Err(refuse(format!(
                "the core bore of {} is not the size the thread of {} needs",
                a.name, meta.name
            )));
        }
    } else if bores.is_empty() {
        return Err(refuse(format!(
            "{} has no core bore for {}",
            a.name, meta.name
        )));
    }
    let along_b = z_axis(&place.to_b);
    let x = if dot(along_b, junction_axis(doc, junction)) < 0.0 {
        scale(along_b, -1.0)
    } else {
        along_b
    };
    let x = if flip { scale(x, -1.0) } else { x };
    let slot = b.meta.slot.clone().unwrap_or_default();
    let opening = mm(&slot.opening)
        .or_else(|| b.meta.system.as_ref().and_then(|s| s.slot))
        .unwrap_or(0.0);
    // What goes through the opening: the screw's shank, or a body's neck.
    let shank = thread
        .and_then(|h| nominal(h.thread.as_deref()?))
        .unwrap_or(opening);
    let mut sites = Vec::new();
    for (index, bore, _) in bores {
        let local_end = inverse(&place.to_a).apply_point(end.translation);
        let p = place.to_a.apply_point([bore[0], bore[1], local_end[2]]);
        let over = b.slots().into_iter().find_map(|(_, t)| {
            let t = place.to_b.after(t);
            let d = sub(p, t.translation);
            let across = cross(z_axis(&t), x_axis(&t));
            (dot(z_axis(&t), into) < -1.0 + 1e-6
                && dot(d, z_axis(&t)).abs() <= 1e-2
                && dot(d, across).abs() <= ((opening - shank) / 2.0).max(0.0) + 1e-3)
                .then_some(t)
        });
        let in_length = {
            let z = inverse(&place.to_b).apply_point(p)[2];
            z > place.b_bounds.min[2] + shank / 2.0 && z < place.b_bounds.max[2] - shank / 2.0
        };
        let Some(t) = over.filter(|_| in_length) else {
            continue;
        };
        let lip = match mm(&slot.lip) {
            Some(lip) => lip,
            None => measured_lip(doc, place, &t, p, opening, mm(&slot.inner_width)).ok_or_else(
                || {
                    refuse(format!(
                        "how thick the lips of the slot of {} are is not known",
                        b.name
                    ))
                },
            )?,
        };
        sites.push(Site {
            at: frame(p, x, into),
            index,
            thick: box_along(&place.b_bounds, &place.to_b, p, into).1,
            lip,
        });
    }
    if sites.is_empty() {
        return Err(refuse(format!(
            "no slot of {} lies where the core of {} meets it",
            b.name, a.name
        )));
    }
    Ok(sites)
}

/// The way a hole across a goes at a site: along b, or across it.
fn way_across(machining: &Machining, site: &Site) -> V3 {
    if machining.turn == "across" {
        crate::geometry::parts(&site.at)[2]
    } else {
        x_axis(&site.at)
    }
}

/// Cores on one line across a: from one side, the hole to the farther core
/// would go through the nearer one's. Each site there is turned half round
/// when its core is nearer the other side, its connector with its hole. A
/// core in the middle, and one alone on its line, keep the way they have.
fn from_the_nearer_sides(meta: &ConnectionMeta, place: &Place, sites: &mut [Site]) {
    let Some(machining) = meta
        .machining
        .iter()
        .find(|m| m.on != "b" && m.frame != "end" && !m.hole.through)
    else {
        return;
    };
    let diameter = mm(&machining.hole.diameter).unwrap_or(0.0);
    let turned: Vec<bool> = sites
        .iter()
        .map(|site| {
            let (at, way) = (site.at.translation, way_across(machining, site));
            let on_its_line = |other: &Site| {
                let d = sub(other.at.translation, at);
                let aside = sub(d, scale(way, dot(d, way)));
                other.index != site.index && dot(aside, aside).sqrt() < diameter
            };
            let reach = |way: V3| box_along(&place.a_bounds, &place.to_a, at, way).1;
            // It goes in from the side behind it.
            sites.iter().any(on_its_line) && reach(way) < reach(scale(way, -1.0)) - 1e-6
        })
        .collect();
    for (site, _) in sites.iter_mut().zip(turned).filter(|(_, turned)| *turned) {
        let x = scale(x_axis(&site.at), -1.0);
        site.at = frame(site.at.translation, x, z_axis(&site.at));
    }
}

/// b's axis from the junction into b, in the BUILD host.
fn junction_axis<K: Kernel>(doc: &Document<K>, junction: &Junction) -> V3 {
    inverse(&doc.host_placement()).apply_vector(junction.b_axis)
}

/// How thick the lips of a slot are, measured on the profile's body: from
/// its side inwards beside the opening, to where the slot widens.
fn measured_lip<K: Kernel>(
    doc: &Document<K>,
    place: &Place,
    slot: &Transform,
    at: V3,
    opening: f64,
    inner: Option<f64>,
) -> Option<f64> {
    let inner = inner.filter(|i| *i > opening)?;
    let bodies: Vec<K::Shape> = doc
        .component_bodies(place.b.component)
        .into_iter()
        .filter_map(|b| doc.body_shape(b).cloned())
        .collect();
    let to_b = inverse(&place.to_b);
    let here = frame(
        to_b.apply_point(at),
        to_b.apply_vector(x_axis(slot)),
        to_b.apply_vector(z_axis(slot)),
    );
    wall_behind(doc, &bodies, &here, (opening + inner) / 4.0, inner)
}

/// Reads the screw of an entry in the row that goes far enough into the
/// thread and not past its end; `under` how far the head's underside is
/// from a's end.
fn read_screw<K: Kernel>(
    doc: &Document<K>,
    meta: &ConnectionMeta,
    record: &ConnectionRecord,
    entry: &FastenerMeta,
    under: f64,
    thread: Option<&HoleMeta>,
) -> Result<Screw, ModelError> {
    let reference = entry
        .screw
        .as_ref()
        .ok_or_else(|| refuse(format!("{} names no screw", meta.name)))?;
    let with = mitcad_model::library::LibraryRef {
        library: record.library.clone(),
        url: record.url.clone(),
        rev: record.rev.clone(),
        ..Default::default()
    };
    let part = request_of(reference, &with, record.standards_region);
    let first = doc.fastener_source(&part)?;
    // Its rows of the size, shortest first.
    let size = part
        .config
        .as_deref()
        .and_then(row_size_length)
        .map(|(s, _)| s);
    let mut rows: Vec<(String, f64)> = first
        .def
        .design
        .state()
        .map(|state| {
            state
                .configurations
                .rows
                .iter()
                .filter_map(|r| {
                    let (s, l) = row_size_length(&r.name)?;
                    (Some(&s) == size.as_ref()).then_some((r.name.clone(), l?))
                })
                .collect()
        })
        .unwrap_or_default();
    rows.sort_by(|a, b| a.1.total_cmp(&b.1));
    let deepest = thread.and_then(|h| mm(&h.depth));
    let across = size.as_deref().and_then(nominal).unwrap_or(0.0);
    let goes = |length: f64| {
        let engaged = length - under;
        engaged >= ENGAGEMENT * across - 1e-6 && deepest.is_none_or(|d| engaged <= d + 1e-6)
    };
    let mut used = first;
    if !rows.is_empty() {
        // The row the library names when it goes; else the longest that
        // does, for the most thread.
        let named = rows
            .iter()
            .find(|(n, l)| Some(n) == part.config.as_ref() && goes(*l));
        let Some((row, _)) = named.or_else(|| rows.iter().rev().find(|(_, l)| goes(*l))) else {
            return Err(refuse(format!(
                "no screw of {} is as long as these profiles need",
                meta.name
            )));
        };
        if Some(row) != part.config.as_ref() {
            used = doc.fastener_source(&PartInput {
                config: Some(row.clone()),
                ..part
            })?;
        }
    }
    let (mounts, bodies) = evaluated_bodies(doc, &used, &[])?;
    let (own, _) = own_hold(&used, &mounts);
    let label = used.def.label();
    let (Some(own), Some(bounds)) = (own, bounds_of(doc.kernel(), &bodies)) else {
        return Err(refuse(format!("{label} has no mount frame to hold it by")));
    };
    let held = mounts[&own];
    let screw = Screw {
        along: bears_along_z(&used, Some(&own)),
        bounds: moved_box(&bounds, &inverse(&held)),
        frame: held,
        own,
        used,
    };
    if !goes(screw.length()) {
        return Err(refuse(format!(
            "{label} is not as long as these profiles need"
        )));
    }
    Ok(screw)
}

/// A joint that puts a part's own frame `own` at `target` (its z and x),
/// on the frame `base` of another: the flip, the angle about the base's z,
/// and the base's shift.
fn seat(base: &Transform, own: &Transform, target: &Transform) -> (bool, f64, V3) {
    let want = target.after(own);
    let flip = dot(z_axis(&want), z_axis(base)) < 0.0;
    let turned = base.after(&mitcad_model::internal::joints::alignment(0.0, 0.0, flip));
    let (from, to) = (x_axis(&turned), x_axis(&want));
    let angle = dot(cross(from, to), z_axis(base)).atan2(dot(from, to));
    let shift = inverse(base).apply_point(want.translation);
    (flip, angle, shift)
}

#[allow(clippy::too_many_arguments)]
fn piece(
    used: SourceUse,
    own: String,
    on: (Vec<OccurrenceUid>, FeatureUid, String),
    base: &Transform,
    own_frame: &Transform,
    target: &Transform,
    record: BuildRecord,
) -> Piece {
    let (flip, angle, shift) = seat(base, own_frame, target);
    let (designation, standard) = used.named(&BTreeMap::new());
    let (path, feature, name) = on;
    Piece {
        name: if designation.is_empty() {
            used.def.label()
        } else {
            designation
        },
        source: used,
        values: BTreeMap::new(),
        kind: JointKind::Rigid,
        slide: SlideAxis::Z,
        own: Some(own),
        own_override: None,
        b: JointOrigin {
            occurrence: OccurrencePath(path),
            geometry: GeomRef::Mount { feature, name },
            direction: None,
            frame_override: shift.iter().any(|v| v.abs() > 1e-9).then(|| FrameOverride {
                shift: Some(shift),
                ..FrameOverride::default()
            }),
        },
        flip,
        angle,
        slide_value: None,
        record: BuildRecord { standard, ..record },
    }
}

#[allow(clippy::too_many_arguments)]
fn plan_site<K: Kernel>(
    doc: &Document<K>,
    meta: &ConnectionMeta,
    record: &ConnectionRecord,
    flip: bool,
    place: &Place,
    site: &Site,
    junction: &Junction,
    gone: &BTreeSet<ComponentUid>,
    before: &[ConnectionPlan],
) -> Result<ConnectionPlan, ModelError> {
    let (a, b) = (&place.a, &place.b);
    let [_, _, _, into] = crate::geometry::parts(&site.at);
    let a_part = a
        .part
        .ok_or_else(|| refuse(format!("{} has no derived part", a.name)))?;
    let end = place.to_a.after(a.mount(&place.end).expect("read before"));
    let mut warnings = Vec::new();
    // Mounted only where the profile has a code to order it so: else it
    // would be ordered nowhere.
    let mounted = record.mounted
        && a.meta
            .machining_codes
            .iter()
            .any(|c| c.mounted && (c.connection.is_empty() || c.connection == record.id));
    if record.mounted && !mounted {
        warnings.push(Notice::warning(format!(
            "{} cannot be ordered with {} mounted: it is listed as a component to buy.",
            a.name, meta.name
        )));
    }
    let record = &ConnectionRecord {
        mounted,
        ..record.clone()
    };
    let thread = thread_of(meta);
    // The screws, each with where its head bears.
    let mut screws: Vec<(Screw, f64)> = Vec::new();
    for entry in &meta.screws {
        let under = mm(&entry.under).unwrap_or(0.0);
        let at = if entry.seat == "far" {
            site.thick - far_depth(meta, b) - under
        } else {
            site.lip + under
        };
        let screw = read_screw(doc, meta, record, entry, at, thread)?;
        if entry.seat != "far" && !head_fits(doc, place, site, &screw, at) {
            let mut notice = Notice::warning(format!(
                "The screw's head does not fit in the slot of {}.",
                b.name
            ));
            notice = notice.with_places([place_at(doc, add(site.at.translation, scale(into, at)))]);
            warnings.push(notice);
        }
        screws.push((screw, at));
    }
    // The screw's frame along its shank points into a, or out of its head.
    let target_of = |screw: &Screw, at: f64| {
        let origin = add(site.at.translation, scale(into, at));
        let z = if screw.along { scale(into, -1.0) } else { into };
        frame(origin, x_axis(&site.at), z).after(&inverse(&screw.frame))
    };
    let lead_record = BuildRecord {
        role: BuildRole::Connector,
        junction: Some(junction.id.clone()),
        rule: Some(crate::CONNECT_RULE),
        connector_flip: flip,
        connection: Some(Box::new(ConnectionRecord {
            bore: site.index,
            holes: Vec::new(),
            ..record.clone()
        })),
        ..BuildRecord::default()
    };
    let on_a = (place.a_path.clone(), a_part, place.end.clone());
    let (lead, lead_at, lead_frame, lead_own) = match &meta.part {
        Some(reference) => {
            let with = mitcad_model::library::LibraryRef {
                library: record.library.clone(),
                url: record.url.clone(),
                rev: record.rev.clone(),
                ..Default::default()
            };
            let used = doc.source_use(&request_of(reference, &with, record.standards_region))?;
            let (mounts, _) = evaluated_bodies(doc, &used, &[])?;
            let label = used.def.label();
            let named = |name: &str| {
                mounts
                    .get(name)
                    .copied()
                    .ok_or_else(|| refuse(format!("{label} has no frame {name}")))
            };
            let own = named(&meta.frame)?;
            let along = named(&meta.along)?;
            // It bears on the inside of the lips, or on a's end.
            let back = if meta.bears_on == "end" {
                0.0
            } else {
                site.lip
            };
            let bearing = frame(
                add(site.at.translation, scale(into, back)),
                x_axis(&site.at),
                into,
            );
            let there = frame(own.translation, x_axis(&along), z_axis(&along));
            let at = bearing.after(&inverse(&there));
            let made = piece(used, meta.frame.clone(), on_a, &end, &own, &at, lead_record);
            (made, at, meta.frame.clone(), own)
        }
        None => {
            if screws.is_empty() {
                return Err(refuse(format!("{} has no parts", meta.name)));
            }
            let (screw, at) = screws.remove(0);
            let target = target_of(&screw, at);
            let own = screw.frame;
            let name = screw.own.clone();
            let made = piece(
                screw.used,
                screw.own,
                on_a,
                &end,
                &own,
                &target,
                lead_record,
            );
            (made, target, name, own)
        }
    };
    let on_lead = lead_at.after(&lead_own);
    let screws = screws
        .into_iter()
        .map(|(screw, at)| {
            let target = target_of(&screw, at);
            let own = screw.frame;
            let record = BuildRecord {
                role: BuildRole::Fastener,
                rule: Some(crate::CONNECT_RULE),
                ..BuildRecord::default()
            };
            // On the lead once it exists (its occurrence and part fill in
            // when it is made).
            let on = (Vec::new(), FeatureUid(0), lead_frame.clone());
            (
                piece(screw.used, screw.own, on, &on_lead, &own, &target, record),
                target,
            )
        })
        .collect();
    let going = features_of(doc, gone);
    let mut holes = Vec::new();
    for machining in &meta.machining {
        holes.push(plan_hole(
            doc, meta, machining, place, site, a_part, &on_lead, &going,
        )?);
    }
    for hole in &mut holes {
        if matches!(hole.stand, Stand::Lead { .. }) {
            hole.shared = shared_hole(doc, place, hole, gone);
        }
    }
    let mut plan = ConnectionPlan {
        meta: meta.clone(),
        record: record.clone(),
        junction: junction.clone(),
        lead,
        lead_at,
        lead_frame,
        screws,
        holes,
        warnings,
    };
    let more = check_room(doc, place, &plan, gone, before)?;
    plan.warnings.extend(more);
    Ok(plan)
}

/// How deep the counterbore on b's far side goes: as the library says, else
/// the slot's depth there, so that the head bears on the slot's floor.
fn far_depth(meta: &ConnectionMeta, b: &PartInfo) -> f64 {
    meta.machining
        .iter()
        .find(|m| m.on == "b" && m.frame == "far")
        .and_then(|m| mm(&m.hole.kind.as_ref()?.depth))
        .unwrap_or_else(|| b.meta.slot_depth())
}

/// Whether a screw's head, its underside `at` behind b's face, has room in
/// the slot: by the slot's sizes, and by the slot's floor and the head as
/// they are at points around the axis.
fn head_fits<K: Kernel>(
    doc: &Document<K>,
    place: &Place,
    site: &Site,
    screw: &Screw,
    at: f64,
) -> bool {
    let slot = place.b.meta.slot.clone().unwrap_or_default();
    let (head, width) = (screw.head(), screw.head_width());
    if mm(&slot.inner_width).is_some_and(|w| width > w + 1e-6)
        || mm(&slot.depth).is_some_and(|d| at + head > d + 1e-6)
    {
        return false;
    }
    let to_b = inverse(&place.to_b);
    let bodies: Vec<K::Shape> = doc
        .component_bodies(place.b.component)
        .into_iter()
        .filter_map(|b| doc.body_shape(b).cloned())
        .collect();
    let Ok((_, shapes)) = evaluated_bodies(doc, &screw.used, &[]) else {
        return true;
    };
    let to_screw = if screw.along { 1.0 } else { -1.0 };
    let depth = head + 1.0;
    for r in [0.35, 0.65, 0.95] {
        for k in 0..8 {
            let turn = f64::from(k) * std::f64::consts::FRAC_PI_4;
            let (u, v) = (r * width / 2.0 * turn.cos(), r * width / 2.0 * turn.sin());
            // The slot's floor there, from the head's underside.
            let from = to_b.apply_point(site.at.apply_point([u, v, at]));
            let to = to_b.apply_point(site.at.apply_point([u, v, at + depth]));
            let floor = bodies
                .iter()
                .filter_map(|s| doc.kernel().segment_crossings(s, from, to).ok())
                .flatten()
                .filter(|(_, enters)| *enters)
                .map(|(t, _)| t * depth)
                .fold(f64::INFINITY, f64::min);
            // The head's height there: its frame's z is into a.
            let f = screw.frame;
            let from = f.apply_point([u, v, 0.0]);
            let to = f.apply_point([u, v, -to_screw * depth]);
            let top = shapes
                .iter()
                .filter_map(|s| doc.kernel().segment_crossings(s, from, to).ok())
                .flatten()
                .filter(|(_, enters)| !*enters)
                .map(|(t, _)| t * depth)
                .fold(0.0, f64::max);
            if top > floor + 1e-3 {
                return false;
            }
        }
    }
    true
}

/// A counterbore's or a countersink's definition in a Hole feature; None
/// for a simple hole.
pub(crate) fn mouth_def(hole: &HoleMeta) -> Option<Value> {
    let kind = hole.kind.as_ref()?;
    let diameter = mm(&kind.diameter)?;
    match kind.kind.as_str() {
        "countersink" => Some(json!({"type": "countersink", "diameter": diameter,
                                     "angle": kind.angle.unwrap_or(90.0).to_radians()})),
        "counterbore" => Some(json!({"type": "counterbore", "diameter": diameter,
                                     "depth": mm(&kind.depth)})),
        _ => None,
    }
}

/// A hole of the connection, where it is, or its thread on the wall of a's
/// core bore. `going`: the features of the connection it takes the place of.
#[allow(clippy::too_many_arguments)]
fn plan_hole<K: Kernel>(
    doc: &Document<K>,
    meta: &ConnectionMeta,
    machining: &Machining,
    place: &Place,
    site: &Site,
    a_part: FeatureUid,
    on_lead: &Transform,
    going: &BTreeSet<FeatureUid>,
) -> Result<PlannedHole, ModelError> {
    let hole = &machining.hole;
    let (origin, into) = (site.at.translation, z_axis(&site.at));
    let diameter = mm(&hole.diameter)
        .ok_or_else(|| refuse(format!("a hole of {} has no diameter", meta.name)))?;
    let mut depth = if hole.through { None } else { mm(&hole.depth) };
    let mut kind = mouth_def(hole);
    let (component, at, direction, stand) = if machining.on != "b" && machining.frame == "end" {
        let point = inverse(&place.to_a).apply_point(origin);
        (
            place.a.component,
            origin,
            scale(into, -1.0),
            Stand::Frame {
                part: a_part,
                name: place.end.clone(),
                point,
            },
        )
    } else if machining.on != "b" {
        // Across a: along b or across it, in from the side it starts at.
        let way = way_across(machining, site);
        let from_end = mm(&hole.from_end)
            .or_else(|| mm(&machining.from_seat).map(|s| s - site.lip))
            .filter(|d| *d > 0.0)
            .ok_or_else(|| {
                refuse(format!(
                    "a hole of {} has no distance from the end",
                    meta.name
                ))
            })?;
        let axis = sub(origin, scale(into, from_end));
        let reach = box_along(&place.a_bounds, &place.to_a, axis, scale(way, -1.0)).1;
        let mouth = sub(axis, scale(way, reach));
        if let Some(past) = mm(&hole.past_core).filter(|_| !hole.through) {
            depth = Some(reach + past);
        }
        // The side it goes in from, or the one across from it: their planes
        // are the same way round.
        let sides = place.a.sides();
        let facing = |sign: f64| {
            sides
                .iter()
                .find(|(_, t)| sign * dot(place.to_a.apply_vector(z_axis(t)), way) > 1.0 - 1e-6)
                .map(|(n, _)| ((*n).clone(), sign > 0.0))
        };
        let (side, opposite) = facing(-1.0).or_else(|| facing(1.0)).ok_or_else(|| {
            refuse(format!(
                "{} has no slot on the side the hole of {} goes in from",
                place.a.name, meta.name
            ))
        })?;
        let end = place
            .to_a
            .after(place.a.mount(&place.end).expect("read before"));
        (
            place.a.component,
            mouth,
            way,
            Stand::Side {
                part: a_part,
                end: place.end.clone(),
                at: inverse(&end).apply_point(mouth),
                side,
                opposite,
            },
        )
    } else {
        let (at, direction) = if machining.frame == "far" {
            if let Some(k) = kind
                .as_mut()
                .filter(|k| k["type"] == "counterbore" && k["depth"].is_null())
            {
                k["depth"] = json!(far_depth(meta, &place.b));
            }
            (add(origin, scale(into, site.thick)), scale(into, -1.0))
        } else {
            (origin, into)
        };
        (
            place.b.component,
            at,
            direction,
            Stand::Lead {
                at: inverse(on_lead).apply_point(at),
                along: dot(z_axis(on_lead), direction) > 0.0,
            },
        )
    };
    let thread = hole.thread.clone().filter(|t| !t.trim().is_empty());
    // (One with a mouth has that to cut.)
    let wall = match (&stand, &thread) {
        (Stand::Frame { name, point, .. }, Some(thread)) if kind.is_none() => {
            let asked = Threaded {
                end: name,
                point: *point,
                diameter,
                thread,
            };
            BoreWall::of(doc, &place.a, &asked, going)
        }
        _ => None,
    };
    Ok(PlannedHole {
        component,
        origin: at,
        direction,
        diameter,
        depth,
        thread,
        kind,
        stand,
        wall,
        shared: None,
    })
}

/// Another connection's hole through b on the same axis, of the same size
/// and without a mouth, that serves this one too.
fn shared_hole<K: Kernel>(
    doc: &Document<K>,
    place: &Place,
    hole: &PlannedHole,
    gone: &BTreeSet<ComponentUid>,
) -> Option<ConnectionHole> {
    if hole.depth.is_some() || hole.kind.is_some() || hole.thread.is_some() {
        return None;
    }
    let to_b = inverse(&place.to_b);
    let (o, d) = (
        to_b.apply_point(hole.origin),
        to_b.apply_vector(hole.direction),
    );
    let there = part_holes(doc, &place.b);
    doc.assembly()
        .components
        .iter()
        .filter(|c| !gone.contains(&c.uid))
        .filter_map(|c| c.build.as_ref()?.connection.as_deref())
        .flat_map(|c| c.holes.iter())
        .find(|known| {
            there.iter().any(|h| {
                h.feature == known.hole
                    && h.depth.is_none()
                    && h.mouth.is_none()
                    && h.thread.is_none()
                    && (h.diameter - hole.diameter).abs() < 1e-6
                    && one_axis(h.origin, h.direction, o, d)
            })
        })
        .cloned()
}

/// A place of a warning, in the design.
fn place_at<K: Kernel>(doc: &Document<K>, at: V3) -> NoticePlace {
    NoticePlace::point(doc.host_placement().apply_point(at))
}

/// What is in the way: something over a hole's mouth, where the key goes
/// in, and other connections' holes and screws inside the profiles.
/// `before`: the same command's connections at the other cores so far.
fn check_room<K: Kernel>(
    doc: &Document<K>,
    place: &Place,
    plan: &ConnectionPlan,
    gone: &BTreeSet<ComponentUid>,
    before: &[ConnectionPlan],
) -> Result<Vec<Notice>, ModelError> {
    let mut out = Vec::new();
    // Into b.
    let into = place
        .a
        .mount(&place.end)
        .map(|t| place.to_a.apply_vector(z_axis(t)))
        .unwrap_or_default();
    // Its own screws and body, and those of the connections it replaces.
    let own = |c: ComponentUid| {
        gone.contains(&c)
            || doc
                .assembly()
                .component(c)
                .and_then(|c| c.build.as_ref()?.added_by)
                .is_some_and(|by| gone.contains(&by))
    };
    for hole in &plan.holes {
        let on_b = hole.component == place.b.component;
        let across_a = matches!(hole.stand, Stand::Side { .. });
        if !on_b && !across_a {
            continue;
        }
        // The key's side: the far mouth of an access hole, else the start.
        let access = on_b && dot(hole.direction, into) > 0.0;
        let (mouth, out_of) = if access {
            let far = box_along(&place.b_bounds, &place.to_b, hole.origin, hole.direction).1;
            (add(hole.origin, scale(hole.direction, far)), hole.direction)
        } else {
            (hole.origin, scale(hole.direction, -1.0))
        };
        if let Some(name) = covers(doc, hole.component, mouth, out_of, &own) {
            out.push(
                Notice::warning(format!(
                    "{name} covers the hole the key goes in by: the screw cannot be tightened."
                ))
                .with_places([place_at(doc, mouth)]),
            );
        }
    }
    // The holes of other connections, of the user and at the other cores in
    // the same profile.
    let lengths = |c: ComponentUid, o: V3, d: V3, depth: Option<f64>| {
        let (bounds, to) = if c == place.a.component {
            (&place.a_bounds, &place.to_a)
        } else {
            (&place.b_bounds, &place.to_b)
        };
        depth.unwrap_or_else(|| box_along(bounds, to, o, d).1.max(0.0))
    };
    let going = features_of(doc, gone);
    for (info, to) in [(&place.a, &place.to_a), (&place.b, &place.to_b)] {
        let there = part_holes(doc, info);
        for hole in plan.holes.iter().filter(|h| h.component == info.component) {
            let shared = hole.shared.as_ref().map(|s| s.hole);
            let mine = (
                hole.origin,
                hole.direction,
                lengths(info.component, hole.origin, hole.direction, hole.depth),
            );
            let met = there.iter().any(|h| {
                if going.contains(&h.feature) || Some(h.feature) == shared {
                    return false;
                }
                let (o, d) = (to.apply_point(h.origin), to.apply_vector(h.direction));
                let other = (o, d, lengths(info.component, o, d, h.depth));
                segments_apart(mine, other) < (h.diameter + hole.diameter) / 2.0 - 1e-6
            });
            let beside = before.iter().flat_map(|p| &p.holes).any(|h| {
                let length = lengths(h.component, h.origin, h.direction, h.depth);
                h.component == info.component
                    && segments_apart(mine, (h.origin, h.direction, length))
                        < (h.diameter + hole.diameter) / 2.0 - 1e-6
            });
            if met || beside {
                out.push(
                    Notice::warning(format!(
                        "A hole of the connection meets another hole inside {}.",
                        info.name
                    ))
                    .with_places([place_at(doc, hole.origin)]),
                );
            }
        }
    }
    // The screws of other connections.
    let mut mine: Vec<Solid> = Vec::new();
    for (screw, at) in std::iter::once((&plan.lead, plan.lead_at))
        .filter(|_| plan.meta.part.is_none())
        .chain(plan.screws.iter().map(|(p, t)| (p, *t)))
    {
        let (mounts, bodies) = evaluated_bodies(doc, &screw.source, &[])?;
        let Some(bounds) = bounds_of(doc.kernel(), &bodies) else {
            continue;
        };
        let own = screw.own.as_deref();
        let frame = own.and_then(|n| mounts.get(n)).copied();
        mine.extend(whole(
            &frame.unwrap_or(Transform::IDENTITY),
            bears_along_z(&screw.source, own),
            &bounds,
            screw.source.config.as_deref(),
            &at,
        ));
    }
    let mut met = Vec::new();
    for c in &doc.assembly().components {
        let Some(record) = c.build.as_ref().filter(|_| !own(c.uid)) else {
            continue;
        };
        let alone = record.connection.is_some()
            && record
                .connection
                .as_ref()
                .is_some_and(|r| r.definition.get("part").is_none_or(Value::is_null));
        let by_connection = record.added_by.is_some_and(|by| {
            doc.assembly()
                .component(by)
                .and_then(|c| c.build.as_ref())
                .is_some_and(|r| r.connection.is_some())
        });
        if !alone && !by_connection {
            continue;
        }
        let (Some(info), Some(path), Some(bounds)) = (
            doc.part_info(c.uid),
            doc.placed_in_host(c.uid),
            doc.part_bounds(c.uid),
        ) else {
            continue;
        };
        let own_frame = info.record.joint.and_then(|j| match &doc.feature(j)?.def {
            FeatureDef::Joint(j) => match &j.a.geometry {
                GeomRef::Mount { name, .. } => Some(name.clone()),
                _ => None,
            },
            _ => None,
        });
        let at = doc.path_transform(&path);
        let along = own_frame
            .as_deref()
            .is_some_and(|n| info.frame_kind(n) != "bore");
        let frame = own_frame.and_then(|n| info.mounts.get(&n)).copied();
        let frame = frame.unwrap_or(Transform::IDENTITY);
        for other in whole(&frame, along, &bounds, info.config().as_deref(), &at) {
            if mine.iter().any(|m| room(m, &other) < -1e-3) {
                met.push(info.name.clone());
            }
        }
    }
    if let Some(name) = met.first() {
        out.push(
            Notice::warning(format!(
                "A screw of the connection meets {name} inside the profile."
            ))
            .with_places([place_at(doc, plan.lead_at.translation)]),
        );
    }
    Ok(out)
}

/// The features that the parts `components` brought.
fn features_of<K: Kernel>(
    doc: &Document<K>,
    components: &BTreeSet<ComponentUid>,
) -> BTreeSet<FeatureUid> {
    components
        .iter()
        .filter_map(|c| doc.assembly().component(*c)?.build.as_ref())
        .flat_map(|r| r.adds.iter())
        .filter_map(|i| match i {
            BuildItem::Feature(f) => Some(*f),
            BuildItem::Component(_) => None,
        })
        .collect()
}

/// What a screw fills, as two cylinders: its head, and its shank as wide
/// as its size (`M5x12`). `along`: its own frame's z runs along the shank.
fn whole(
    own: &Transform,
    along: bool,
    bounds: &BoundingBox,
    config: Option<&str>,
    at: &Transform,
) -> Vec<Solid> {
    let seat_box = moved_box(bounds, &inverse(own));
    let seat = at.after(own);
    let held = Held {
        kind: Hardware::Screw,
        in_slot: false,
        along,
        bounds: Some(*bounds),
    };
    let mut out: Vec<Solid> = Solid::of(&held, &seat_box, &seat).into_iter().collect();
    let (from, to) = if along {
        (0.0, seat_box.max[2])
    } else {
        (seat_box.min[2], 0.0)
    };
    if let Some(size) = config.and_then(nominal)
        && to > from
    {
        out.push(Solid::Round {
            base: seat.apply_point([0.0, 0.0, from]),
            axis: z_axis(&seat),
            height: to - from,
            radius: size / 2.0,
        });
    }
    out
}

/// A thread's size in millimetres, of a screw's row or a thread's name.
fn nominal(row: &str) -> Option<f64> {
    row_size_length(row)?.0.get(1..)?.parse().ok()
}

/// The name of a placed part whose body lies before a hole's mouth, within
/// a hex key's reach.
fn covers<K: Kernel>(
    doc: &Document<K>,
    except: ComponentUid,
    mouth: V3,
    out_of: V3,
    own: &dyn Fn(ComponentUid) -> bool,
) -> Option<String> {
    for info in doc.build_parts_info() {
        if info.component == except
            || own(info.component)
            || !matches!(info.meta.role, BuildRole::Profile | BuildRole::Panel)
        {
            continue;
        }
        let (Some(path), Some(bounds)) = (
            doc.placed_in_host(info.component),
            doc.part_bounds(info.component),
        ) else {
            continue;
        };
        let to = inverse(&doc.path_transform(&path));
        let from = to.apply_point(add(mouth, scale(out_of, 0.01)));
        let end = to.apply_point(add(mouth, scale(out_of, KEY)));
        let near = (0..3).all(|i| {
            from[i].min(end[i]) <= bounds.max[i] + 1e-6
                && from[i].max(end[i]) >= bounds.min[i] - 1e-6
        });
        if !near {
            continue;
        }
        let mut crossed = Vec::new();
        for body in doc.component_bodies(info.component) {
            let Some(shape) = doc.body_shape(body) else {
                continue;
            };
            // Without the kernel's answer the box is what is known.
            match doc.kernel().segment_crossings(shape, from, end) {
                Ok(hits) => crossed.push(!hits.is_empty()),
                Err(_) => crossed.push(true),
            }
        }
        if crossed.contains(&true) {
            return Some(info.name.clone());
        }
    }
    None
}

/// Whether the connection stands as planned: the same parts in the same
/// places, and as many holes, each drilled or on its bore's wall as planned.
fn stands<K: Kernel>(
    doc: &Document<K>,
    leads: &[ComponentUid],
    plans: &[ConnectionPlan],
    junction: &Junction,
) -> bool {
    leads.len() == plans.len()
        && plans.iter().all(|plan| {
            leads.iter().any(|c| {
                let Some(info) = doc.part_info(*c) else {
                    return false;
                };
                let at = world_of(doc, &info);
                let want = doc.host_placement().after(&plan.lead_at);
                let made = info.record.connection.as_ref();
                let made = made.map_or(&[][..], |r| r.holes.as_slice());
                let screws = info
                    .record
                    .adds
                    .iter()
                    .filter(|i| matches!(i, BuildItem::Component(_)))
                    .count();
                info.record.junction.as_ref() == Some(&junction.id)
                    && info.config() == plan.lead.source.config
                    && crate::connect::same_place(&at, &want)
                    && made.len() == plan.holes.len()
                    && made
                        .iter()
                        .zip(&plan.holes)
                        .all(|(made, hole)| BoreWall::stands(hole.wall.as_ref(), doc, made.hole))
                    && screws == plan.screws.len()
            })
        })
}

/// What a connection makes: its lead, the lead's occurrence and the rest.
type Made = (ComponentUid, OccurrenceUid, Vec<BuildItem>);

/// Makes planned connections, taking what `removals` name away first.
fn make<K: Kernel>(
    doc: &mut Document<K>,
    plans: &[ConnectionPlan],
    removals: &[RemovePlan],
    active: ComponentUid,
    label: &str,
) -> Result<Vec<Made>, ModelError> {
    let paths: Vec<Vec<OccurrenceUid>> = plans
        .iter()
        .map(|p| p.junction.b.occurrence.clone())
        .collect();
    let label = label.to_owned();
    doc.apply(|state| {
        for removal in removals {
            apply_remove(state, removal)?;
        }
        let mut out = Vec::new();
        for (plan, b_path) in plans.iter().zip(&paths) {
            out.push(make_one(state, plan, b_path, active)?);
        }
        Ok((label, out))
    })
}

fn make_one(
    state: &mut DocState,
    plan: &ConnectionPlan,
    b_path: &[OccurrenceUid],
    active: ComponentUid,
) -> Result<Made, ModelError> {
    let (lead, occurrence, part) = make_piece(state, &plan.lead, active)?;
    let mut adds = Vec::new();
    for (screw, _) in &plan.screws {
        let mut screw = screw.clone();
        screw.b.occurrence = OccurrencePath(vec![occurrence]);
        if let GeomRef::Mount { feature, .. } = &mut screw.b.geometry {
            *feature = part;
        }
        screw.record.added_by = Some(lead);
        let (c, _, _) = make_piece(state, &screw, active)?;
        adds.push(BuildItem::Component(c));
    }
    let host =
        mitcad_model::internal::links::first_path(&state.assembly, active, None).map_err(refuse)?;
    let link = |path: &[OccurrenceUid]| {
        let mut whole = host.clone();
        whole.extend(path.iter().copied());
        OccurrencePath(whole)
    };
    let mut holes = Vec::new();
    let mut threads = Vec::new();
    for hole in &plan.holes {
        let on = match &hole.stand {
            Stand::Frame { .. } => Vec::new(),
            // A point on the profile's own end, moved with its length.
            Stand::Side { part, end, at, .. } => vec![point_def(*part, end, *at, None)],
            Stand::Lead { at, .. } => {
                let link = json!({"source": link(&[occurrence]), "target": link(b_path)});
                vec![
                    point_def(part, &plan.lead_frame, *at, Some(&link)),
                    json!({
                        "type": "construction_plane",
                        "definition": {"type": "offset", "distance": at[2],
                                       "plane": {"mount": format!("{part}:mount({})", plan.lead_frame)}},
                        "datum_links": {part.to_string(): link},
                    }),
                ]
            }
        };
        let made = match &hole.shared {
            // The other connection's hole, which this one stands on too.
            Some(shared) => ConnectionHole {
                hole: shared.hole,
                stands_on: shared.stands_on.clone(),
                definitions: with_hole(on, hole, &shared.stands_on)?,
            },
            None => {
                let mut stands_on = Vec::new();
                for def in &on {
                    let uid = add_feature(state, read_def(def)?, hole.component)?;
                    // Nothing to look at: the hole stands on it.
                    state.feature_visibility.insert(uid, false);
                    stands_on.push(uid);
                }
                let definitions = with_hole(on, hole, &stands_on)?;
                let def = definitions.last().expect("the hole's own");
                let uid = add_feature(state, read_def(def)?, hole.component)?;
                if let (Some(_), Stand::Frame { name, point, .. }) = (&hole.wall, &hole.stand) {
                    threads.push(BoreThread {
                        feature: uid,
                        end: name.clone(),
                        point: *point,
                        diameter: hole.diameter,
                    });
                }
                ConnectionHole {
                    hole: uid,
                    stands_on,
                    definitions,
                }
            }
        };
        adds.extend(made.stands_on.iter().map(|f| BuildItem::Feature(*f)));
        adds.push(BuildItem::Feature(made.hole));
        holes.push(made);
    }
    if let Some(record) = state
        .assembly
        .component_mut(lead)
        .and_then(|c| c.build.as_mut())
    {
        record.adds = adds.clone();
        record.threads = threads;
        if let Some(connection) = &mut record.connection {
            connection.holes = holes;
        }
    }
    Ok((lead, occurrence, adds))
}

fn read_def(def: &Value) -> Result<FeatureDef<ValueInput>, ModelError> {
    serde_json::from_value(def.clone()).map_err(|e| refuse(format!("the connection's hole: {e}")))
}

/// A construction point at coordinates of a part's mount frame.
fn point_def(part: FeatureUid, name: &str, at: V3, link: Option<&Value>) -> Value {
    let mut def = json!({
        "type": "construction_point",
        "definition": {"type": "coordinates",
                       "frame": {"mount": format!("{part}:mount({name})")},
                       "x": at[0], "y": at[1], "z": at[2]},
    });
    if let Some(link) = link {
        def["datum_links"] = json!({part.to_string(): link});
    }
    def
}

/// The definitions of what a hole stands on with its own after them.
fn with_hole(
    mut on: Vec<Value>,
    hole: &PlannedHole,
    stands_on: &[FeatureUid],
) -> Result<Vec<Value>, ModelError> {
    if let (Some(wall), Some(thread)) = (&hole.wall, &hole.thread) {
        on.push(wall.definition(thread, hole.depth));
        return Ok(on);
    }
    let missing = || refuse("the connection's hole has nothing to stand on");
    let placement = match &hole.stand {
        Stand::Frame { part, name, point } => json!({
            "type": "plane", "plane": {"mount": format!("{part}:mount({name})")},
            "points": [point]}),
        Stand::Side {
            part,
            side,
            opposite,
            ..
        } => json!({
            "type": "at",
            "at": {"point": stands_on.first().ok_or_else(missing)?.to_string(),
                   "plane": {"mount": format!("{part}:mount({side})")},
                   "flip": opposite}}),
        // Against the plane's normal, which is the lead's own z.
        Stand::Lead { along, .. } => json!({
            "type": "at",
            "at": {"point": stands_on.first().ok_or_else(missing)?.to_string(),
                   "plane": stands_on.get(1).ok_or_else(missing)?.to_string(),
                   "flip": along}}),
    };
    let mut def = json!({
        "type": "hole",
        "placement": placement,
        "diameter": hole.diameter,
        "extent": match hole.depth {
            Some(depth) => json!({"type": "distance", "depth": depth}),
            None => json!({"type": "through_all"}),
        },
    });
    if let Some(thread) = &hole.thread {
        def["thread"] = json!({"designation": thread.trim()});
    }
    if let Some(kind) = &hole.kind {
        def["kind"] = kind.clone();
    }
    on.push(def);
    Ok(on)
}

/// The holes of connections that go which another one stands on too: they
/// stay, each moved onto the one that stays (`apply_remove`).
pub(crate) fn kept_holes(
    assembly: &mitcad_model::assembly::Assembly,
    going: &BTreeSet<ComponentUid>,
) -> Vec<ConnectionHole> {
    let holes = |stays: bool| {
        assembly
            .components
            .iter()
            .filter(move |c| going.contains(&c.uid) != stays)
            .filter_map(|c| c.build.as_ref()?.connection.as_deref())
            .flat_map(|c| c.holes.iter())
    };
    let gone: BTreeSet<FeatureUid> = holes(false).map(|h| h.hole).collect();
    let mut out: Vec<ConnectionHole> = Vec::new();
    for hole in holes(true) {
        if gone.contains(&hole.hole) && !out.iter().any(|h| h.hole == hole.hole) {
            out.push(hole.clone());
        }
    }
    out
}

/// Stands a kept hole on the connection that stays. That one was made
/// later: the hole goes after its parts in the timeline first.
pub(crate) fn stand_again(state: &mut DocState, hole: &ConnectionHole) -> Result<(), ModelError> {
    let features: Vec<FeatureUid> = hole
        .stands_on
        .iter()
        .copied()
        .chain(std::iter::once(hole.hole))
        .collect();
    let lead = state
        .assembly
        .components
        .iter()
        .filter_map(|c| c.build.as_ref())
        .find(|r| {
            r.connection
                .as_ref()
                .is_some_and(|c| c.holes.iter().any(|h| h == hole))
        })
        .and_then(|r| r.joint);
    if let Some(lead) = lead
        && let Some(at) = state.position(lead)
        && features
            .iter()
            .any(|f| state.position(*f).is_some_and(|p| p < at))
    {
        for uid in &features {
            let Some(from) = state.position(*uid) else {
                continue;
            };
            let entry = state.features.remove(from);
            let after = state.position(lead).map_or(state.features.len(), |p| p + 1);
            // One after another behind the lead's joint.
            let behind = features
                .iter()
                .take_while(|f| *f != uid)
                .filter(|f| state.position(**f).is_some())
                .count();
            state.features.insert(after + behind, entry);
        }
    }
    for (uid, def) in features.iter().zip(&hole.definitions) {
        if state.position(*uid).is_some() {
            state.edit_feature(*uid, &read_def(def)?)?;
        }
    }
    Ok(())
}
