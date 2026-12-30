// SPDX-License-Identifier: MIT
//! Mount Component on a flat face (mitcad#6892;
//! `reference/linked-designs.md`, "Mount on a flat face"): where the
//! component goes on any flat face of a solid body, and whose the holes are.
//!
//! The place is that of the middle of the component's mount holes in use
//! (the centre of the rectangle around their centres; the mount face's
//! frame when none is in use): at two distances from two of the face's
//! straight edges, at two distances from a round face's centre or from the
//! face's middle, or on holes that are in the face already. The joint is a
//! rigid one whose origin on the face is a [`JointPlace`], so that the
//! component follows the face, its edges and its holes.
//!
//! The holes go into the component clicked, or, when it is linked, placed
//! more than once or kept by its policy from reading the mounted component,
//! into the assembly: cuts of the BUILD host that machine the occurrence
//! clicked and follow the mounted component ([`HoleHome`]).

use std::collections::BTreeSet;
use std::f64::consts::PI;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::geometry::{cross, dot, inverse, norm, parts, scale, sub, unit};
use crate::mount::{BuildMountInput, round_mm};
use crate::place::{refuse, value_in};
use crate::prelude::*;
use crate::{BuildItem, BuildRole};
use mitcad_model::assembly_cut::MACHINED_NOTE;
use mitcad_model::expr::Unit;
use mitcad_model::features::{
    FeatureDef, FrameOverride, GeomRef, JointOrigin, JointPlace, OccurrencePath, PlaceAt,
    ValueInput,
};
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::internal::joints::{frame, origin_frame, shifted_alignment};
use mitcad_model::kernel::Kernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FaceFit, FaceHole, FrameAt, MOUNT_TOLERANCE, ModelError, TargetFace};

type V2 = [f64; 2];
type V3 = [f64; 3];

/// What a place on a face is measured from when it is no pair of edges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MountCenter {
    /// The middle of the face: the component stays in the middle when the
    /// face changes size.
    Middle,
    /// The centre of a round face's outer circle.
    Circle,
}

/// A mount hole over a hole that is in the face already: the component's
/// hole frame and the hole's rim (a circular edge of the body clicked).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExistingHole {
    pub hole: String,
    pub edge: GeomRef,
}

/// Where the holes go on a component that is placed more than once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HolesIn {
    /// Only the occurrence clicked: cuts of the assembly.
    Occurrence,
    /// The component itself, so all its occurrences.
    All,
}

/// Another edge a place on a face is measured from (mitcad#7709): the
/// component stays where the other fields put it, and its distances and its
/// angle are measured anew from `edge` and one of the references it has.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeasureFrom {
    /// A straight edge of the body clicked.
    pub edge: GeomRef,
    /// The reference it takes the place of, 1 or 2; left out, the one it
    /// runs with most nearly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<u8>,
}

/// The component mounted on: a profile's or any other's, or the BUILD host
/// itself (an empty path).
#[derive(Debug, Clone)]
pub struct MountTarget {
    pub component: ComponentUid,
    pub name: String,
    /// From the BUILD host.
    pub path: Vec<OccurrenceUid>,
    /// From the root of the design.
    pub root_path: Vec<OccurrenceUid>,
    /// From its coordinates into the BUILD host's.
    pub placement: Transform,
}

/// Whose the mount's holes are.
#[derive(Debug, Clone, PartialEq)]
pub struct HoleHome {
    /// Cuts of the BUILD host in the occurrence clicked; else features of
    /// the component clicked.
    pub assembly: bool,
    /// The choice, for a component placed more than once that is not
    /// linked.
    pub choice: Option<HolesIn>,
    /// Why they are made in the assembly without a choice, in words.
    pub note: Option<&'static str>,
}

/// The note of a mount on a component whose policy keeps it from reading
/// others.
pub const MACHINED_BY_POLICY: &str = "Machined in this assembly: the component's design policy \
                                      keeps it from referencing other components.";

/// An edge a distance is measured from: as the design names it, its ends in
/// the BUILD host and the distance.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedEdge {
    pub geometry: GeomRef,
    pub ends: Option<[V3; 2]>,
}

/// A position of the component where all its mount holes in use lie over
/// holes that are in the face already.
#[derive(Debug, Clone, PartialEq)]
pub struct HoleMatch {
    /// Where the middle of the mount holes comes, in the BUILD host.
    pub at: V3,
    /// The component's turn there, radians.
    pub angle: f64,
    pub existing: Vec<ExistingHole>,
    /// The holes' centres in the BUILD host and their diameters.
    pub holes: Vec<(V3, f64)>,
}

/// Where a component goes on a flat face, planned.
#[derive(Debug, Clone)]
pub struct FaceMount {
    /// The face as the joint names it.
    pub geometry: GeomRef,
    /// The place as `build_mount` takes it again: what the record keeps.
    pub place: PlaceAt<ValueInput>,
    pub center: Option<MountCenter>,
    pub existing: Vec<ExistingHole>,
    /// The place's frame in the BUILD host: x the direction Angle starts
    /// from, z out of the face; its origin where the middle of the mount
    /// holes comes (where the first hole comes, on existing holes).
    pub frame: Transform,
    /// Where the middle of the mount holes comes, in the BUILD host.
    pub at: V3,
    /// The face's middle, in the BUILD host.
    pub middle: V3,
    /// The edges the distances are measured from.
    pub edges: Vec<PlacedEdge>,
    /// The point they are measured from without edges, in the BUILD host.
    pub from: Option<V3>,
    pub distances: [f64; 2],
    pub angle: f64,
    pub matches: Vec<HoleMatch>,
    /// The features the joint's references on the face need before it.
    pub reads: BTreeSet<FeatureUid>,
}

/// What [`plan_on_face`] gives the mount's plan.
pub(crate) struct PlannedOnFace<S> {
    pub mount: FaceMount,
    pub face: TargetFace<S>,
    /// The joint's origin on the component, its path below the component.
    pub a: JointOrigin,
    pub b: JointOrigin,
    pub joint_place: JointPlace<ValueInput>,
    pub angle: Option<ValueInput>,
    /// The component's placement in the BUILD host.
    pub placement: Transform,
}

/// The component mounted, as planning on a face sees it.
pub(crate) struct Mounting<'a> {
    pub face: &'a FrameAt,
    pub holes: &'a [&'a FrameAt],
    pub lift: f64,
    /// The first feature its mount made, when it is mounted already: the
    /// face is read as it was before that.
    pub before: Option<FeatureUid>,
}

impl MountTarget {
    /// The component at `path` from the BUILD host.
    pub(crate) fn at<K: Kernel>(
        doc: &Document<K>,
        path: &[OccurrenceUid],
    ) -> Result<Self, ModelError> {
        let a = doc.assembly();
        let host = doc.build_host();
        let component =
            mitcad_model::internal::joints::path_component(a, host, path).map_err(refuse)?;
        let mut root_path =
            mitcad_model::internal::links::first_path(a, host, None).map_err(refuse)?;
        root_path.extend(path.iter().copied());
        Ok(Self {
            component,
            name: a.name(component),
            path: path.to_vec(),
            root_path,
            placement: doc.path_transform(path),
        })
    }

    /// Refused in words when the component `mounted` cannot be mounted on
    /// it: it is that component, a part of it, or holds it.
    pub(crate) fn check<K: Kernel>(
        &self,
        doc: &Document<K>,
        mounted: ComponentUid,
    ) -> Result<(), ModelError> {
        let a = doc.assembly();
        let within = self
            .path
            .iter()
            .filter_map(|o| a.occurrence(*o))
            .any(|o| o.component == mounted);
        if self.component == mounted || within {
            return Err(refuse(
                "a component is not mounted on itself: click a face of another component",
            ));
        }
        if self.component != doc.build_host() && a.contains(self.component, mounted) {
            return Err(refuse(
                "the component clicked holds the one being mounted: click a face of another \
                 component",
            ));
        }
        Ok(())
    }

    /// Whether the component is linked, or inside a linked one.
    fn linked<K: Kernel>(&self, doc: &Document<K>) -> bool {
        self.components(doc).any(|c| {
            doc.assembly()
                .component(c)
                .is_some_and(|c| c.link.is_some())
        })
    }

    /// Whether the component, or one it is in below the BUILD host, is
    /// placed more than once.
    fn shared<K: Kernel>(&self, doc: &Document<K>) -> bool {
        self.components(doc)
            .any(|c| doc.assembly().occurrences_of(c).count() > 1)
    }

    fn components<'a, K: Kernel>(
        &'a self,
        doc: &'a Document<K>,
    ) -> impl Iterator<Item = ComponentUid> + 'a {
        self.path
            .iter()
            .filter_map(|o| doc.assembly().occurrence(*o))
            .map(|o| o.component)
    }
}

/// Whose the holes of `component`'s mount on `target` are: of a linked
/// component the assembly's; of one placed more than once as `asked`, else
/// as the mount has them now, else the clicked occurrence's; of a component
/// that may not read others the assembly's; else the component's own.
pub(crate) fn hole_home<K: Kernel>(
    doc: &Document<K>,
    target: &MountTarget,
    component: ComponentUid,
    asked: Option<HolesIn>,
) -> HoleHome {
    if target.linked(doc) {
        return HoleHome {
            assembly: true,
            choice: None,
            note: Some(MACHINED_NOTE),
        };
    }
    let reads = doc.assembly().policy(target.component).reference_others;
    let by_policy = HoleHome {
        assembly: true,
        choice: None,
        note: Some(MACHINED_BY_POLICY),
    };
    if target.shared(doc) {
        if !reads {
            return by_policy;
        }
        // A mount from before the choice keeps its holes where they are.
        let own = || {
            let record = doc
                .assembly()
                .component(component)
                .and_then(|c| c.build.as_ref())
                .filter(|r| r.role == BuildRole::Mounted)?;
            record
                .adds
                .iter()
                .any(|item| {
                    matches!(item, BuildItem::Feature(f)
                    if doc.feature(*f).is_some_and(|e| {
                        e.component == target.component
                            && matches!(e.def, FeatureDef::Hole(_))
                    }))
                })
                .then_some(HolesIn::All)
        };
        let choice = asked.or_else(own).unwrap_or(HolesIn::Occurrence);
        return HoleHome {
            assembly: choice == HolesIn::Occurrence,
            choice: Some(choice),
            note: None,
        };
    }
    if !reads {
        return by_policy;
    }
    HoleHome {
        assembly: false,
        choice: None,
        note: None,
    }
}

fn origin(path: &[OccurrenceUid], geometry: GeomRef) -> JointOrigin {
    JointOrigin {
        occurrence: OccurrencePath(path.to_vec()),
        geometry,
        direction: None,
        frame_override: None,
    }
}

/// The features a reference on a body names.
fn makers(geometry: &GeomRef, out: &mut BTreeSet<FeatureUid>) {
    match geometry {
        GeomRef::Face { body, face } => {
            out.insert(body.feature);
            out.insert(face.feature);
        }
        GeomRef::Edge { body, edge } => {
            out.insert(body.feature);
            out.extend(edge.features());
        }
        _ => {}
    }
}

/// How a component's mount holes lie on the face, seen from outside it:
/// `spots` their centres, `middle` the centre of the rectangle around them.
struct Spots {
    spots: Vec<V2>,
    middle: V2,
}

impl Spots {
    /// The component lies face down: its face frame's y runs the other way
    /// on the face.
    fn of(face: &FrameAt, holes: &[&FrameAt]) -> Self {
        let to_face = inverse(&face.at);
        let spots: Vec<V2> = holes
            .iter()
            .map(|h| {
                let p = to_face.apply_point(h.at.translation);
                [p[0], -p[1]]
            })
            .collect();
        let middle = std::array::from_fn(|i| {
            let low = spots.iter().map(|s| s[i]).fold(f64::INFINITY, f64::min);
            let high = spots.iter().map(|s| s[i]).fold(f64::NEG_INFINITY, f64::max);
            if spots.is_empty() {
                0.0
            } else {
                (low + high) / 2.0
            }
        });
        Self { spots, middle }
    }
}

fn turned(p: V2, angle: f64) -> V2 {
    let (s, c) = angle.sin_cos();
    [c * p[0] - s * p[1], s * p[0] + c * p[1]]
}

fn gap(a: V2, b: V2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// A position of the mount holes over holes of the face.
struct Pose {
    /// The hole of the face under each mount hole.
    under: Vec<usize>,
    /// The two mount holes that fix it: the second None for one hole.
    by: (usize, Option<usize>),
    at: V2,
    turn: f64,
}

/// Every position in which each of `mount`'s holes lies over one of
/// `holes`, their axes within [`MOUNT_TOLERANCE`]; `turn` the turn of a
/// component with one hole, which can be turned freely on it.
fn poses(mount: &Spots, holes: &[V2], turn: f64) -> Vec<Pose> {
    let spots = &mount.spots;
    let Some(first) = spots.first() else {
        return Vec::new();
    };
    // The hole farthest from the first fixes the turn best.
    let far = (1..spots.len())
        .max_by(|a, b| gap(*first, spots[*a]).total_cmp(&gap(*first, spots[*b])))
        .filter(|k| gap(*first, spots[*k]) > 10.0 * MOUNT_TOLERANCE);
    let place = |a: V2, turn: f64| {
        let back = turned(*first, turn);
        move |p: V2| {
            let q = turned(p, turn);
            [a[0] + q[0] - back[0], a[1] + q[1] - back[1]]
        }
    };
    let mut out: Vec<Pose> = Vec::new();
    let mut take = |a: usize, turn: f64| {
        let put = place(holes[a], turn);
        let under: Option<Vec<usize>> = spots
            .iter()
            .map(|s| {
                let at = put(*s);
                (0..holes.len()).find(|k| gap(holes[*k], at) <= MOUNT_TOLERANCE)
            })
            .collect();
        if let Some(under) = under {
            out.push(Pose {
                under,
                by: (0, far),
                at: put(mount.middle),
                turn,
            });
        }
    };
    let Some(far) = far else {
        for a in 0..holes.len() {
            take(a, turn);
        }
        return out;
    };
    let apart = gap(*first, spots[far]);
    let own = (spots[far][1] - first[1]).atan2(spots[far][0] - first[0]);
    for a in 0..holes.len() {
        for b in 0..holes.len() {
            if a == b || (gap(holes[a], holes[b]) - apart).abs() > 2.0 * MOUNT_TOLERANCE {
                continue;
            }
            let along = (holes[b][1] - holes[a][1]).atan2(holes[b][0] - holes[a][0]);
            take(a, along - own);
        }
    }
    out
}

/// A turn between -180 (left out) and 180 degrees.
fn half_turn(angle: f64) -> f64 {
    let a = angle.rem_euclid(2.0 * PI);
    if a > PI + 1e-12 { a - 2.0 * PI } else { a }
}

/// An edge as the face has it: one clicked on a piece an assembly cut left
/// of the body is the body's own edge of that name.
fn edge_of_face<S>(face: &TargetFace<S>, geometry: &GeomRef) -> GeomRef {
    let GeomRef::Edge { edge, .. } = geometry else {
        return geometry.clone();
    };
    face.edges
        .iter()
        .map(|e| &e.geometry)
        .find(|g| matches!(g, GeomRef::Edge { edge: own, .. } if own == edge))
        .unwrap_or(geometry)
        .clone()
}

/// How far the point `at` of the face (in its component's coordinates) lies
/// from two edges, as the joint's place measures it, and how square they are
/// to each other (the sine of the angle between them). Refused in words for
/// parallel edges.
fn from_edges<K: Kernel>(
    doc: &Document<K>,
    target: &MountTarget,
    face: &TargetFace<K::Shape>,
    [edge1, edge2]: &[GeomRef; 2],
    at: V3,
) -> Result<([f64; 2], f64), ModelError> {
    let place = JointPlace::<ValueInput> {
        edge1: Some(origin(&target.path, edge1.clone())),
        edge2: Some(origin(&target.path, edge2.clone())),
        center: None,
        distance1: None,
        distance2: None,
        align: None,
        toward: None,
    };
    place
        .distances_of(
            &frame(face.middle, face.along, face.normal),
            at,
            &|o: &JointOrigin| origin_frame(&mut doc.resolver(), &o.geometry),
        )
        .map_err(refuse)
}

/// The fields of `input` measured from the edge `by` names
/// ([`MeasureFrom`]): the component where it is, its distances from that
/// edge and the reference that stays, its turn as its angle. A component on
/// the face's middle, a round face's centre or existing holes has the two
/// edges nearest to it for its references.
fn measured_anew<K: Kernel>(
    doc: &Document<K>,
    input: &BuildMountInput,
    by: &MeasureFrom,
    target: &MountTarget,
    pick: &GeomRef,
    mounting: &Mounting<'_>,
) -> Result<BuildMountInput, ModelError> {
    let row = match by.reference {
        None => None,
        Some(1) => Some(0),
        Some(2) => Some(1),
        Some(_) => return Err(refuse("measure_from: reference is 1 or 2")),
    };
    if !matches!(by.edge, GeomRef::Edge { .. }) {
        return Err(refuse("measure_from: edge is a straight edge of the face"));
    }
    let mut fields = input.clone();
    fields.measure_from = None;
    let now = plan_on_face(doc, &fields, target, pick, mounting)?;
    let at = inverse(&target.placement).apply_point(now.mount.at);
    let was = match now.mount.edges.as_slice() {
        [first, second] => [first.geometry.clone(), second.geometry.clone()],
        _ => {
            nearest_edges(&now.face, at)
                .ok_or_else(|| refuse("the face has no two straight edges to measure from"))?
                .0
        }
    };
    let picked = edge_of_face(&now.face, &by.edge);
    // The edge as reference `row`, the reference `kept` as the other.
    let measured = |row: usize, kept: usize| {
        let mut edges = [was[kept].clone(), was[kept].clone()];
        edges[row] = picked.clone();
        from_edges(doc, target, &now.face, &edges, at)
            .map(|(distances, square)| (edges, distances, square))
    };
    let (edges, distances, _) = match row {
        // Along the other reference: beside the one it takes the place of.
        Some(row) => measured(row, 1 - row).or_else(|_| measured(row, row))?,
        // It runs most nearly with the one it is least square to.
        None => match (measured(0, 1), measured(1, 0)) {
            (Ok(first), Ok(second)) => {
                if second.2 > first.2 + 1e-9 {
                    second
                } else {
                    first
                }
            }
            (Ok(one), Err(_)) | (Err(_), Ok(one)) => one,
            (Err(e), Err(_)) => return Err(e),
        },
    };
    let [edge1, edge2] = edges.map(Some);
    let [offset1, offset2] = distances.map(|d| Some(ValueInput::Number(round_mm(d))));
    fields.place = Some(PlaceAt {
        edge1,
        offset1,
        edge2,
        offset2,
        // Off the holes that gave its turn it keeps that turn.
        angle: now.mount.place.angle.clone().or_else(|| {
            (now.mount.angle.abs() > 1e-9).then_some(ValueInput::Number(now.mount.angle))
        }),
        ..PlaceAt::default()
    });
    fields.center = None;
    fields.existing = None;
    Ok(fields)
}

/// Plans the component of `input` on the flat face `pick` of `target` (see
/// the module documentation).
pub(crate) fn plan_on_face<K: Kernel>(
    doc: &Document<K>,
    input: &BuildMountInput,
    target: &MountTarget,
    pick: &GeomRef,
    mounting: &Mounting<'_>,
) -> Result<PlannedOnFace<K::Shape>, ModelError> {
    if let Some(by) = &input.measure_from {
        let fields = measured_anew(doc, input, by, target, pick, mounting)?;
        return plan_on_face(doc, &fields, target, pick, mounting);
    }
    // A body made after the mount being edited: as it is now.
    let read = |before| doc.target_face(target.component, &target.root_path, pick, before);
    let face = match read(mounting.before) {
        Err(_) if mounting.before.is_some() => read(None)?,
        read => read?,
    };
    let given = input.place.clone().unwrap_or_default();
    check_place(&given)?;
    let angle = match &given.angle {
        Some(v) => value_in(doc, v, Unit::DEG)?,
        None => 0.0,
    };
    let lift = mounting.lift;
    let spots = Spots::of(mounting.face, mounting.holes);
    let on = |geometry: &GeomRef| origin(&target.path, geometry.clone());
    let named = |o: &JointOrigin| origin_frame(&mut doc.resolver(), &o.geometry);
    let face_frame = frame(face.middle, face.along, face.normal);
    let empty = JointPlace::<ValueInput> {
        edge1: None,
        edge2: None,
        center: None,
        distance1: None,
        distance2: None,
        align: face.align.as_ref().map(on),
        toward: None,
    };
    // The face's middle with x along its longest straight edge.
    let base = empty
        .frame_on(&face_frame, [0.0; 2], &named)
        .map_err(refuse)?;
    let to_base = inverse(&base);
    let flat = |p: V3| -> V2 {
        let q = to_base.apply_point(p);
        [q[0], q[1]]
    };
    let lifted = |p: V2| {
        target
            .placement
            .apply_point(base.apply_point([p[0], p[1], 0.0]))
    };

    // Where it can go on the holes that are there.
    let there: Vec<V2> = face.holes.iter().map(|h| flat(h.centre)).collect();
    let found = poses(&spots, &there, angle);
    let as_existing = |pose: &Pose| -> Vec<ExistingHole> {
        let mut order: Vec<usize> = vec![pose.by.0];
        order.extend(pose.by.1);
        order.extend(
            (0..pose.under.len())
                .filter(|k| !order.contains(k))
                .collect::<Vec<_>>(),
        );
        order
            .into_iter()
            .filter_map(|k| {
                Some(ExistingHole {
                    hole: mounting.holes[k].frame.spec.name.clone(),
                    edge: face.holes[pose.under[k]].rim.clone()?,
                })
            })
            .collect()
    };
    // Only where the holes that fix it can be named.
    let fixed = |pose: &&Pose| {
        let has = |k: usize| face.holes[pose.under[k]].rim.is_some();
        has(pose.by.0) && pose.by.1.is_none_or(has)
    };
    let mut matches: Vec<(V2, HoleMatch)> = found
        .iter()
        .filter(fixed)
        .map(|pose| {
            (
                pose.at,
                HoleMatch {
                    at: lifted(pose.at),
                    angle: half_turn(pose.turn),
                    existing: as_existing(pose),
                    holes: pose
                        .under
                        .iter()
                        .map(|k| {
                            let hole = &face.holes[*k];
                            (target.placement.apply_point(hole.centre), hole.diameter)
                        })
                        .collect(),
                },
            )
        })
        .collect();
    let clicked: Option<V3> = input
        .at
        .point
        .map(|p| inverse(&target.placement).apply_point(p));
    let click: Option<V2> = clicked.map(flat);
    // The nearest to the pointer first, of several turns there the one
    // nearest the turn the component has.
    if let Some(click) = click {
        matches.sort_by(|(p, a), (q, b)| {
            let far = |x: &V2| (gap(*x, click) * 1000.0).round();
            let off = |m: &HoleMatch| half_turn(m.angle - angle).abs();
            far(p).total_cmp(&far(q)).then(off(a).total_cmp(&off(b)))
        });
    }

    // What the place is measured from.
    #[allow(clippy::large_enum_variant)]
    enum Way {
        Edges([GeomRef; 2], [ValueInput; 2]),
        Center(MountCenter, [Option<ValueInput>; 2]),
        Existing(Vec<ExistingHole>),
    }
    let number = |v: f64| ValueInput::Number(round_mm(v));
    let some = |v: f64| (v.abs() > 1e-6).then(|| number(v));
    // A point of the face from the straight edges nearest to it, else from
    // a round face's centre, else from its middle.
    let measured = |p: V2| -> Way {
        let at = base.apply_point([p[0], p[1], 0.0]);
        if let Some((edges, distances)) = nearest_edges(&face, at) {
            return Way::Edges(edges, distances.map(number));
        }
        let (center, from) = match &face.circle {
            Some((_, centre, _)) => (MountCenter::Circle, flat(*centre)),
            None => (MountCenter::Middle, [0.0; 2]),
        };
        Way::Center(center, [some(p[0] - from[0]), some(p[1] - from[1])])
    };
    let way = if let Some(existing) = input.existing.as_ref().filter(|e| !e.is_empty()) {
        // A replacement's mount holes have names of their own: it goes over
        // the same hole, turned as near to how it was as its holes allow.
        let named_here = |hole: &ExistingHole| {
            mounting
                .holes
                .iter()
                .any(|h| h.frame.spec.name == hole.hole)
        };
        let again = if existing.iter().take(2).all(named_here) {
            None
        } else {
            matches
                .iter()
                .map(|(_, m)| m)
                .filter(|m| m.existing.iter().any(|e| e.edge == existing[0].edge))
                .min_by(|a, b| {
                    let off = |m: &HoleMatch| half_turn(m.angle - angle).abs();
                    off(a).total_cmp(&off(b))
                })
                .map(|m| m.existing.clone())
        };
        Way::Existing(again.unwrap_or_else(|| existing.clone()))
    } else if let (Some(edge1), Some(edge2)) = (&given.edge1, &given.edge2) {
        let edges = [edge1, edge2].map(|e| edge_of_face(&face, e));
        let distances = match (&given.offset1, &given.offset2, clicked) {
            // Neither distance given: those of the click (mitcad#7709).
            (None, None, Some(at)) => from_edges(doc, target, &face, &edges, at)?.0.map(number),
            (first, second, _) => {
                [first, second].map(|v| v.clone().unwrap_or(ValueInput::Number(0.0)))
            }
        };
        Way::Edges(edges, distances)
    } else if let Some(center) = input.center {
        if center == MountCenter::Circle && face.circle.is_none() {
            return Err(refuse(
                "the face is not round: measure from its edges or its middle",
            ));
        }
        Way::Center(center, [given.offset1.clone(), given.offset2.clone()])
    } else if let Some(p) = click {
        let snap = input.at.snap.filter(|s| s.is_finite() && *s > 0.0);
        let near = |q: V2| snap.is_some_and(|s| gap(p, q) <= s);
        match matches.first() {
            Some((q, best)) if near(*q) => Way::Existing(best.existing.clone()),
            _ if near([0.0; 2]) => Way::Center(MountCenter::Middle, [None, None]),
            _ => measured(p),
        }
    } else {
        return Err(refuse("click where the component goes on the face"));
    };

    let numbers = |values: [&Option<ValueInput>; 2]| -> Result<[f64; 2], ModelError> {
        let mut out = [0.0; 2];
        for (k, value) in values.into_iter().enumerate() {
            if let Some(v) = value {
                out[k] = value_in(doc, v, Unit::MM)?;
            }
        }
        Ok(out)
    };
    let mut place = empty;
    let mut record = PlaceAt::<ValueInput> {
        angle: given.angle.clone(),
        ..PlaceAt::default()
    };
    let mut center = None;
    let mut existing = Vec::new();
    let mut edges = Vec::new();
    let mut from = None;
    let mut turn = angle;
    // The component's frame the joint holds, its place in the component and
    // its path there: the face's, moved to the middle of the holes.
    let [u, v] = spots.middle;
    let moved = |shift: V2| {
        let shift = [shift[0], -shift[1], 0.0];
        let mut a = origin(
            &mounting.face.frame.path,
            GeomRef::Datum(mounting.face.frame.feature),
        );
        a.frame_override = (norm(shift) > 1e-9).then(|| FrameOverride {
            shift: Some(shift),
            ..FrameOverride::default()
        });
        (a, mounting.face.at.after(&Transform::translation(shift)))
    };
    let (mut a, mut a_at) = moved([u, v]);
    let mut joint_angle = given.angle.clone();
    let distances = match way {
        Way::Edges(named_edges, values) => {
            let [value1, value2] = values.map(Some);
            place.edge1 = Some(on(&named_edges[0]));
            place.edge2 = Some(on(&named_edges[1]));
            place.distance1 = value1.clone();
            place.distance2 = value2.clone();
            let [edge1, edge2] = named_edges;
            for geometry in [&edge1, &edge2] {
                edges.push(PlacedEdge {
                    geometry: geometry.clone(),
                    ends: face
                        .edges
                        .iter()
                        .find(|e| e.geometry == *geometry)
                        .map(|e| [e.start, e.end].map(|p| target.placement.apply_point(p))),
                });
            }
            record.edge1 = Some(edge1);
            record.edge2 = Some(edge2);
            record.offset1 = value1;
            record.offset2 = value2;
            numbers([&place.distance1, &place.distance2])?
        }
        Way::Center(of, [value1, value2]) => {
            center = Some(of);
            let at = match (of, &face.circle) {
                (MountCenter::Circle, Some((edge, centre, _))) => {
                    place.center = Some(on(edge));
                    *centre
                }
                _ => face.middle,
            };
            from = Some(target.placement.apply_point(at));
            place.distance1 = value1.clone();
            place.distance2 = value2.clone();
            record.offset1 = value1;
            record.offset2 = value2;
            numbers([&place.distance1, &place.distance2])?
        }
        Way::Existing(asked) => {
            // The mount hole and the hole of the face of each.
            // (The first two fix the component; the others only say which
            // holes it lies over.)
            let mut pairs: Vec<(usize, usize, &ExistingHole)> = Vec::new();
            for (n, hole) in asked.iter().enumerate() {
                let own = mounting
                    .holes
                    .iter()
                    .position(|h| h.frame.spec.name == hole.hole);
                let under = hole_of_rim(doc, &face, &hole.edge);
                match (own, under) {
                    (Some(k), Some(i)) => pairs.push((k, i, hole)),
                    (_, None) if n < 2 => {
                        return Err(refuse(
                            "an existing hole the component is placed on is gone: place the \
                             component again",
                        ));
                    }
                    (None, _) if n < 2 => {
                        return Err(refuse(
                            "a mount hole placed on an existing hole is no longer used: place \
                             the component again",
                        ));
                    }
                    _ => {}
                }
            }
            let (k, i, first) = pairs[0];
            place.center = Some(on(&first.edge));
            let second = pairs[1..]
                .iter()
                .find(|(j, _, _)| gap(spots.spots[k], spots.spots[*j]) > 10.0 * MOUNT_TOLERANCE);
            let mut own_turn = angle;
            if let Some((j, n, other)) = second {
                // Turned onto the second hole: no angle of its own.
                place.align = None;
                place.toward = Some(on(&other.edge));
                let (p, q) = (spots.spots[k], spots.spots[*j]);
                own_turn = -(q[1] - p[1]).atan2(q[0] - p[0]);
                let (h, g) = (there[i], there[*n]);
                turn = (g[1] - h[1]).atan2(g[0] - h[0]) + own_turn;
                joint_angle = Some(ValueInput::Number(own_turn));
                record.angle = None;
            }
            // The component's hole frame there when it lies in the mount
            // face, so that the joint follows the hole; else the face's
            // frame moved to the hole.
            let hole = mounting.holes[k];
            let local = inverse(&mounting.face.at).after(&hole.at);
            let [o, x, _, z] = parts(&local);
            let aside = -x[1].atan2(x[0]);
            let live = matches!(joint_angle, None | Some(ValueInput::Number(_)));
            if o[2].abs() <= 1e-6 && z[2] > 1.0 - 1e-9 && (aside.abs() <= 1e-9 || live) {
                a = origin(&hole.frame.path, GeomRef::Datum(hole.frame.feature));
                a_at = hole.at;
                if aside.abs() > 1e-9 {
                    own_turn += aside;
                    joint_angle = Some(ValueInput::Number(own_turn));
                }
            } else {
                (a, a_at) = moved(spots.spots[k]);
            }
            existing = asked;
            [0.0; 2]
        }
    };
    let on_face = place
        .frame_on(&face_frame, distances, &named)
        .map_err(refuse)?;
    let joint_turn = match &joint_angle {
        Some(v) => value_in(doc, v, Unit::DEG)?,
        None => 0.0,
    };
    let in_target = on_face
        .after(&shifted_alignment(joint_turn, [0.0, 0.0, lift], true))
        .after(&inverse(&a_at));
    let placement = target.placement.after(&in_target);
    let middle = in_target.apply_point(mounting.face.at.apply_point([u, -v, 0.0]));
    let at = sub(
        middle,
        scale(face.normal, dot(sub(middle, face.middle), face.normal)),
    );
    let b = on(&face.geometry);
    let mut reads = BTreeSet::new();
    makers(&face.geometry, &mut reads);
    for (_, o) in place.rows() {
        makers(&o.geometry, &mut reads);
    }
    Ok(PlannedOnFace {
        mount: FaceMount {
            geometry: face.geometry.clone(),
            place: record,
            center,
            existing,
            frame: target.placement.after(&on_face),
            at: target.placement.apply_point(at),
            middle: target.placement.apply_point(face.middle),
            edges,
            from,
            distances,
            angle: half_turn(turn),
            matches: matches.into_iter().map(|(_, m)| m).collect(),
            reads,
        },
        face,
        a,
        b,
        joint_place: place,
        angle: joint_angle.filter(|v| !matches!(v, ValueInput::Number(n) if n.abs() <= 1e-12)),
        placement,
    })
}

/// A place on a face takes its edges, its distances and the angle: what a
/// placement by an axis or a point has is refused.
fn check_place(place: &PlaceAt<ValueInput>) -> Result<(), ModelError> {
    if place.axis.is_some() || place.point.is_some() || place.plane.is_some() {
        return Err(refuse(
            "a component is mounted on a face: place takes edges, distances and an angle",
        ));
    }
    if place.offset.is_some() || place.flip || place.align.is_some() || place.align_side.is_some() {
        return Err(refuse(
            "a mounted component lies on the face: place takes no offset, flip or alignment",
        ));
    }
    if place.edge1.is_some() != place.edge2.is_some() {
        return Err(refuse(
            "a place on a face is measured from two of its edges: give both",
        ));
    }
    Ok(())
}

/// The hole of the face whose rim `edge` is.
fn hole_of_rim<K: Kernel>(
    doc: &Document<K>,
    face: &TargetFace<K::Shape>,
    edge: &GeomRef,
) -> Option<usize> {
    if let Some(k) = face.holes.iter().position(|h| h.rim.as_ref() == Some(edge)) {
        return Some(k);
    }
    // Another edge of the same hole, or its rim under another name.
    let at = origin_frame(&mut doc.resolver(), edge).ok()?.translation;
    face.holes.iter().position(|h| {
        let off = sub(at, h.centre);
        norm(sub(off, scale(face.normal, dot(off, face.normal)))) <= MOUNT_TOLERANCE
    })
}

/// The unit vector on the face square to the line through `a` and `b`, to
/// the side the face's middle is on: along it the distance is measured.
fn inward(normal: V3, middle: V3, a: V3, b: V3) -> Option<V3> {
    let along = unit(sub(b, a))?;
    let across = cross(normal, along);
    Some(if dot(sub(middle, a), across) < 0.0 {
        scale(across, -1.0)
    } else {
        across
    })
}

/// The two straight edges of the face nearest to `at` that are not
/// parallel, and its distances from their lines.
fn nearest_edges<S>(face: &TargetFace<S>, at: V3) -> Option<([GeomRef; 2], [f64; 2])> {
    let mut near: Vec<(f64, &mitcad_model::FaceEdge, V3)> = face
        .edges
        .iter()
        .filter_map(|edge| {
            let run = sub(edge.end, edge.start);
            let along = dot(sub(at, edge.start), run) / dot(run, run);
            let foot = crate::geometry::add(edge.start, scale(run, along.clamp(0.0, 1.0)));
            let across = inward(face.normal, face.middle, edge.start, edge.end)?;
            Some((norm(sub(at, foot)), edge, across))
        })
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (_, first, across) = near.first()?;
    let (_, second, other) = near
        .iter()
        .find(|(_, _, other)| dot(*other, *across).abs() < 0.999)?;
    let distance = |edge: &mitcad_model::FaceEdge, across: V3| dot(sub(at, edge.start), across);
    Some((
        [first.geometry.clone(), second.geometry.clone()],
        [distance(first, *across), distance(second, *other)],
    ))
}

/// The middle of the rectangle around `points` on the plane of `frame`,
/// along its axes; its origin without points.
pub(crate) fn holes_middle(frame: &Transform, points: &[V3]) -> V3 {
    let to_frame = inverse(frame);
    let flat: Vec<V3> = points.iter().map(|p| to_frame.apply_point(*p)).collect();
    if flat.is_empty() {
        return frame.translation;
    }
    let middle = |i: usize| {
        let low = flat.iter().map(|p| p[i]).fold(f64::INFINITY, f64::min);
        let high = flat.iter().map(|p| p[i]).fold(f64::NEG_INFINITY, f64::max);
        (low + high) / 2.0
    };
    frame.apply_point([middle(0), middle(1), 0.0])
}

/// The hole of the face a mount hole with its axis at `centre` lies over.
pub(crate) fn hole_under(holes: &[FaceHole], centre: V3) -> Option<&FaceHole> {
    holes
        .iter()
        .find(|h| norm(sub(h.centre, centre)) <= MOUNT_TOLERANCE)
}

/// The way a mount's copies go on a face, in the BUILD host: along its first
/// reference edge, away from the second reference; from the middle, a
/// round face's centre or existing holes along the direction Angle starts
/// from. With how much the distance from the second reference grows for
/// each mm of it.
pub(crate) fn copies_run(mount: &FaceMount) -> (V3, Option<f64>) {
    let along = parts(&mount.frame)[1];
    let ends = [0, 1].map(|i| mount.edges.get(i).and_then(|e| e.ends));
    let Some([a, b]) = ends[0] else {
        return (along, None);
    };
    let run = unit(sub(b, a)).unwrap_or(along);
    let Some([c, d]) = ends[1] else {
        return (run, None);
    };
    let normal = parts(&mount.frame)[3];
    let away = inward(normal, mount.middle, c, d).unwrap_or(run);
    let grows = dot(run, away);
    if grows < 0.0 {
        (scale(run, -1.0), Some(-grows))
    } else {
        (run, Some(grows))
    }
}

/// The flat face of `target` a pattern's copy lands on: `frame` the copy's
/// mount face in the BUILD host (its z into the material) and `spots` where
/// its holes come, `lift` off the face. None when it lies on none.
pub(crate) fn landing_face<K: Kernel>(
    doc: &Document<K>,
    target: &MountTarget,
    frame: &Transform,
    spots: &[V3],
    (lift, tolerance): (f64, f64),
) -> Option<GeomRef> {
    let local = inverse(&target.placement).after(frame);
    let [at, _, _, into] = parts(&local);
    let kernel = doc.kernel();
    let to_target = inverse(&target.placement);
    for (body, _, shape) in doc.occurrence_bodies(target.component, &target.root_path, None) {
        for info in kernel.faces(&shape).unwrap_or_default() {
            let Some(name) = info
                .names
                .first()
                .and_then(|n| n.parse::<mitcad_model::topo::FaceName>().ok())
            else {
                continue;
            };
            let Ok(plane) = kernel.face_plane(&shape, &name) else {
                continue;
            };
            let Some(normal) = unit(plane.normal) else {
                continue;
            };
            if dot(normal, into) > -1.0 + 1e-6
                || (dot(sub(at, plane.origin), normal) - lift).abs() > tolerance
            {
                continue;
            }
            let pick = GeomRef::Face { body, face: name };
            let Ok(face) = doc.target_face(target.component, &target.root_path, &pick, None) else {
                continue;
            };
            let on = spots.iter().any(|p| {
                let p = to_target.apply_point(*p);
                let p = sub(p, scale(normal, dot(sub(p, face.middle), normal)));
                hole_under(&face.holes, p).is_some()
                    || doc.face_fit(&face, p, None) != FaceFit::NoMaterial
            });
            if on {
                return Some(pick);
            }
        }
    }
    None
}

/// The fields of copy `k` of a mount on a face (`Count` and `Spacing`): the
/// first's (`input` planned as `mount`), `step` mm further along its first
/// reference edge for each copy, away from the second reference; from the
/// face's middle or a round face's centre along the direction Angle starts
/// from.
pub(crate) fn copy_on_face(
    input: &BuildMountInput,
    mount: &FaceMount,
    (step, k): (f64, u32),
) -> BuildMountInput {
    let mut fields = input.clone();
    fields.repeat = None;
    fields.copy = false;
    fields.measure_from = None;
    fields.at.point = None;
    fields.at.snap = None;
    fields.at.geometry = Some(mount.geometry.clone());
    let by = step * f64::from(k);
    let mut place = mount.place.clone();
    let (run, grows) = copies_run(mount);
    if mount.existing.is_empty() && mount.edges.is_empty() {
        place.offset1 = Some(ValueInput::Number(round_mm(mount.distances[0] + by)));
    } else if let Some(grows) = grows {
        // Along Reference 1: its distance stays, the other grows by what
        // the way along it is square to Reference 2.
        place.offset2 = Some(ValueInput::Number(round_mm(
            mount.distances[1] + by * grows,
        )));
    } else {
        // From existing holes, or from edges that are none of the face's:
        // by the point.
        fields.at.point = Some(crate::geometry::add(mount.at, scale(run, by)));
        place =
            PlaceAt {
                angle: mount.place.angle.clone().or_else(|| {
                    (mount.angle.abs() > 1e-9).then_some(ValueInput::Number(mount.angle))
                }),
                ..PlaceAt::default()
            };
        fields.center = None;
    }
    fields.existing = None;
    if fields.at.point.is_none() {
        fields.center = mount.center;
    }
    fields.place = Some(place);
    fields
}

/// The record's fields of a mount on a face over those of its input.
pub(crate) fn record_on_face(
    record: &mut serde_json::Map<String, Value>,
    mount: &FaceMount,
) -> Result<(), ModelError> {
    for key in [
        "side", "across", "rotate", "flip", "place", "center", "existing",
    ] {
        record.remove(key);
    }
    let value = |v: Result<Value, serde_json::Error>| v.map_err(|e| refuse(e.to_string()));
    let place = value(serde_json::to_value(&mount.place))?;
    if place.as_object().is_some_and(|p| !p.is_empty()) {
        record.insert("place".to_owned(), place);
    }
    if let Some(center) = mount.center {
        record.insert("center".to_owned(), json!(center));
    }
    if !mount.existing.is_empty() {
        record.insert("existing".to_owned(), json!(mount.existing));
    }
    if let Some(at) = record.get_mut("at").and_then(Value::as_object_mut) {
        for key in ["point", "snap", "from", "offset"] {
            at.remove(key);
        }
        at.insert(
            "geometry".to_owned(),
            value(serde_json::to_value(&mount.geometry))?,
        );
    }
    Ok(())
}

/// The place on the face as `build_mount_preview` gives it, in the design's
/// coordinates (`host` the BUILD host's placement).
pub(crate) fn face_mount_json(mount: &FaceMount, host: &Transform) -> Value {
    let world = |p: V3| host.apply_point(p);
    let [o, x, y, z] = parts(&host.after(&mount.frame));
    // The ways the distances grow, for their handles.
    let [_, along, across, out] = parts(&mount.frame);
    let ways: [Option<V3>; 2] = if !mount.existing.is_empty() {
        [None, None]
    } else if mount.edges.is_empty() {
        [Some(along), Some(across)]
    } else {
        [0, 1].map(|i| {
            let [a, b] = mount.edges.get(i)?.ends?;
            inward(out, mount.middle, a, b)
        })
    };
    let measured = if !mount.existing.is_empty() {
        "existing"
    } else {
        match mount.center {
            Some(MountCenter::Middle) => "middle",
            Some(MountCenter::Circle) => "circle",
            None => "edges",
        }
    };
    json!({
        "measured_from": measured,
        "geometry": mount.geometry,
        "fields": {
            "place": mount.place,
            "center": mount.center,
            "existing": (!mount.existing.is_empty()).then_some(&mount.existing),
        },
        "frame": {"origin": o, "x": x, "y": y, "z": z},
        "at": world(mount.at),
        "from": mount.from.map(world),
        "edges": mount.edges.iter().map(|e| json!({
            "geometry": e.geometry,
            "ends": e.ends.map(|ends| ends.map(world)),
        })).collect::<Vec<_>>(),
        "distances": mount.distances,
        "ways": ways.map(|way| way.map(|w| host.apply_vector(w))),
        "angle": mount.angle,
        "matches": mount.matches.iter().map(|m| json!({
            "at": world(m.at),
            "angle": m.angle,
            "existing": m.existing,
            "holes": m.holes.iter()
                .map(|(centre, diameter)| json!({"centre": world(*centre), "diameter": diameter}))
                .collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spots(spots: &[V2]) -> Spots {
        let mid = |i: usize| {
            let all = || spots.iter().map(|s| s[i]);
            (all().fold(f64::INFINITY, f64::min) + all().fold(f64::NEG_INFINITY, f64::max)) / 2.0
        };
        Spots {
            spots: spots.to_vec(),
            middle: [mid(0), mid(1)],
        }
    }

    #[test]
    fn a_square_pattern_fits_a_square_pattern_four_ways() {
        let square = [[0.0, 0.0], [30.0, 0.0], [30.0, 30.0], [0.0, 30.0]];
        let holes = square.map(|p| [p[0] + 100.0, p[1] + 40.0]);
        let found = poses(&spots(&square), &holes, 0.0);
        assert_eq!(found.len(), 4);
        for pose in &found {
            assert!(gap(pose.at, [115.0, 55.0]) < 1e-9, "{:?}", pose.at);
            assert_eq!(pose.under.len(), 4);
        }
    }

    #[test]
    fn holes_off_by_more_than_the_tolerance_are_no_match() {
        let two = spots(&[[0.0, 0.0], [30.0, 0.0]]);
        assert_eq!(
            poses(&two, &[[5.0, 5.0], [35.0, 5.0], [90.0, 5.0]], 0.0).len(),
            2
        );
        assert!(poses(&two, &[[5.0, 5.0], [35.1, 5.0]], 0.0).is_empty());
        // One hole: over every hole, turned as the component is.
        let one = spots(&[[4.0, 0.0]]);
        let found = poses(&one, &[[5.0, 5.0], [35.0, 5.0]], PI / 2.0);
        assert_eq!(found.len(), 2);
        assert!(gap(found[0].at, [5.0, 5.0]) < 1e-9);
    }
}
