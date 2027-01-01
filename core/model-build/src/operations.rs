// SPDX-License-Identifier: MIT
//! The Build operations of a design (mitcad#7845; `reference/build.md`,
//! "Deleting Build operations"): what a Build tool made in one go, read from
//! the records the tools leave and from the features they add, so that it
//! can be named, pointed at and taken away again: a connection, a
//! connector's fasteners, a mount, an end's treatment, an end cap, a frame
//! plate, a wood joint, a weld, and the wholes (a spacing set, a piping line, a frame, a
//! casework, a gear drive). Nothing here changes the design; taking one away
//! is `deletion.rs`.

use std::collections::{BTreeMap, BTreeSet};

use crate::conditions::{Condition, ConditionsCrateOps, keeps_joint};
use crate::edge::along_of;
use crate::end_meets::{EndMeetsCrateOps, Profile, meet};
use crate::geometry::{V3, cross, dot, sub};
use crate::mount_sets::mount_operations;
use crate::panel_joint::is_panel_joint_cut;
use crate::prelude::*;
use crate::{BuildItem, BuildRecord, BuildRole};
use mitcad_model::features::cope::CopeNow;
use mitcad_model::features::derived_part::PartCut;
use mitcad_model::features::end_cap::CapEnd;
use mitcad_model::features::{FeatureDef, Operation};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::parameters::ParamId;
use mitcad_model::{Document, FeatureEntry};

/// The kinds of joinery `build_connect` cuts into both members.
const JOINERY: [&str; 3] = ["housing", "notch", "half_lap"];

/// How far from a cut's box a point still counts as on it, mm.
const ON_CUT: f64 = 0.2;

/// What a Build operation is. In the order of how particular they are where
/// several meet at one place: the wholes last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum OperationKind {
    /// Two profiles joined at a junction: a connector, screws, nuts, holes.
    Connection,
    /// A connector's screws and nuts.
    Fasteners,
    /// One mount, or the mounts of one Mount Component.
    Mount,
    /// A wood joint: a feature, joinery cuts, or a panel in a groove.
    WoodJoint,
    Weld,
    EndCap,
    /// A base plate, an end plate, a splice plate or a gusset with the
    /// second one of its place and its bolts.
    FramePlate,
    /// How an end is cut, or the two ends of a corner.
    Ends,
    /// The holes a part's own ends were given.
    EndHoles,
    SpacingSet,
    PipingLine,
    /// A frame along sketch lines.
    LineFrame,
    /// A wall, a floor or a roof.
    TimberFrame,
    Casework,
    GearDrive,
}

impl OperationKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Connection => "connection",
            Self::Fasteners => "fasteners",
            Self::Mount => "mount",
            Self::WoodJoint => "wood_joint",
            Self::Weld => "weld",
            Self::EndCap => "end_cap",
            Self::FramePlate => "frame_plate",
            Self::Ends => "ends",
            Self::EndHoles => "end_holes",
            Self::SpacingSet => "spacing_set",
            Self::PipingLine => "piping_line",
            Self::LineFrame => "line_frame",
            Self::TimberFrame => "timber_frame",
            Self::Casework => "casework",
            Self::GearDrive => "gear_drive",
        }
    }

    /// Whether it is a whole of several members.
    pub fn is_whole(self) -> bool {
        self >= Self::SpacingSet
    }
}

/// How a wood joint is kept, which says how it is taken away.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum JointWay {
    /// A feature of its own.
    Feature,
    /// Cuts in the members' derived parts, by their junction.
    Joinery(String),
    /// A panel's edge in a cut of another part.
    Panel {
        panel: ComponentUid,
        into: ComponentUid,
    },
}

/// One Build operation.
#[derive(Debug, Clone, PartialEq)]
pub struct BuildOperation {
    /// Its name for commands: stable while what it is made of stays.
    pub id: String,
    pub kind: OperationKind,
    /// What it is called: a frame's or a feature's name, the connection's
    /// name in its library, else the name of its part.
    pub name: String,
    /// What tells two of a kind apart: an end's condition (`mitre`, `butt`,
    /// `near_side`, `far_side`, `cope`, `cut`), a timber frame's kind.
    pub detail: Option<String>,
    /// The components it made.
    pub parts: Vec<ComponentUid>,
    /// The occurrences it is, where its components may be placed elsewhere
    /// too (a piping line, a gear drive); empty for the others.
    pub occurrences: Vec<OccurrenceUid>,
    /// The features it made, in timeline order.
    pub features: Vec<FeatureUid>,
    /// The components it worked on, which stay.
    pub on: Vec<ComponentUid>,
    /// The ends it treats (end B: true).
    pub ends: Vec<(ComponentUid, bool)>,
    /// The cuts of a wood joint between two members or of a panel: the
    /// component and the cut's place in its derived part, whose faces are
    /// named `<F>:joint_<k>`.
    pub cuts: Vec<(ComponentUid, usize)>,
    /// The operation that one of several mounts belongs to.
    pub within: Option<String>,
    /// The joint and the component of each of its mounts that made no hole
    /// and brought no hardware: nothing else of such a mount can be shown.
    pub joints: Vec<(FeatureUid, ComponentUid)>,
    /// The leading parts of a connection, a frame's or a set's lead.
    pub(crate) leads: Vec<ComponentUid>,
    /// A frame's or a casework's own component.
    pub(crate) container: Option<ComponentUid>,
    pub(crate) way: Option<JointWay>,
    /// A casework's parameters begin with this.
    pub(crate) base: Option<String>,
}

impl BuildOperation {
    fn new(kind: OperationKind, id: String, name: String) -> Self {
        Self {
            id,
            kind,
            name,
            detail: None,
            parts: Vec::new(),
            occurrences: Vec::new(),
            features: Vec::new(),
            on: Vec::new(),
            ends: Vec::new(),
            cuts: Vec::new(),
            within: None,
            joints: Vec::new(),
            leads: Vec::new(),
            container: None,
            way: None,
            base: None,
        }
    }
}

/// A place pointed at: any of them may be left out.
#[derive(Debug, Clone, Default)]
pub struct OperationAt {
    /// The occurrences from the design to the component.
    pub path: Vec<OccurrenceUid>,
    /// The feature that made the face, or one clicked in the timeline.
    pub feature: Option<FeatureUid>,
    /// Where, in the component's coordinates.
    pub point: Option<V3>,
    /// The end of the part a face is.
    pub end_b: Option<bool>,
}

/// The document's Build operations.
pub trait OperationsBuild<K: Kernel> {
    /// Every Build operation of the design.
    fn build_operations(&self) -> Vec<BuildOperation>;

    /// The operations at a place, the most particular first and a whole of
    /// several members last.
    fn build_operations_at(&self, at: &OperationAt) -> Vec<BuildOperation>;
}

/// The components a junction's id names.
fn junction_parts(id: &str) -> Vec<ComponentUid> {
    id.split('|')
        .filter_map(|side| side.split(':').next()?.parse().ok())
        .collect()
}

fn component_items(record: &BuildRecord) -> impl Iterator<Item = ComponentUid> {
    record.adds.iter().filter_map(|item| match item {
        BuildItem::Component(c) => Some(*c),
        BuildItem::Feature(_) => None,
    })
}

fn feature_items(record: &BuildRecord) -> impl Iterator<Item = FeatureUid> {
    record.adds.iter().filter_map(|item| match item {
        BuildItem::Feature(f) => Some(*f),
        BuildItem::Component(_) => None,
    })
}

/// What reads the operations: the records of the design's components.
struct Reader<'d, K: Kernel> {
    doc: &'d Document<K>,
}

impl<K: Kernel> Reader<'_, K> {
    fn records(&self) -> impl Iterator<Item = (ComponentUid, &BuildRecord)> {
        self.doc
            .assembly()
            .components
            .iter()
            .filter_map(|c| Some((c.uid, c.build.as_ref()?)))
    }

    fn record(&self, component: ComponentUid) -> Option<&BuildRecord> {
        self.doc.assembly().component(component)?.build.as_ref()
    }

    fn name(&self, component: ComponentUid) -> String {
        self.doc.assembly().name(component)
    }

    /// The features still in the design, each once, in timeline order.
    fn ordered(&self, features: impl IntoIterator<Item = FeatureUid>) -> Vec<FeatureUid> {
        let mut out: Vec<(usize, FeatureUid)> = features
            .into_iter()
            .filter_map(|f| Some((self.doc.state().position(f)?, f)))
            .collect();
        out.sort_unstable();
        out.dedup();
        out.into_iter().map(|(_, f)| f).collect()
    }

    /// A Build part's own features: its derived part, joint, bound lengths,
    /// edge frame and what it added.
    fn part_features(&self, component: ComponentUid) -> Vec<FeatureUid> {
        let Some(record) = self.record(component) else {
            return Vec::new();
        };
        let mut out: Vec<FeatureUid> = record.part.into_iter().chain(record.joint).collect();
        out.extend(&record.bound);
        out.extend(feature_items(record));
        out.extend(along_of(self.doc, component).map(|along| along.frames));
        out
    }

    /// A part with what it added, each once.
    fn with_added(&self, leads: &[ComponentUid]) -> Vec<ComponentUid> {
        let mut out: Vec<ComponentUid> = Vec::new();
        let mut todo: Vec<ComponentUid> = leads.iter().rev().copied().collect();
        while let Some(c) = todo.pop() {
            if out.contains(&c) || !self.doc.assembly().exists(c) {
                continue;
            }
            out.push(c);
            if let Some(record) = self.record(c) {
                todo.extend(component_items(record));
            }
            todo.extend(
                self.records()
                    .filter(|(_, r)| r.added_by == Some(c))
                    .map(|(c, _)| c),
            );
        }
        out
    }

    /// The component a body is made in.
    fn owner(&self, body: BodyUid) -> Option<ComponentUid> {
        self.doc.feature(body.feature).map(|e| e.component)
    }

    /// The components of the other side of a part's joint.
    fn placed_on(&self, component: ComponentUid) -> Option<ComponentUid> {
        let joint = self.record(component)?.joint?;
        let entry = self.doc.feature(joint)?;
        let FeatureDef::Joint(j) = &entry.def else {
            return None;
        };
        mitcad_model::internal::joints::path_component(
            self.doc.assembly(),
            entry.component,
            &j.b.occurrence.0,
        )
        .ok()
    }

    /// The connections, each a junction's; a connector at no junction (a
    /// post base) one of its own.
    fn connections(&self, out: &mut Vec<BuildOperation>) {
        let mut at: Vec<(String, Vec<ComponentUid>)> = Vec::new();
        for (c, record) in self.records() {
            let leads = record.added_by.is_none()
                && match record.role {
                    BuildRole::Connector => true,
                    BuildRole::Fastener => record.junction.is_some(),
                    _ => false,
                };
            if !leads {
                continue;
            }
            let key = record.junction.clone().unwrap_or_else(|| c.to_string());
            match at.iter_mut().find(|(k, _)| *k == key) {
                Some((_, leads)) => leads.push(c),
                None => at.push((key, vec![c])),
            }
        }
        for (key, leads) in at {
            let name = self
                .record(leads[0])
                .and_then(|r| r.connection.as_ref())
                .and_then(|c| c.definition.get("name")?.as_str().map(str::to_owned))
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| self.name(leads[0]));
            let mut op =
                BuildOperation::new(OperationKind::Connection, format!("connection:{key}"), name);
            op.on = junction_parts(&key)
                .into_iter()
                .filter(|c| !leads.contains(c))
                .collect();
            if op.on.is_empty() {
                op.on = self.placed_on(leads[0]).into_iter().collect();
            }
            op.parts = self.with_added(&leads);
            op.features = self.ordered(op.parts.iter().flat_map(|c| self.part_features(*c)));
            op.leads = leads;
            out.push(op);
        }
    }

    /// The fasteners put on connectors; those of a connection of a library
    /// are part of it.
    fn fasteners(&self, out: &mut Vec<BuildOperation>) {
        for (c, record) in self.records() {
            if record.role != BuildRole::Connector || record.connection.is_some() {
                continue;
            }
            let parts: Vec<ComponentUid> = self
                .records()
                .filter(|(_, r)| r.role == BuildRole::Fastener && r.added_by == Some(c))
                .map(|(c, _)| c)
                .collect();
            if parts.is_empty() {
                continue;
            }
            let mut op = BuildOperation::new(
                OperationKind::Fasteners,
                format!("fasteners:{c}"),
                self.name(c),
            );
            op.features = self.ordered(parts.iter().flat_map(|p| self.part_features(*p)));
            op.parts = parts;
            op.on = vec![c];
            out.push(op);
        }
    }

    /// The joint of a mount that made no hole and brought no hardware: only
    /// the points of its component's holes, and the plane they stand on.
    fn bare_joint(&self, record: &BuildRecord) -> Option<FeatureUid> {
        let only_points = feature_items(record)
            .filter_map(|f| self.doc.feature(f))
            .all(|entry| {
                matches!(
                    entry.def,
                    FeatureDef::ConstructionPoint(_) | FeatureDef::ConstructionPlane(_)
                )
            });
        let bare = only_points && component_items(record).next().is_none();
        record
            .joint
            .filter(|joint| bare && self.doc.feature(*joint).is_some())
    }

    /// The mounts: those that one Mount Component made as one, then each of
    /// them, and the mounts alone.
    fn mounts(&self, out: &mut Vec<BuildOperation>) {
        let several = mount_operations(self.doc.assembly());
        let mount = |id: String, mounts: &[ComponentUid]| {
            let mut op = BuildOperation::new(OperationKind::Mount, id, self.name(mounts[0]));
            let mut features = Vec::new();
            for c in mounts {
                let Some(record) = self.record(*c) else {
                    continue;
                };
                features.extend(record.joint);
                features.extend(feature_items(record));
                for h in component_items(record) {
                    op.parts.push(h);
                    features.extend(self.part_features(h));
                }
                op.joints
                    .extend(self.bare_joint(record).map(|joint| (joint, *c)));
            }
            op.features = self.ordered(features);
            op.on = mounts.to_vec();
            op.leads = mounts.to_vec();
            op
        };
        for one in &several {
            out.push(mount(format!("mounts:{}", one.mounts[0]), &one.mounts));
        }
        for (c, record) in self.records() {
            if record.role != BuildRole::Mounted {
                continue;
            }
            let mut op = mount(format!("mount:{c}"), &[c]);
            op.within = several
                .iter()
                .find(|o| o.mounts.contains(&c))
                .map(|o| format!("mounts:{}", o.mounts[0]));
            out.push(op);
        }
    }

    fn wood_joints(&self, out: &mut Vec<BuildOperation>) {
        for entry in self.doc.features() {
            let bodies = match &entry.def {
                FeatureDef::WoodJoint(d) => vec![d.body, d.other],
                FeatureDef::MortiseTenon(d) => vec![d.body, d.mortise_body],
                FeatureDef::Dogbone(d) => vec![d.body],
                _ => continue,
            };
            let mut op = BuildOperation::new(
                OperationKind::WoodJoint,
                format!("wood_joint:{}", entry.uid),
                entry.name.clone(),
            );
            op.features = vec![entry.uid];
            op.on = once_each(bodies.into_iter().filter_map(|b| self.owner(b)));
            op.way = Some(JointWay::Feature);
            out.push(op);
        }
        // The joinery of two members, cut into one or both of them.
        let mut joinery: Vec<(String, Vec<ComponentUid>)> = Vec::new();
        let mut panels: Vec<(ComponentUid, ComponentUid, String)> = Vec::new();
        for entry in self.doc.features() {
            let FeatureDef::DerivedPart(def) = &entry.def else {
                continue;
            };
            for cut in &def.cuts {
                if let Some(junction) = cut
                    .junction
                    .as_ref()
                    .filter(|_| JOINERY.contains(&cut.kind.as_str()))
                {
                    match joinery.iter_mut().find(|(j, _)| j == junction) {
                        Some((_, parts)) => parts.push(entry.component),
                        None => joinery.push((junction.clone(), vec![entry.component])),
                    }
                } else if is_panel_joint_cut(cut)
                    && let Some(panel) = cut.with
                    && !panels
                        .iter()
                        .any(|(p, i, _)| (*p, *i) == (panel, entry.component))
                {
                    panels.push((panel, entry.component, cut.kind.clone()));
                }
            }
        }
        for (junction, cut) in joinery {
            let on = once_each(cut.iter().copied().chain(junction_parts(&junction)));
            let mut op = BuildOperation::new(
                OperationKind::WoodJoint,
                format!("joinery:{junction}"),
                self.name(on[0]),
            );
            op.on = on;
            let way = JointWay::Joinery(junction);
            op.cuts = self.cuts_of(&way);
            op.way = Some(way);
            out.push(op);
        }
        for (panel, into, kind) in panels {
            let mut op = BuildOperation::new(
                OperationKind::WoodJoint,
                format!("panel_joint:{panel}:{into}"),
                self.name(panel),
            );
            op.detail = Some(kind);
            op.on = vec![panel, into];
            let way = JointWay::Panel { panel, into };
            op.cuts = self.cuts_of(&way);
            op.way = Some(way);
            out.push(op);
        }
    }

    /// The cuts that a joint made without a feature is made of.
    fn cuts_of(&self, way: &JointWay) -> Vec<(ComponentUid, usize)> {
        self.doc
            .features()
            .filter_map(|entry| match &entry.def {
                FeatureDef::DerivedPart(def) => Some((entry.component, def)),
                _ => None,
            })
            .flat_map(|(c, def)| {
                def.cuts
                    .iter()
                    .enumerate()
                    .filter(move |(_, cut)| is_cut_of(way, c, cut))
                    .map(move |(k, _)| (c, k))
            })
            .collect()
    }

    fn welds(&self, out: &mut Vec<BuildOperation>) {
        for entry in self.doc.features() {
            let FeatureDef::Weld(def) = &entry.def else {
                continue;
            };
            let mut op = BuildOperation::new(
                OperationKind::Weld,
                format!("weld:{}", entry.uid),
                entry.name.clone(),
            );
            op.features = vec![entry.uid];
            op.on = once_each(
                [def.body, def.other]
                    .into_iter()
                    .filter_map(|b| self.owner(b)),
            );
            out.push(op);
        }
    }

    fn end_caps(&self, out: &mut Vec<BuildOperation>) {
        for (c, record) in self.records() {
            if !matches!(record.role, BuildRole::EndCap | BuildRole::Cap) {
                continue;
            }
            let mut op =
                BuildOperation::new(OperationKind::EndCap, format!("end_cap:{c}"), self.name(c));
            op.parts = self.with_added(&[c]);
            op.features = self.ordered(op.parts.iter().flat_map(|p| self.part_features(*p)));
            op.on = record
                .added_by
                .or_else(|| self.placed_on(c))
                .into_iter()
                .collect();
            op.leads = vec![c];
            out.push(op);
        }
    }

    /// The plates of steel frames, those of one place as one.
    fn frame_plates(&self, out: &mut Vec<BuildOperation>) {
        for plate in self.doc.frame_plates() {
            let c = plate.component;
            if self.doc.frame_plate_lead(c) != c {
                continue;
            }
            let mut op = BuildOperation::new(
                OperationKind::FramePlate,
                format!("frame_plate:{c}"),
                self.name(c),
            );
            op.parts = self.with_added(&[c]);
            op.features = self.ordered(op.parts.iter().flat_map(|p| self.part_features(*p)));
            op.on = once_each(std::iter::once(plate.member).chain(plate.other));
            op.leads = vec![c];
            out.push(op);
        }
    }

    /// The ends that are cut or meet another member by a condition: the two
    /// ends of a corner are one operation, a coped end and one trimmed to a
    /// face (`trim`, mitcad#8196) one of its own.
    fn ends(&self, out: &mut Vec<BuildOperation>) {
        let doc = self.doc;
        let profiles = doc.end_profiles();
        let cut = |p: &Profile, b: bool| -> Option<f64> {
            let id = p.info.def.as_ref()?.ends.end(b)?.angle;
            let angle = doc.parameters().value(id).unwrap_or(0.0);
            (angle.abs() > 1e-9).then_some(angle)
        };
        let trimmed = |p: &Profile, b: bool| {
            p.info
                .part
                .is_some_and(|part| crate::trim::is_trimmed(doc.state(), part, b))
        };
        let mut seen: BTreeSet<(ComponentUid, bool)> = BTreeSet::new();
        for p in &profiles {
            let c = p.info.component;
            // A tilted member's ends are its tilt's, a timber frame's its
            // layout's.
            if crate::tilt::is_tilted(p.info.record.tilt)
                || (p.info.record.frame.is_some() && doc.lines_frame(c).is_none())
            {
                continue;
            }
            for end_b in [false, true] {
                if seen.contains(&(c, end_b)) {
                    continue;
                }
                let kept = keeps_joint(doc, c, end_b);
                let angle = cut(p, end_b);
                let cope = cope_of(doc, c, end_b);
                let trim = trimmed(p, end_b);
                if !kept && angle.is_none() && cope.is_none() && !trim {
                    continue;
                }
                let mut ends = vec![(c, end_b)];
                let mut on = vec![c];
                let detail = if let Some(cope) = &cope {
                    on.extend(cope.to.first());
                    Condition::Cope.as_str()
                } else if kept {
                    let now = doc.joint_now(&profiles, p, end_b);
                    if let Some(now) = &now {
                        on.push(now.other);
                        if let Some(other) = now.other_end_b
                            && keeps_joint(doc, now.other, other)
                            && cope_of(doc, now.other, other).is_none()
                        {
                            ends.push((now.other, other));
                        }
                    }
                    now.map_or(Condition::Square, |n| n.condition).as_str()
                } else if trim {
                    "trim"
                } else {
                    // A corner's shared miter: the end it meets is cut by
                    // the same half of the angle.
                    let pair = profiles
                        .iter()
                        .filter(|q| q.info.component != c)
                        .flat_map(|q| [false, true].map(|b| (q, b)))
                        .filter(|(q, b)| !keeps_joint(doc, q.info.component, *b) && !trimmed(q, *b))
                        .find(|(q, b)| {
                            let (Some(mine), Some(theirs)) = (angle, cut(q, *b)) else {
                                return false;
                            };
                            meet(p, end_b, q, *b).is_some_and(|(_, m)| {
                                (mine.abs() - m.angle).abs() < 1e-6
                                    && (theirs.abs() - m.angle).abs() < 1e-6
                            })
                        });
                    match pair {
                        Some((q, b)) => {
                            ends.push((q.info.component, b));
                            on.push(q.info.component);
                            Condition::Mitre.as_str()
                        }
                        None => "cut",
                    }
                };
                seen.extend(ends.iter().copied());
                let mut op = BuildOperation::new(
                    OperationKind::Ends,
                    format!("ends:{c}:{}", if end_b { "b" } else { "a" }),
                    self.name(c),
                );
                op.detail = Some(detail.to_owned());
                op.on = once_each(on);
                op.ends = ends;
                out.push(op);
            }
        }
        // The holes a part's own ends were given.
        for p in &profiles {
            let c = p.info.component;
            let features = self.ordered(feature_items(&p.info.record).filter(|f| {
                doc.feature(*f)
                    .is_some_and(|e| e.component == c && !matches!(e.def, FeatureDef::Cope(_)))
            }));
            if p.info.record.role != BuildRole::Profile || features.is_empty() {
                continue;
            }
            let mut op = BuildOperation::new(
                OperationKind::EndHoles,
                format!("end_holes:{c}"),
                self.name(c),
            );
            op.features = features;
            op.on = vec![c];
            out.push(op);
        }
    }

    /// The spacing sets and the frames.
    fn sets(&self, out: &mut Vec<BuildOperation>) {
        for (lead, record) in self.records() {
            let set = record.spacing.is_some() && record.role != BuildRole::Mounted;
            if !set && record.framing.is_none() {
                continue;
            }
            let mut op;
            let members;
            if set {
                op = BuildOperation::new(
                    OperationKind::SpacingSet,
                    format!("spacing:{lead}"),
                    self.name(lead),
                );
                members = self.doc.set_members(lead);
                op.parts = self.with_added(&members);
                op.parts
                    .extend(self.with_added(&self.doc.set_fasteners(lead)));
            } else {
                let framing = record.framing.as_ref();
                let text = |key: &str| {
                    framing
                        .and_then(|f| f.get("frame")?.get(key)?.as_str())
                        .map(str::to_owned)
                };
                let lines = self.doc.lines_frame(lead).map(|(_, def)| def.name);
                let kind = if lines.is_some() {
                    OperationKind::LineFrame
                } else {
                    OperationKind::TimberFrame
                };
                op = BuildOperation::new(
                    kind,
                    format!("frame:{lead}"),
                    lines
                        .or_else(|| text("name"))
                        .unwrap_or_else(|| self.name(lead)),
                );
                if kind == OperationKind::TimberFrame {
                    op.detail = text("kind");
                }
                members = self.doc.frame_members(lead);
                op.parts = self.with_added(&members);
                op.parts
                    .extend(self.with_added(&self.doc.frame_fasteners(lead)));
                op.container = self.doc.frame_component(lead);
            }
            op.parts = once_each(op.parts);
            let own: BTreeSet<ComponentUid> = members.into_iter().collect();
            op.features = self.ordered(
                op.parts.iter().flat_map(|c| self.part_features(*c)).chain(
                    self.doc
                        .features()
                        .filter(|e| own.contains(&e.component))
                        .map(|e| e.uid),
                ),
            );
            op.leads = vec![lead];
            out.push(op);
        }
    }

    /// The gear drives: each place of a drive's component, with its members.
    fn gear_drives(&self, out: &mut Vec<BuildOperation>) {
        let a = self.doc.assembly();
        let frames = once_each(self.doc.features().filter_map(|e| match &e.def {
            FeatureDef::Gear(def) if def.drive.is_some() => Some(e.component),
            _ => None,
        }));
        for frame in frames.into_iter().filter(|c| !c.is_root()) {
            for place in a.occurrences_of(frame) {
                let mut op = BuildOperation::new(
                    OperationKind::GearDrive,
                    format!("gear_drive:{}", place.uid),
                    self.name(frame),
                );
                op.parts =
                    once_each(std::iter::once(frame).chain(a.children(frame).map(|o| o.component)));
                op.features = self.ordered(
                    self.doc
                        .features()
                        .filter(|e| op.parts.contains(&e.component))
                        .map(|e| e.uid),
                );
                op.occurrences = vec![place.uid];
                out.push(op);
            }
        }
    }

    /// The names of the parameters a feature's values are written with. A
    /// value that is one parameter's name alone is that parameter, whose own
    /// expression does not name it.
    fn names_used<'e>(&'e self, entry: &'e FeatureEntry) -> impl Iterator<Item = &'e str> {
        let params = self.doc.parameters();
        entry
            .def
            .params()
            .into_iter()
            .filter_map(move |id: ParamId| params.get(id))
            .flat_map(|p| std::iter::once(p.name()).chain(p.expr().references()))
    }

    /// The caseworks: the panels, joints, cuts, pins, planes and hardware
    /// places written with the sizes of a cabinet's, box's or drawer's own
    /// (`Cabinet1_Width`, ...), and the hardware placed on them.
    fn caseworks(&self, out: &mut Vec<BuildOperation>) {
        let doc = self.doc;
        let bases: Vec<String> = doc
            .parameters()
            .iter()
            .filter_map(|p| p.name().strip_suffix("_JointDepth").map(str::to_owned))
            .filter(|base| {
                let number = ["Cabinet", "Box", "Drawer"]
                    .iter()
                    .find_map(|word| base.strip_prefix(word));
                number.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
                    && ["_Width", "_Depth", "_Height", "_Thickness"]
                        .iter()
                        .all(|end| doc.parameters().find(&format!("{base}{end}")).is_some())
            })
            .collect();
        for base in bases {
            let prefix = format!("{base}_");
            let mut own: BTreeSet<FeatureUid> = BTreeSet::new();
            let mut home: Option<ComponentUid> = None;
            let mut occurrences: Vec<OccurrenceUid> = Vec::new();
            for entry in doc.features() {
                if home.is_some_and(|h| h != entry.component) {
                    continue;
                }
                let sized = self.names_used(entry).any(|n| n.starts_with(&prefix));
                let on_own = || {
                    let used = entry.def.references().features;
                    !used.is_empty() && used.iter().any(|f| own.contains(f))
                };
                let panel =
                    matches!(&entry.def, FeatureDef::Box(b) if b.operation == Operation::NewBody);
                let belongs = match &entry.def {
                    FeatureDef::Box(_)
                    | FeatureDef::Cylinder(_)
                    | FeatureDef::ConstructionPlane(_)
                    | FeatureDef::RectangularPattern(_) => sized,
                    FeatureDef::WoodJoint(j) => {
                        own.contains(&j.body.feature) && own.contains(&j.other.feature)
                    }
                    FeatureDef::ConstructionPoint(_) | FeatureDef::JointOrigin(_) => {
                        home.is_some() && on_own()
                    }
                    FeatureDef::Joint(j) => {
                        home.is_some()
                            && matches!(&j.b.geometry,
                                mitcad_model::features::GeomRef::Datum(f) if own.contains(f))
                    }
                    _ => false,
                };
                if !belongs {
                    continue;
                }
                if home.is_none() {
                    // Its first feature is a panel or the plane of one.
                    if !panel && !matches!(entry.def, FeatureDef::ConstructionPlane(_)) {
                        continue;
                    }
                    home = Some(entry.component);
                }
                own.insert(entry.uid);
                if let FeatureDef::Joint(j) = &entry.def {
                    occurrences.extend(j.a.occurrence.0.first());
                }
            }
            let Some(home) = home else {
                continue;
            };
            let a = doc.assembly();
            // Its own component is one that holds nothing else.
            let whole = !home.is_root()
                && doc
                    .features()
                    .filter(|e| e.component == home)
                    .all(|e| own.contains(&e.uid))
                && a.children(home).all(|o| occurrences.contains(&o.uid));
            let first = own.iter().next().copied();
            let name = if home.is_root() || !whole {
                base.clone()
            } else {
                self.name(home)
            };
            let mut op = BuildOperation::new(
                OperationKind::Casework,
                format!(
                    "casework:{}",
                    first.map(|f| f.to_string()).unwrap_or_default()
                ),
                name,
            );
            op.parts = once_each(
                whole.then_some(home).into_iter().chain(
                    occurrences
                        .iter()
                        .filter_map(|o| Some(a.occurrence(*o)?.component)),
                ),
            );
            op.on = if whole { Vec::new() } else { vec![home] };
            op.features = self.ordered(own);
            op.occurrences = once_each(occurrences);
            op.container = whole.then_some(home);
            op.base = Some(prefix);
            out.push(op);
        }
    }

    /// The piping lines: the piping components joined end by end, with the
    /// bolts, nuts and washers in their flanges' holes.
    fn piping_lines(&self, out: &mut Vec<BuildOperation>) {
        let doc = self.doc;
        let a = doc.assembly();
        if a.occurrences.is_empty() {
            return;
        }
        let mut piping: BTreeMap<ComponentUid, bool> = BTreeMap::new();
        let mut members: Vec<OccurrenceUid> = Vec::new();
        for o in &a.occurrences {
            let is = *piping
                .entry(o.component)
                .or_insert_with(|| doc.placed_piping(o.component).is_some());
            if is {
                members.push(o.uid);
            }
        }
        if members.is_empty() {
            return;
        }
        // Each member's line, by the place of its first one.
        let mut line: BTreeMap<OccurrenceUid, usize> =
            members.iter().enumerate().map(|(i, o)| (*o, i)).collect();
        let join = |line: &mut BTreeMap<OccurrenceUid, usize>, a: usize, b: usize| {
            let (to, from) = (a.min(b), a.max(b));
            for at in line.values_mut().filter(|at| **at == from) {
                *at = to;
            }
        };
        let member = |path: &[OccurrenceUid], line: &BTreeMap<OccurrenceUid, usize>| {
            path.iter().find_map(|o| line.get(o).copied())
        };
        let mut bolts: Vec<(OccurrenceUid, OccurrenceUid)> = Vec::new();
        for entry in doc.features() {
            match &entry.def {
                FeatureDef::Joint(j) => {
                    let (x, y) = (
                        member(&j.a.occurrence.0, &line),
                        member(&j.b.occurrence.0, &line),
                    );
                    if let (Some(x), Some(y)) = (x, y) {
                        join(&mut line, x, y);
                    } else if x.is_none()
                        && y.is_some()
                        && j.b.frame_override.is_some_and(|o| o.relative.is_some())
                        && let (Some(bolt), Some(flange)) =
                            (j.a.occurrence.0.first(), j.b.occurrence.0.first())
                    {
                        // In a hole of a flange, as Piping places them.
                        bolts.push((*bolt, *flange));
                    }
                }
                // A pipe that runs to another's end.
                FeatureDef::BoundLength(b) => {
                    if let (Some(x), Some(y)) = (
                        member(&b.from.occurrence.0, &line),
                        member(&b.to.occurrence.0, &line),
                    ) {
                        join(&mut line, x, y);
                    }
                }
                _ => {}
            }
        }
        for (bolt, flange) in bolts {
            if let Some(at) = line.get(&flange).copied() {
                line.insert(bolt, at);
            }
        }
        let mut lines: BTreeMap<usize, Vec<OccurrenceUid>> = BTreeMap::new();
        for (o, at) in line {
            lines.entry(at).or_default().push(o);
        }
        for (at, occurrences) in lines {
            let first = members[at];
            let component = |o: &OccurrenceUid| a.occurrence(*o).map(|o| o.component);
            let mut op = BuildOperation::new(
                OperationKind::PipingLine,
                format!("piping:{first}"),
                component(&first).map(|c| self.name(c)).unwrap_or_default(),
            );
            op.parts = once_each(occurrences.iter().filter_map(component));
            let inside: BTreeSet<OccurrenceUid> = occurrences.iter().copied().collect();
            op.features = self.ordered(
                doc.features()
                    .filter(|e| {
                        matches!(&e.def, FeatureDef::Joint(j)
                            if j.a.occurrence.0.iter().any(|o| inside.contains(o)))
                    })
                    .map(|e| e.uid),
            );
            op.occurrences = occurrences;
            out.push(op);
        }
    }
}

/// The cope of a member's end (end B: true), if it has one.
pub(crate) fn cope_of<K: Kernel>(
    doc: &Document<K>,
    component: ComponentUid,
    end_b: bool,
) -> Option<CopeNow> {
    doc.cope_on(component, if end_b { CapEnd::B } else { CapEnd::A })
}

/// Each once, in the order they first come.
fn once_each<T: PartialEq>(items: impl IntoIterator<Item = T>) -> Vec<T> {
    let mut out: Vec<T> = Vec::new();
    for item in items {
        if !out.contains(&item) {
            out.push(item);
        }
    }
    out
}

/// Whether a cut of the component `c` is one of a joint made without a
/// feature.
fn is_cut_of(way: &JointWay, c: ComponentUid, cut: &PartCut) -> bool {
    match way {
        JointWay::Joinery(junction) => {
            cut.junction.as_ref() == Some(junction) && JOINERY.contains(&cut.kind.as_str())
        }
        JointWay::Panel { panel, into } => {
            (c == *into && cut.with == Some(*panel) && is_panel_joint_cut(cut))
                || (c == *panel && cut.with == Some(*into) && cut.kind == "tongue")
        }
        JointWay::Feature => false,
    }
}

/// Whether a point of a part is in the box a cut takes away.
fn in_cut<K: Kernel>(doc: &Document<K>, cut: &PartCut, point: V3) -> bool {
    let value = |id: ParamId| doc.parameters().value(id).unwrap_or(f64::NAN);
    let from = sub(point, cut.origin.map(value));
    [cut.x, cut.y, cross(cut.x, cut.y)]
        .into_iter()
        .zip(cut.size.map(value))
        .all(|(axis, size)| {
            let along = dot(from, axis);
            along >= -ON_CUT && along <= size + ON_CUT
        })
}

impl<K: Kernel> OperationsBuild<K> for Document<K> {
    fn build_operations(&self) -> Vec<BuildOperation> {
        let reader = Reader { doc: self };
        let mut out = Vec::new();
        reader.connections(&mut out);
        reader.fasteners(&mut out);
        reader.mounts(&mut out);
        reader.wood_joints(&mut out);
        reader.welds(&mut out);
        reader.end_caps(&mut out);
        reader.frame_plates(&mut out);
        reader.ends(&mut out);
        reader.sets(&mut out);
        reader.piping_lines(&mut out);
        reader.caseworks(&mut out);
        reader.gear_drives(&mut out);
        out.sort_by_key(|op| op.kind);
        out
    }

    fn build_operations_at(&self, at: &OperationAt) -> Vec<BuildOperation> {
        let a = self.assembly();
        let within: Vec<ComponentUid> = at
            .path
            .iter()
            .filter_map(|o| a.occurrence(*o).map(|o| o.component))
            .collect();
        let component = within.last().copied();
        // A row or a cell names the thing as a whole, a point a place of it.
        let placed = at.point.is_some() || at.feature.is_some() || at.end_b.is_some();
        let near_end = |c: ComponentUid, end_b: bool| {
            if let Some(own) = at.end_b {
                return own == end_b;
            }
            let (Some(point), Some(info), Some(bounds)) =
                (at.point, self.part_info(c), self.part_bounds(c))
            else {
                return !placed;
            };
            let Some((_, length)) = info.length else {
                return false;
            };
            let section = (bounds.max[0] - bounds.min[0]).max(bounds.max[1] - bounds.min[1]);
            let from = if end_b { length - point[2] } else { point[2] };
            from <= section && from <= length / 2.0
        };
        let joinery_here = |way: &Option<JointWay>| {
            let (Some(c), Some(point)) = (component, at.point) else {
                return false;
            };
            let Some(def) = self.part_info(c).and_then(|i| i.def) else {
                return false;
            };
            def.cuts.iter().any(|cut| {
                way.as_ref().is_some_and(|way| is_cut_of(way, c, cut)) && in_cut(self, cut, point)
            })
        };
        let rank = |op: &BuildOperation| -> Option<u8> {
            let made = at.feature.is_some_and(|f| op.features.contains(&f));
            let part = component.is_some_and(|c| op.parts.contains(&c));
            if op.kind.is_whole() {
                let inside = if op.occurrences.is_empty() {
                    within.iter().any(|c| op.parts.contains(c))
                } else {
                    at.path.iter().any(|o| op.occurrences.contains(o))
                };
                let holds = op.container.is_some_and(|c| within.contains(&c));
                return (made || inside || holds).then_some(3);
            }
            if made || part || joinery_here(&op.way) {
                return Some(0);
            }
            let on = within.iter().any(|c| op.on.contains(c));
            match op.kind {
                OperationKind::Ends => component
                    .is_some_and(|c| {
                        op.ends
                            .iter()
                            .any(|(e, end_b)| *e == c && near_end(c, *end_b))
                    })
                    .then_some(1),
                OperationKind::Mount | OperationKind::Fasteners => on.then_some(2),
                OperationKind::WoodJoint | OperationKind::EndHoles => (on && !placed).then_some(2),
                _ => None,
            }
        };
        let mut found: Vec<(u8, BuildOperation)> = self
            .build_operations()
            .into_iter()
            .filter_map(|op| Some((rank(&op)?, op)))
            .collect();
        found.sort_by_key(|(rank, op)| (*rank, op.kind));
        found.into_iter().map(|(_, op)| op).collect()
    }
}
