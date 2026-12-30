// SPDX-License-Identifier: MIT
//! Frame plates (mitcad#7286; `reference/build.md`, "Frame plates"):
//! `build_frame_plate` puts base plates, end plates, splice plates and
//! gussets on the members of a frame, each a component of its own (role
//! `frame_plate`, named `<member> Base Plate`) whose body is a
//! `frame_plate` feature (`features/frame_plate.rs`), joined to its
//! member's end frame by a rigid joint, flipped, so that it follows.
//!
//! What a plate needs of its members is planned here:
//!
//! - a plate in place of its member's last thickness (an end plate, an
//!   inward base plate) shortens the member: the derived part's `cut_back`
//!   holds the thickness and the plate's thickness is that parameter;
//! - a level base plate squares a mitered end and cuts it to the plate, and
//!   the bolts' holes go through the members: `plate_cut` features of the
//!   members;
//! - the bolts, washers and nuts are library parts joined to the plate's
//!   `bolt<i>` and `nut<i>` frames.
//!
//! The first plate of a place (its lead) lists all of it among what it
//! `adds`, the second plate of a pair with it, and its member lists the
//! lead; so they go with it. A place that has a plate has it changed.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use crate::connect::{Piece, bears_along_z, make_piece, own_hold};
use crate::end_cap::{CapRefusal, set_cut_back};
use crate::geometry::{V3, add, dot, inverse, norm, parts, round, scale, sub, unit};
use crate::mount::{fastener_part, library_screw_row, screw_length};
use crate::parts::as_input;
use crate::place::{EndFrom, SourceUse, add_feature, edit_part, refuse};
use crate::prelude::*;
use crate::{BuildItem, BuildRecord, BuildRole, HardwareInput, Screw};
use mitcad_model::expr::Unit;
use mitcad_model::features::end_cap::{CapDirection, CapEnd, SEAT};
use mitcad_model::features::frame_plate::shape::MEET;
use mitcad_model::features::frame_plate::{
    FramePlateDef, GussetShape, PlateAt, PlateCorner, PlateKind, PlateLevel, PlatePosition,
    PlateSide, SlotDirection, samples,
};
use mitcad_model::features::hole_sizes::{self, ClearanceFit, ScrewSize};
use mitcad_model::features::plate_cut::PlateCutDef;
use mitcad_model::features::{
    FeatureDef, FrameOverride, GeomRef, JointDef, JointOrigin, OccurrencePath, ValueInput,
};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::internal::build::value_in;
use mitcad_model::joints::{JointKind, SlideAxis};
use mitcad_model::kernel::{BoundingBox, Kernel};
use mitcad_model::links::OccurrenceLink;
use mitcad_model::standards_region::{ChosenStandard, StandardsRegion};
use mitcad_model::transform::Transform;
use mitcad_model::{DocState, Document, ModelError};

/// What a nut's thread stands out behind it at least, mm.
const PAST_NUT: f64 = 2.0;

/// Where a plate goes: a member's end; for an end plate, a splice plate and
/// a gusset the other member too. An end left out is the one that meets the
/// other member (for a gusset, the corner nearest to `near`). `component`
/// may be a frame plate: its own place.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlateSpot {
    pub component: String,
    #[serde(default)]
    pub end: Option<EndFrom>,
    #[serde(default)]
    pub other: Option<String>,
    #[serde(default)]
    pub other_end: Option<EndFrom>,
    /// The point picked, in the design's coordinates.
    #[serde(default)]
    pub near: Option<V3>,
}

/// `build_frame_plate`'s fields.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FramePlateInput {
    pub kind: PlateKind,
    pub at: Vec<PlateSpot>,
    pub thickness: ValueInput,
    #[serde(default)]
    pub width: Option<ValueInput>,
    #[serde(default)]
    pub depth: Option<ValueInput>,
    #[serde(default)]
    pub overhang: Vec<ValueInput>,
    #[serde(default)]
    pub corner: PlateCorner,
    #[serde(default)]
    pub corner_size: Option<ValueInput>,
    #[serde(default)]
    pub holes: u32,
    /// The holes' diameter; the clearance hole of `bolt` when left out.
    #[serde(default)]
    pub hole_diameter: Option<ValueInput>,
    #[serde(default)]
    pub edge_distance: Option<ValueInput>,
    #[serde(default)]
    pub slot_length: Option<ValueInput>,
    #[serde(default)]
    pub slot_direction: SlotDirection,
    /// The bolt's size, `M12`, and the fit of its clearance hole.
    #[serde(default)]
    pub bolt: Option<String>,
    #[serde(default)]
    pub fit: ClearanceFit,
    #[serde(default)]
    pub direction: CapDirection,
    #[serde(default)]
    pub level: PlateLevel,
    /// The plane a level plate is parallel to and the occurrence it is
    /// seen in (none: the design's own).
    #[serde(default)]
    pub plane: Option<GeomRef>,
    #[serde(default)]
    pub plane_at: Option<OccurrencePath>,
    /// A splice plate's side; the one towards `near`, else the one that
    /// looks up most, when left out.
    #[serde(default)]
    pub side: Option<PlateSide>,
    #[serde(default)]
    pub both_sides: bool,
    /// The bolts go through the whole member.
    #[serde(default)]
    pub through: bool,
    #[serde(default)]
    pub leg1: Option<ValueInput>,
    #[serde(default)]
    pub leg2: Option<ValueInput>,
    #[serde(default)]
    pub shape: GussetShape,
    #[serde(default)]
    pub nose: Option<ValueInput>,
    #[serde(default)]
    pub corner_cut: Option<ValueInput>,
    #[serde(default)]
    pub position: PlatePosition,
    #[serde(default)]
    pub offset: Option<ValueInput>,
    /// A second gusset this far from the first, middle to middle.
    #[serde(default)]
    pub spacing: Option<ValueInput>,
    /// The bolts, washers and nuts; none: the holes are left empty.
    #[serde(default)]
    pub bolts: Option<HardwareInput>,
    /// The region whose standards the bolts are named by (mitcad#7938); a
    /// plate that has bolts already keeps theirs.
    #[serde(default)]
    pub standards_region: Option<StandardsRegion>,
}

/// A member of the frame as the planning reads it.
#[derive(Debug, Clone)]
struct Member {
    component: ComponentUid,
    name: String,
    part: FeatureUid,
    /// Its path from the BUILD host, and from the design's root.
    path: Vec<OccurrenceUid>,
    root_path: Vec<OccurrenceUid>,
    /// Its placement in the design.
    world: Transform,
    /// Its end frames in its own coordinates.
    ends: [Transform; 2],
    bounds: BoundingBox,
}

impl Member {
    /// An end's frame in the design.
    fn end(&self, end: CapEnd) -> Transform {
        self.world.after(&self.ends[usize::from(end.is_b())])
    }

    fn length(&self) -> f64 {
        norm(sub(self.ends[1].translation, self.ends[0].translation))
    }

    /// Half the size of its section's box, corner to corner.
    fn half(&self) -> f64 {
        let b = &self.bounds;
        0.5 * (b.max[0] - b.min[0]).hypot(b.max[1] - b.min[1])
    }
}

/// A bolt's piece for a hole: a library part on one of the hole's frames,
/// moved back by `back` from what it bears on.
#[derive(Debug, Clone)]
struct BoltPiece {
    hole: usize,
    nut_side: bool,
    back: f64,
    source: SourceUse,
    name: String,
    /// The standard its name is of (mitcad#7938).
    standard: Option<ChosenStandard>,
    own: Option<String>,
    flip: bool,
}

/// A library fastener read: its own frame, whether that frame's z points at
/// what it bears on, and how far it reaches along it.
struct Read {
    used: SourceUse,
    own: Option<String>,
    along: bool,
    extent: f64,
}

/// What putting the plates of one place is.
#[derive(Debug, Clone)]
pub struct FramePlatePlan {
    pub kind: PlateKind,
    pub member: ComponentUid,
    pub name: String,
    pub end: CapEnd,
    pub other: Option<ComponentUid>,
    pub other_end: Option<CapEnd>,
    /// The plates there already: the lead first.
    pub existing: Vec<ComponentUid>,
    /// Each plate worked out, in the order they are made.
    pub plates: Vec<PlateAt>,
    /// What is to be known of it, in words.
    pub warnings: Vec<String>,
    /// What is wrong with a hole, in words, and where it is in the design.
    pub holes: Vec<(String, V3)>,
    /// The bolts' size and length, when it gets them.
    pub bolts: Option<(String, f64)>,
    /// The region whose standards the bolts are named by.
    region: Option<StandardsRegion>,
    defs: Vec<FramePlateDef<ValueInput>>,
    /// The ends whose members the plates shorten, with their parts.
    shortened: Vec<(FeatureUid, CapEnd)>,
    /// The members the holes go through (derived part, component, path).
    drilled: Vec<(FeatureUid, ComponentUid, Vec<OccurrenceUid>)>,
    member_part: FeatureUid,
    member_path: Vec<OccurrenceUid>,
    member_root_path: Vec<OccurrenceUid>,
    /// The parts whose bodies the plates read, with their paths.
    seen: BTreeMap<BodyUid, OccurrencePath>,
    /// The name each plate is given: its member's.
    names: Vec<String>,
    /// Whether a level plate's member has a miter that goes.
    squares: bool,
    pieces: Vec<BoltPiece>,
}

/// A plate `build_frame_plate` made or changed.
#[derive(Debug, Clone, PartialEq)]
pub struct FramePlateMade {
    pub component: ComponentUid,
    pub occurrence: Option<OccurrenceUid>,
    pub kind: PlateKind,
    pub member: ComponentUid,
    pub end: CapEnd,
    pub other: Option<ComponentUid>,
    pub name: String,
    /// False for a plate that was there and changed.
    pub new: bool,
}

/// What `build_frame_plate` did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FramePlatesMade {
    pub plates: Vec<FramePlateMade>,
    /// The bolts, washers and nuts.
    pub bolts: Vec<ComponentUid>,
    pub warnings: Vec<String>,
}

/// The document's frame plate methods, as an extension trait (mitcad#777).
pub trait FramePlateBuild<K: Kernel> {
    /// Puts plates on (`build_frame_plate`), one undo step; a place that
    /// has its plate has it changed.
    fn build_frame_plate(&mut self, input: &FramePlateInput)
    -> Result<FramePlatesMade, ModelError>;

    /// What `build_frame_plate` would do at each place, or why it refuses
    /// it: the component it is about and the refusal in words.
    fn plan_frame_plates(
        &self,
        input: &FramePlateInput,
    ) -> Result<Vec<Result<FramePlatePlan, CapRefusal>>, ModelError>;

    /// The plate a second plate of a pair goes with (itself for any other).
    fn frame_plate_lead(&self, component: ComponentUid) -> ComponentUid;
}

/// The planning's own methods of the document (mitcad#777).
trait FramePlateCrateOps<K: Kernel> {
    fn frame_member(&self, component: ComponentUid) -> Result<Member, CapRefusal>;
    fn meets_at(&self, member: &Member, end: CapEnd) -> Option<(Member, Option<CapEnd>)>;
    fn corner_near(&self, member: &Member, at: V3) -> Option<Member>;
    fn plan_frame_plate(
        &self,
        at: &PlateSpot,
        input: &FramePlateInput,
        size: Option<&'static ScrewSize>,
    ) -> Result<FramePlatePlan, CapRefusal>;
    fn runs_into(&self, at: &PlateAt, skip: &BTreeSet<ComponentUid>) -> Option<ComponentUid>;
    fn plan_bolts(
        &self,
        by: (&HardwareInput, Option<StandardsRegion>),
        size: &ScrewSize,
        at: &PlateAt,
        warnings: &mut Vec<String>,
    ) -> Result<(Vec<BoltPiece>, Option<f64>), ModelError>;
}

fn end_of(end: EndFrom) -> CapEnd {
    match end {
        EndFrom::A => CapEnd::A,
        EndFrom::B => CapEnd::B,
    }
}

const ENDS: [CapEnd; 2] = [CapEnd::A, CapEnd::B];

/// Half a value and its opposite, as expressions: the two gussets' offsets
/// from the middle between them, `offset` itself added.
fn spaced(offset: Option<&ValueInput>, spacing: &ValueInput) -> [ValueInput; 2] {
    let text = |v: &ValueInput| match v {
        ValueInput::Number(n) => format!("{n} mm"),
        ValueInput::Name(t) => mitcad_model::internal::values::split_named(t)
            .map_or_else(|| t.clone(), |(_, e)| e.to_owned()),
    };
    match (offset, spacing) {
        (None, ValueInput::Number(s)) => {
            [ValueInput::Number(-s / 2.0), ValueInput::Number(s / 2.0)]
        }
        (Some(ValueInput::Number(o)), ValueInput::Number(s)) => [
            ValueInput::Number(o - s / 2.0),
            ValueInput::Number(o + s / 2.0),
        ],
        _ => {
            let from = offset.map_or_else(|| "0 mm".to_owned(), text);
            let by = text(spacing);
            [
                ValueInput::Name(format!("({from}) - ({by}) / 2")),
                ValueInput::Name(format!("({from}) + ({by}) / 2")),
            ]
        }
    }
}

/// The ends whose members a plate stands in the place of, by the plate's
/// definition: their cut backs hold its thickness.
fn shortens<P>(def: &FramePlateDef<P>) -> Option<(FeatureUid, CapEnd)> {
    match def.kind {
        PlateKind::Base => (def.direction == CapDirection::Inward && def.level == PlateLevel::None)
            .then_some((def.member, def.end)),
        PlateKind::End if def.mated => def.other.zip(def.other_end),
        PlateKind::End => Some((def.member, def.end)),
        PlateKind::Splice | PlateKind::Gusset => None,
    }
}

impl<K: Kernel> FramePlateCrateOps<K> for Document<K> {
    /// A member a plate goes on, refused in words when it is none.
    fn frame_member(&self, component: ComponentUid) -> Result<Member, CapRefusal> {
        let fail = |text: String| (Some(component), text);
        let name = self.assembly().name(component);
        let info = self
            .part_info(component)
            .ok_or_else(|| fail(format!("{name} is no component of the Build tab")))?;
        if info.meta.role != BuildRole::Profile || !info.is_cut_to_length() {
            return Err(fail(format!(
                "{name} is no profile cut to length: a frame plate goes on a profile or a tube"
            )));
        }
        let part = info
            .part
            .ok_or_else(|| fail(format!("{name} has no derived part")))?;
        let path = self.placed_in_host(component).ok_or_else(|| {
            fail(format!(
                "{name} is not in {}, where the Build tab places components",
                self.assembly().name(self.build_host())
            ))
        })?;
        let mut root_path =
            mitcad_model::internal::links::first_path(self.assembly(), self.build_host(), None)
                .map_err(fail)?;
        root_path.extend(path.iter().copied());
        let frame = |end: CapEnd| {
            info.mounts
                .get(end.frame())
                .copied()
                .ok_or_else(|| fail(format!("{name} has no frame {}", end.frame())))
        };
        Ok(Member {
            component,
            ends: [frame(CapEnd::A)?, frame(CapEnd::B)?],
            bounds: self
                .part_bounds(component)
                .ok_or_else(|| fail(format!("{name} has no body")))?,
            world: self.path_transform(&root_path),
            name,
            part,
            path,
            root_path,
        })
    }

    /// The member an end stands against: at its end (in line with it), or
    /// at its side.
    fn meets_at(&self, member: &Member, end: CapEnd) -> Option<(Member, Option<CapEnd>)> {
        let here = member.end(end);
        let [at, _, _, out] = parts(&here);
        let mut side = None;
        for info in self.build_parts_info() {
            if info.component == member.component
                || info.meta.role != BuildRole::Profile
                || !info.is_cut_to_length()
            {
                continue;
            }
            let Ok(other) = self.frame_member(info.component) else {
                continue;
            };
            for there in ENDS {
                let [p, _, _, z] = parts(&other.end(there));
                if norm(sub(p, at)) <= MEET && dot(z, out) < -1.0 + 1e-6 {
                    return Some((other, Some(there)));
                }
            }
            let p = inverse(&other.world).apply_point(at);
            let b = &other.bounds;
            if (0..3).all(|i| p[i] >= b.min[i] - MEET && p[i] <= b.max[i] + MEET) && side.is_none()
            {
                side = Some((other, None));
            }
        }
        side
    }

    /// The member that makes the corner nearest to a point with `member`:
    /// an end of either lies at the other, and they are not in line.
    fn corner_near(&self, member: &Member, at: V3) -> Option<Member> {
        let into = |m: &Member, p: V3| {
            let p = inverse(&m.world).apply_point(p);
            (0..3).all(|i| p[i] >= m.bounds.min[i] - MEET && p[i] <= m.bounds.max[i] + MEET)
        };
        let axis = |m: &Member| parts(&m.end(CapEnd::B))[3];
        let mut best: Option<(f64, Member)> = None;
        for info in self.build_parts_info() {
            if info.component == member.component
                || info.meta.role != BuildRole::Profile
                || !info.is_cut_to_length()
            {
                continue;
            }
            let Ok(other) = self.frame_member(info.component) else {
                continue;
            };
            if dot(axis(member), axis(&other)).abs() > 1.0 - 1e-6 {
                continue;
            }
            for (one, two) in [(member, &other), (&other, member)] {
                for end in ENDS {
                    let p = one.end(end).translation;
                    let away = norm(sub(p, at));
                    if into(two, p) && best.as_ref().is_none_or(|(d, _)| away < *d) {
                        best = Some((away, other.clone()));
                    }
                }
            }
        }
        best.map(|(_, m)| m)
    }

    fn plan_frame_plate(
        &self,
        at: &PlateSpot,
        input: &FramePlateInput,
        size: Option<&'static ScrewSize>,
    ) -> Result<FramePlatePlan, CapRefusal> {
        let picked = self
            .component_by_ref(&at.component)
            .map_err(|e| (None, e.to_string()))?;
        let plates = self.frame_plates();
        let kind = input.kind;
        let title = kind.title().to_lowercase();
        // A plate picked: its own place.
        let lead = self.frame_plate_lead(picked);
        let own = plates.iter().find(|p| p.component == lead);
        let across = |k: PlateKind| matches!(k, PlateKind::Base | PlateKind::End);
        if let Some(p) = own
            && p.def.kind != kind
            && !(across(kind) && across(p.def.kind))
        {
            let had = p.def.kind.title();
            return Err((
                Some(picked),
                format!(
                    "{} is a {}, not a {title}: choose {had} to change it",
                    self.assembly().name(picked),
                    had.to_lowercase()
                ),
            ));
        }
        let member = self.frame_member(own.map_or(picked, |p| p.member))?;
        let fail = |text: String| (Some(member.component), text);
        let given = |text: &Option<String>| -> Result<Option<Member>, CapRefusal> {
            match text {
                Some(text) => {
                    let c = self
                        .component_by_ref(text)
                        .map_err(|e| (None, e.to_string()))?;
                    self.frame_member(c).map(Some)
                }
                None => Ok(None),
            }
        };
        let mut other = match (own.and_then(|p| p.other), &at.other) {
            (Some(c), None) => Some(self.frame_member(c)?),
            (_, text) => given(text)?,
        };
        if other
            .as_ref()
            .is_some_and(|o| o.component == member.component)
        {
            return Err(fail("a plate joins two different members".to_owned()));
        }
        let mut end = own.map(|p| p.def.end).or(at.end.map(end_of));
        let mut other_end = own
            .and_then(|p| p.def.other_end)
            .or(at.other_end.map(end_of));
        match kind {
            PlateKind::Base => {
                other = None;
                other_end = None;
            }
            PlateKind::End => {
                // The end that stands against the other member, the member
                // the end stands against.
                let found = match end {
                    Some(end) => self.meets_at(&member, end).map(|m| (end, m)),
                    None => ENDS.into_iter().find_map(|e| {
                        let (m, there) = self.meets_at(&member, e)?;
                        other
                            .as_ref()
                            .is_none_or(|o| o.component == m.component)
                            .then_some((e, (m, there)))
                    }),
                };
                match found {
                    Some((e, (m, there))) => {
                        if let Some(o) = &other
                            && o.component != m.component
                        {
                            return Err(fail(format!(
                                "End {} of {} does not meet {}",
                                e.letter(),
                                member.name,
                                o.name
                            )));
                        }
                        end = Some(e);
                        other = Some(m);
                        other_end = there;
                    }
                    None => {
                        return Err(fail(match end {
                            Some(e) => format!(
                                "End {} of {} meets no other member: an end plate is bolted to \
                                 one (a base plate goes on a free end)",
                                e.letter(),
                                member.name
                            ),
                            None => format!(
                                "{} meets no other member: an end plate is bolted to one",
                                member.name
                            ),
                        }));
                    }
                }
            }
            PlateKind::Splice => {
                let found = match (&other, end) {
                    (None, Some(e)) => self
                        .meets_at(&member, e)
                        .and_then(|(m, there)| Some((e, there?, m))),
                    (None, None) => ENDS.into_iter().find_map(|e| {
                        let (m, there) = self.meets_at(&member, e)?;
                        Some((e, there?, m))
                    }),
                    (Some(o), _) => {
                        // The two nearest ends.
                        let (e, there) = nearest_ends(&member, o);
                        Some((e, there, o.clone()))
                    }
                };
                let Some((e, there, o)) = found else {
                    return Err(fail(format!(
                        "{} meets no other member end to end: a splice plate lies over the \
                         joint of two in line",
                        member.name
                    )));
                };
                end = Some(e);
                other_end = Some(there);
                other = Some(o);
            }
            PlateKind::Gusset => {
                // One member picked near a corner: the one it meets there.
                if other.is_none() {
                    let from = at
                        .near
                        .or_else(|| Some(member.end(end?).translation))
                        .and_then(|p| self.corner_near(&member, p));
                    other = from;
                }
                let Some(o) = &other else {
                    return Err(fail(format!(
                        "a gusset stands in the corner of two members: {} meets no other member \
                         there",
                        member.name
                    )));
                };
                let (e, there) = corner_ends(&member, o, at.near).ok_or_else(|| {
                    fail("the members run in line: there is no corner for a gusset".to_owned())
                })?;
                end = end.or(Some(e));
                other_end = other_end.or(Some(there));
            }
        }
        let end = end.ok_or_else(|| {
            fail(format!(
                "pick the end of {} the {title} goes on",
                member.name
            ))
        })?;
        // The plates there already.
        let here = (member.part, end);
        let there = other.as_ref().map(|o| o.part).zip(other_end);
        let side = (kind == PlateKind::Splice).then(|| {
            own.map(|p| p.def.side).or(input.side).unwrap_or_else(|| {
                let into = inverse(&member.end(end));
                match at.near {
                    Some(p) => PlateSide::towards(into.apply_point(p)),
                    None => {
                        let up = self
                            .gravity()
                            .and_then(|g| unit(g.direction))
                            .map_or([0.0, 0.0, 1.0], |g| scale(g, -1.0));
                        PlateSide::towards(into.apply_vector(up))
                    }
                }
            })
        });
        let lead = own.map(|p| p.component).or_else(|| {
            plates
                .iter()
                .filter(|p| self.frame_plate_lead(p.component) == p.component)
                .find(|p| {
                    let (a, b) = ((p.def.member, p.def.end), p.def.other.zip(p.def.other_end));
                    if across(kind) {
                        return across(p.def.kind)
                            && (a == here || (p.def.kind == PlateKind::End && b == Some(here)));
                    }
                    let pair = (a == here && b == there) || (Some(a) == there && b == Some(here));
                    let same_side = p.def.kind != PlateKind::Splice
                        || a != here
                        || side.is_none_or(|s| {
                            s == p.def.side || (p.def.both_sides && s == p.def.side.opposite())
                        });
                    p.def.kind == kind && pair && same_side
                })
                .map(|p| p.component)
        });
        // A pair picked by its other end keeps its first member first.
        if own.is_none()
            && kind == PlateKind::End
            && let Some(p) = plates.iter().find(|p| Some(p.component) == lead)
            && p.def.member != member.part
        {
            return self.plan_frame_plate(
                &PlateSpot {
                    component: p.component.to_string(),
                    ..PlateSpot::default()
                },
                input,
                size,
            );
        }
        let existing: Vec<ComponentUid> = lead
            .into_iter()
            .flat_map(|lead| {
                std::iter::once(lead).chain(
                    plates
                        .iter()
                        .map(|p| p.component)
                        .filter(move |c| *c != lead && self.frame_plate_lead(*c) == lead),
                )
            })
            .collect();
        // One plate on an end.
        for (m, e) in std::iter::once((&member, end)).chain(
            other
                .as_ref()
                .zip(other_end)
                .filter(|_| kind == PlateKind::End),
        ) {
            if !across(kind) {
                break;
            }
            if self
                .end_caps()
                .iter()
                .any(|c| c.member == m.component && c.end == e)
            {
                return Err((
                    Some(m.component),
                    format!(
                        "End {} of {} has an end cap: remove it before a plate goes there",
                        e.letter(),
                        m.name
                    ),
                ));
            }
            if self.cope_on(m.component, e).is_some() {
                return Err((
                    Some(m.component),
                    format!(
                        "End {} of {} is coped: a plate goes on a square end",
                        e.letter(),
                        m.name
                    ),
                ));
            }
            if let Some(p) = plates.iter().find(|p| {
                across(p.def.kind)
                    && !existing.contains(&p.component)
                    && shortens_or_covers(&p.def) == (m.part, e)
            }) {
                return Err((
                    Some(m.component),
                    format!(
                        "End {} of {} has a plate already: {}",
                        e.letter(),
                        m.name,
                        self.assembly().name(p.component)
                    ),
                ));
            }
        }
        // The plates.
        let seen: BTreeMap<BodyUid, OccurrencePath> = std::iter::once(&member)
            .chain(&other)
            .map(|m| (BodyUid::new(m.part, 0), OccurrencePath(m.root_path.clone())))
            .collect();
        let links = links_to(&seen, &OccurrencePath::default());
        let through = input.through || (kind == PlateKind::Splice && input.both_sides);
        let hole_diameter = (input.holes > 0)
            .then(|| {
                input
                    .hole_diameter
                    .clone()
                    .or_else(|| size.map(|s| ValueInput::Number(s.clearance_hole(input.fit))))
            })
            .flatten();
        let gusset = kind == PlateKind::Gusset;
        let rectangle = !gusset;
        let only = |on: bool, value: &Option<ValueInput>| value.clone().filter(|_| on);
        let first = FramePlateDef::<ValueInput> {
            kind,
            member: member.part,
            end,
            other: other.as_ref().map(|o| o.part),
            other_end,
            links,
            thickness: input.thickness.clone(),
            width: only(rectangle, &input.width),
            depth: only(rectangle, &input.depth),
            overhang: if matches!(kind, PlateKind::Base | PlateKind::End) {
                input.overhang.clone()
            } else {
                Vec::new()
            },
            corner: if rectangle {
                input.corner
            } else {
                PlateCorner::Sharp
            },
            corner_size: only(
                rectangle && input.corner != PlateCorner::Sharp,
                &input.corner_size,
            ),
            holes: if rectangle { input.holes } else { 0 },
            hole_diameter: hole_diameter.filter(|_| rectangle),
            edge_distance: only(rectangle && input.holes > 0, &input.edge_distance),
            slot_length: only(rectangle && input.holes > 0, &input.slot_length),
            slot_direction: input.slot_direction,
            bolt: size
                .filter(|_| rectangle && input.holes > 0)
                .map(|s| s.size.clone()),
            direction: if kind == PlateKind::Base {
                input.direction
            } else {
                CapDirection::default()
            },
            mated: false,
            both_sides: kind == PlateKind::Splice && input.both_sides,
            through: through && matches!(kind, PlateKind::End | PlateKind::Splice),
            side: side.unwrap_or_default(),
            level: if kind == PlateKind::Base {
                input.level
            } else {
                PlateLevel::None
            },
            plane: input.plane.clone().filter(|_| kind == PlateKind::Base),
            plane_link: input
                .plane_at
                .clone()
                .filter(|_| kind == PlateKind::Base && input.plane.is_some())
                .map(|source| OccurrenceLink {
                    source,
                    target: OccurrencePath::default(),
                    position: None,
                }),
            leg1: only(gusset, &input.leg1),
            leg2: only(gusset, &input.leg2),
            shape: input.shape,
            nose: only(gusset && input.shape == GussetShape::Clipped, &input.nose),
            corner_cut: only(gusset, &input.corner_cut),
            position: input.position,
            offset: only(gusset, &input.offset),
        };
        let mut defs = vec![first.clone()];
        let mut names = vec![member.name.clone()];
        match kind {
            PlateKind::End if other_end.is_some() => {
                defs.push(FramePlateDef {
                    mated: true,
                    ..first.clone()
                });
                names.push(other.as_ref().map_or(String::new(), |o| o.name.clone()));
            }
            PlateKind::Splice if input.both_sides => {
                defs.push(FramePlateDef {
                    side: first.side.opposite(),
                    ..first.clone()
                });
                names.push(member.name.clone());
            }
            PlateKind::Gusset => {
                if let Some(spacing) = &input.spacing {
                    let [near, far] = spaced(input.offset.as_ref(), spacing);
                    defs[0].offset = Some(near);
                    defs.push(FramePlateDef {
                        offset: Some(far),
                        ..first.clone()
                    });
                    names.push(member.name.clone());
                }
            }
            _ => {}
        }
        let mut worked = Vec::new();
        for def in &defs {
            worked.push(
                self.plate_at(def, &mut |v| {
                    value_in(self, v, Unit::MM).map_err(|e| e.to_string())
                })
                .map_err(fail)?,
            );
        }
        // The members keep something of their lengths.
        let shortened: Vec<(FeatureUid, CapEnd)> = defs.iter().filter_map(shortens).collect();
        let thickness = worked[0].shape.thickness;
        let params = self.parameters();
        for (part, e) in &shortened {
            let Some(m) = std::iter::once(&member)
                .chain(&other)
                .find(|m| m.part == *part)
            else {
                continue;
            };
            let back = match self.feature(*part).map(|f| &f.def) {
                Some(FeatureDef::DerivedPart(d)) => d
                    .cut_back
                    .end(!e.is_b())
                    .and_then(|id| params.value(*id))
                    .unwrap_or(0.0),
                _ => 0.0,
            };
            if m.length() - back - thickness <= 1e-6 {
                return Err((
                    Some(m.component),
                    format!(
                        "{} is {} mm long: a plate of {} mm in its place leaves nothing of it",
                        m.name,
                        round(m.length() - back),
                        round(thickness)
                    ),
                ));
            }
        }
        // Clear of the rest of the frame.
        let mut skip: BTreeSet<ComponentUid> = existing.iter().copied().collect();
        skip.insert(member.component);
        skip.extend(other.as_ref().map(|o| o.component));
        for plate in &worked {
            if let Some(c) = self.runs_into(plate, &skip) {
                return Err((
                    Some(c),
                    format!(
                        "the {title} of {} would be inside {}",
                        member.name,
                        self.assembly().name(c)
                    ),
                ));
            }
        }
        let mut warnings: Vec<String> = Vec::new();
        let mut hole_places = Vec::new();
        let world = worked[0].world();
        for problem in worked[0].shape.problems(defs[0].head()) {
            let [x, y] = worked[0].shape.holes[problem.hole].center;
            hole_places.push((problem.said.clone(), world.apply_point([x, y, 0.0])));
            if !warnings.contains(&problem.said) {
                warnings.push(problem.said);
            }
        }
        // The bolts and the members they go through.
        let holes = !worked[0].shape.holes.is_empty();
        let reached = worked[0].clamps.iter().any(Option::is_some);
        if holes && kind != PlateKind::Base && worked[0].clamps.iter().any(Option::is_none) {
            warnings.push(match &other {
                Some(o) if reached => format!("a hole of the plate does not reach {}", o.name),
                Some(o) => format!("{} has no flat side behind the plate for its bolts", o.name),
                None => "a hole of the plate has nothing behind it".to_owned(),
            });
        }
        // Bolts put in anew keep the standards they are named by.
        let kept = existing
            .first()
            .and_then(|c| {
                self.assembly()
                    .component(*c)?
                    .build
                    .as_ref()?
                    .plate
                    .as_ref()
            })
            .filter(|given| given.get("bolts").is_some_and(|b| !b.is_null()));
        let region = match kept {
            Some(given) => given
                .get("standards_region")
                .and_then(|r| StandardsRegion::deserialize(r).ok()),
            None => input.standards_region,
        };
        let mut pieces = Vec::new();
        let mut bolts = None;
        if let Some(hardware) = input
            .bolts
            .as_ref()
            .filter(|_| holes && kind != PlateKind::Base)
        {
            let size = size.ok_or_else(|| {
                fail("the bolts need a size: choose it, or a hole that is one's".to_owned())
            })?;
            let (planned, length) = self
                .plan_bolts((hardware, region), size, &worked[0], &mut warnings)
                .map_err(|e| fail(e.to_string()))?;
            pieces = planned;
            bolts = length
                .filter(|_| !pieces.is_empty())
                .map(|l| (size.size.clone(), l));
        }
        let mut drilled = Vec::new();
        if holes && reached {
            let o = other
                .as_ref()
                .map(|o| (o.part, o.component, o.root_path.clone()));
            match kind {
                PlateKind::End if other_end.is_none() => drilled.extend(o),
                PlateKind::Splice => {
                    drilled.push((member.part, member.component, member.root_path.clone()));
                    drilled.extend(o);
                }
                _ => {}
            }
        }
        let squares = input.level != PlateLevel::None
            && kind == PlateKind::Base
            && matches!(
                self.feature(member.part).map(|f| &f.def),
                Some(FeatureDef::DerivedPart(d)) if d.ends.end(end.is_b()).is_some()
            );
        Ok(FramePlatePlan {
            kind,
            member: member.component,
            name: member.name,
            end,
            other: other.as_ref().map(|o| o.component),
            other_end,
            existing,
            plates: worked,
            warnings,
            holes: hole_places,
            bolts,
            region,
            defs,
            shortened,
            drilled,
            member_part: member.part,
            member_path: member.path,
            member_root_path: member.root_path,
            seen,
            names,
            squares,
            pieces,
        })
    }

    /// The component of the frame a plate would be inside, other than those
    /// it stands on: points of the plate's inside in one of its bodies.
    fn runs_into(&self, at: &PlateAt, skip: &BTreeSet<ComponentUid>) -> Option<ComponentUid> {
        let world = at.world();
        let points: Vec<V3> = samples(&at.shape)
            .into_iter()
            .map(|p| world.apply_point(p))
            .collect();
        let host = self.host_placement();
        for info in self.build_parts_info() {
            if skip.contains(&info.component)
                || matches!(info.record.role, BuildRole::Fastener | BuildRole::Connector)
            {
                continue;
            }
            let (Some(path), Some(bounds)) = (
                self.placed_in_host(info.component),
                self.part_bounds(info.component),
            ) else {
                continue;
            };
            let into = inverse(&host.after(&self.path_transform(&path)));
            let near: Vec<V3> = points
                .iter()
                .map(|p| into.apply_point(*p))
                .filter(|p| (0..3).all(|i| p[i] > bounds.min[i] && p[i] < bounds.max[i]))
                .collect();
            if near.is_empty() {
                continue;
            }
            for body in self.component_bodies(info.component) {
                let Some(shape) = self.body_shape(body) else {
                    continue;
                };
                if self
                    .kernel()
                    .points_inside(shape, &near)
                    .is_ok_and(|inside| inside.contains(&true))
                {
                    return Some(info.component);
                }
            }
        }
        None
    }

    /// The bolts, washers and nuts of a plate's holes, and the bolts'
    /// length: what they clamp, the washers, the nut and a little past it.
    fn plan_bolts(
        &self,
        (hardware, region): (&HardwareInput, Option<StandardsRegion>),
        size: &ScrewSize,
        at: &PlateAt,
        warnings: &mut Vec<String>,
    ) -> Result<(Vec<BoltPiece>, Option<f64>), ModelError> {
        if hardware.screw == Screw::Iso10642 && hardware.screw_part.is_none() {
            return Err(refuse(
                "a countersunk screw does not sit in a plate's plain hole: choose another bolt",
            ));
        }
        let mut read = |part: &crate::PartInput| -> Option<Read> {
            let used = match self.fastener_source(part) {
                Ok(used) => used,
                Err(e) => {
                    warnings.push(format!("the bolts are left out: {e}"));
                    return None;
                }
            };
            let (mounts, bounds) = match crate::connect::evaluated(self, &used, &[]) {
                Ok(read) => read,
                Err(e) => {
                    warnings.push(format!("the bolts are left out: {e}"));
                    return None;
                }
            };
            let (own, _) = own_hold(&used, &mounts);
            let along = bears_along_z(&used, own.as_deref());
            let z = own
                .as_deref()
                .and_then(|name| mounts.get(name))
                .map_or([0.0, 0.0, 1.0], |f| f.apply_vector([0.0, 0.0, 1.0]));
            let extent = bounds.map_or(0.0, |b| {
                (0..3).map(|i| z[i].abs() * (b.max[i] - b.min[i])).sum()
            });
            Some(Read {
                used,
                own,
                along,
                extent,
            })
        };
        let washer = if hardware.washer {
            let mut part = hardware
                .washer_part
                .clone()
                .unwrap_or_else(|| fastener_part(hardware, "iso7089", &size.size, region));
            part.standards_region = part.standards_region.or(region);
            match read(&part) {
                Some(washer) => Some(washer),
                None => return Ok((Vec::new(), None)),
            }
        } else {
            None
        };
        let under = washer.as_ref().map_or(0.0, |w| w.extent);
        let nut = if hardware.nut {
            match read(&fastener_part(hardware, "iso4032", &size.size, region)) {
                Some(nut) => Some(nut),
                None => return Ok((Vec::new(), None)),
            }
        } else {
            None
        };
        let past = if nut.is_some() {
            under + size.nut.1 + PAST_NUT
        } else {
            0.0
        };
        // By what each needs: the screw and its length.
        let mut screws: Vec<(f64, Read, f64)> = Vec::new();
        let mut pieces = Vec::new();
        let mut longest: Option<f64> = None;
        let named = |used: &SourceUse| {
            let (designation, standard) = used.named(&BTreeMap::new());
            if designation.is_empty() {
                (used.def.label(), standard)
            } else {
                (designation, standard)
            }
        };
        for hole in 0..at.shape.holes.len() {
            if at.clamps.get(hole).copied().flatten().is_none() {
                continue;
            }
            let needed = at.grip(hole) + under + past;
            let known = screws
                .iter()
                .position(|(n, _, _)| (n - needed).abs() < 1e-6);
            let index = match known {
                Some(i) => i,
                None => {
                    let Some(length) = hardware.length.or_else(|| screw_length(needed)) else {
                        return Err(refuse(format!(
                            "no bolt is long enough for the {} mm it holds together",
                            round(at.grip(hole))
                        )));
                    };
                    let config = format!("{}x{}", size.size, round(length));
                    let mut part = hardware.screw_part.clone().unwrap_or_else(|| {
                        fastener_part(hardware, hardware.screw.component(), &config, region)
                    });
                    part.standards_region = part.standards_region.or(region);
                    let mut said = Vec::new();
                    let (part, own) = library_screw_row(
                        self,
                        &part,
                        &size.size,
                        (length, needed.max(length), None),
                        &(hole + 1).to_string(),
                        &mut said,
                    );
                    let length = own.unwrap_or(length);
                    let Some(screw) = read(&part) else {
                        return Ok((Vec::new(), None));
                    };
                    screws.push((needed, screw, length));
                    screws.len() - 1
                }
            };
            let (_, screw, length) = &screws[index];
            longest = Some(longest.map_or(*length, |l| l.max(*length)));
            // Under the head: the washer on the plate, the screw on it.
            if let Some(washer) = &washer {
                for nut_side in [false, true] {
                    if nut_side && nut.is_none() {
                        continue;
                    }
                    let (name, standard) = named(&washer.used);
                    pieces.push(BoltPiece {
                        hole,
                        nut_side,
                        back: 0.0,
                        source: washer.used.clone(),
                        name,
                        standard,
                        own: washer.own.clone(),
                        flip: !washer.along,
                    });
                }
            }
            let (name, standard) = named(&screw.used);
            pieces.push(BoltPiece {
                hole,
                nut_side: false,
                back: under,
                source: screw.used.clone(),
                name,
                standard,
                own: screw.own.clone(),
                flip: !screw.along,
            });
            if let Some(nut) = &nut {
                let (name, standard) = named(&nut.used);
                pieces.push(BoltPiece {
                    hole,
                    nut_side: true,
                    back: under,
                    source: nut.used.clone(),
                    name,
                    standard,
                    own: nut.own.clone(),
                    flip: !nut.along,
                });
            }
        }
        if let Some(length) = longest
            && screws.iter().any(|(needed, _, l)| *l < needed - 1e-6)
        {
            warnings.push(format!(
                "a bolt of {} mm is too short for what it holds together",
                round(length)
            ));
        }
        Ok((pieces, longest))
    }
}

/// The end a plate across an end covers: its member's, the second member's
/// for a mated one.
fn shortens_or_covers<P>(def: &FramePlateDef<P>) -> (FeatureUid, CapEnd) {
    match def.other.zip(def.other_end) {
        Some(other) if def.mated => other,
        _ => (def.member, def.end),
    }
}

/// The base plate or end plate on a part's end, if it has one.
pub(crate) fn plate_on_end<K: Kernel>(
    doc: &Document<K>,
    part: FeatureUid,
    end: CapEnd,
) -> Option<ComponentUid> {
    doc.frame_plates()
        .into_iter()
        .find(|p| {
            matches!(p.def.kind, PlateKind::Base | PlateKind::End)
                && shortens_or_covers(&p.def) == (part, end)
        })
        .map(|p| p.component)
}

/// The two ends of two members nearest to each other.
fn nearest_ends(a: &Member, b: &Member) -> (CapEnd, CapEnd) {
    let mut best = (f64::INFINITY, CapEnd::A, CapEnd::A);
    for ea in ENDS {
        for eb in ENDS {
            let d = norm(sub(a.end(ea).translation, b.end(eb).translation));
            if d < best.0 {
                best = (d, ea, eb);
            }
        }
    }
    (best.1, best.2)
}

/// The ends a gusset stands away from: of each member the end at the corner;
/// a member that runs on past it both ways, the side towards `near`, else
/// the longer one. None for members in line.
fn corner_ends(a: &Member, b: &Member, near: Option<V3>) -> Option<(CapEnd, CapEnd)> {
    let line = |m: &Member| {
        let (from, to) = (m.end(CapEnd::A).translation, m.end(CapEnd::B).translation);
        Some((from, unit(sub(to, from))?, norm(sub(to, from))))
    };
    let ((pa, da, la), (pb, db, lb)) = (line(a)?, line(b)?);
    let c = dot(da, db);
    let sin2 = 1.0 - c * c;
    if sin2 < 1e-6 {
        return None;
    }
    let r = sub(pb, pa);
    let (ra, rb) = (dot(r, da), dot(r, db));
    // Where along each axis the two come nearest.
    let ta = (ra - c * rb) / sin2;
    let tb = (c * ra - rb) / sin2;
    let side = |t: f64, l: f64, p: V3, d: V3, past: f64| {
        // End A is stood away from towards end B.
        let towards_b = l - t;
        match near {
            Some(n) if t > past && towards_b > past => {
                if dot(sub(n, add(p, scale(d, t))), d) >= 0.0 {
                    CapEnd::A
                } else {
                    CapEnd::B
                }
            }
            _ if towards_b >= t => CapEnd::A,
            _ => CapEnd::B,
        }
    };
    Some((
        side(ta, la, pa, da, b.half()),
        side(tb, lb, pb, db, a.half()),
    ))
}

/// Links that see the parts `seen` from the occurrence at `target`.
fn links_to(
    seen: &BTreeMap<BodyUid, OccurrencePath>,
    target: &OccurrencePath,
) -> BTreeMap<BodyUid, OccurrenceLink> {
    seen.iter()
        .map(|(body, source)| {
            (
                *body,
                OccurrenceLink {
                    source: source.clone(),
                    target: target.clone(),
                    position: None,
                },
            )
        })
        .collect()
}

impl<K: Kernel> FramePlateBuild<K> for Document<K> {
    fn frame_plate_lead(&self, component: ComponentUid) -> ComponentUid {
        let record = |c: ComponentUid| {
            self.assembly()
                .component(c)
                .and_then(|d| d.build.as_ref())
                .filter(|r| r.role == BuildRole::FramePlate)
        };
        record(component)
            .and_then(|r| r.added_by)
            .filter(|lead| record(*lead).is_some())
            .unwrap_or(component)
    }

    fn plan_frame_plates(
        &self,
        input: &FramePlateInput,
    ) -> Result<Vec<Result<FramePlatePlan, CapRefusal>>, ModelError> {
        // The bolt's size: the one named, the hardware's, else the one the
        // holes are a clearance of.
        let named = input
            .bolts
            .as_ref()
            .and_then(|b| b.size.as_deref())
            .or(input.bolt.as_deref());
        let size = match named {
            Some(size) => Some(hole_sizes::lookup(size).map_err(refuse)?),
            None => match &input.hole_diameter {
                Some(d) if input.bolts.is_some() => {
                    crate::mount::screw_size_for(value_in(self, d, Unit::MM)?)
                }
                _ => None,
            },
        };
        let mut plans: Vec<Result<FramePlatePlan, CapRefusal>> = Vec::new();
        for at in &input.at {
            let plan = self.plan_frame_plate(at, input, size);
            // A place picked twice (or from both its members) is one.
            if let Ok(p) = &plan
                && plans.iter().any(|q| {
                    q.as_ref().is_ok_and(|q| {
                        let here = (p.member, p.end);
                        let there = p.other.zip(p.other_end);
                        (q.member, q.end) == here && q.other.zip(q.other_end) == there
                            || there == Some((q.member, q.end))
                                && q.other.zip(q.other_end) == Some(here)
                            || !p.existing.is_empty() && p.existing == q.existing
                    })
                })
            {
                continue;
            }
            plans.push(plan);
        }
        Ok(plans)
    }

    fn build_frame_plate(
        &mut self,
        input: &FramePlateInput,
    ) -> Result<FramePlatesMade, ModelError> {
        if input.at.is_empty() {
            return Err(refuse(match input.kind {
                PlateKind::Base => "pick the ends the base plates go on",
                PlateKind::End => "pick the ends the end plates go on",
                PlateKind::Splice => "pick the joint the splice plate lies over",
                PlateKind::Gusset => "pick the two members the gusset stands between",
            }));
        }
        let mut plans = Vec::new();
        for plan in self.plan_frame_plates(input)? {
            plans.push(plan.map_err(|(_, text)| refuse(text))?);
        }
        let host = self.build_host();
        self.state().editable(host)?;
        let title = input.kind.title();
        let label = match plans.as_slice() {
            [one] => format!("{title} {}", one.name),
            more => format!("{title} x{}", more.len()),
        };
        self.apply(|state| {
            let mut made = FramePlatesMade::default();
            for plan in &plans {
                make_plates(state, plan, input, host, &mut made)?;
                for warning in &plan.warnings {
                    if !made.warnings.contains(warning) {
                        made.warnings.push(warning.clone());
                    }
                }
            }
            Ok((label, made))
        })
    }
}

/// A member's material and look on a plate's body.
fn copy_look(state: &mut DocState, from: BodyUid, to: BodyUid) {
    if let Some(attributes) = state.body_attributes.get(&from).cloned() {
        let own = state.body_attributes.entry(to).or_default();
        own.material = attributes.material.clone();
        own.material_expr = attributes.material_expr.clone();
        own.appearance = attributes.appearance.clone();
        own.appearance_expr = attributes.appearance_expr.clone();
    }
}

/// A plate's definition in `state`, with the feature that holds it.
fn plate_def(state: &DocState, component: ComponentUid) -> Option<(FeatureUid, FramePlateDef)> {
    let feature = state.assembly.component(component)?.build.as_ref()?.part?;
    match &state.entry(feature)?.def {
        FeatureDef::FramePlate(def) => Some((feature, def.clone())),
        _ => None,
    }
}

/// Makes or changes the plates a plan says, in `state`, with all that goes
/// with them.
fn make_plates(
    state: &mut DocState,
    plan: &FramePlatePlan,
    input: &FramePlateInput,
    host: ComponentUid,
    made: &mut FramePlatesMade,
) -> Result<(), ModelError> {
    // What the plates there had: their cuts and bolts go and are made anew.
    let mut before: Vec<(FeatureUid, CapEnd)> = Vec::new();
    for c in &plan.existing {
        before.extend(plate_def(state, *c).and_then(|(_, d)| shortens(&d)));
    }
    if let Some(lead) = plan.existing.first() {
        clear_added(state, *lead);
    }
    // A level plate goes on the whole end: its miter goes.
    if plan.squares {
        let b = plan.end.is_b();
        edit_part(state, plan.member_part, |def| {
            if b {
                def.ends.b = None;
            } else {
                def.ends.a = None;
            }
        })?;
    }
    // The members' cut backs hold the thickness, one parameter for all.
    let mut thickness = input.thickness.clone();
    for (part, end) in &plan.shortened {
        let name = set_cut_back(state, *part, *end, Some(thickness))?
            .ok_or_else(|| refuse("the member's cut back has no parameter"))?;
        thickness = ValueInput::Name(name);
    }
    let host_path =
        mitcad_model::internal::links::first_path(&state.assembly, host, None).map_err(refuse)?;
    let mut lead: Option<(ComponentUid, OccurrenceUid, FeatureUid)> = None;
    let mut adds: Vec<BuildItem> = Vec::new();
    for (i, def) in plan.defs.iter().enumerate() {
        let there = plan
            .existing
            .get(i)
            .copied()
            .and_then(|c| Some((c, plate_def(state, c)?.0)));
        let title = plan.kind.title();
        let (component, new) = match there {
            Some((c, _)) => (c, false),
            None => {
                let name = state.free_component_name(&format!("{} {title}", plan.names[i]));
                (state.assembly.create(Some(&name), None), true)
            }
        };
        let placed = state
            .assembly
            .occurrences_of(component)
            .next()
            .map(|o| o.uid);
        let occurrence = match placed {
            Some(o) => o,
            None => state.assembly.place(component, host, Transform::IDENTITY),
        };
        let target = OccurrencePath(
            host_path
                .iter()
                .copied()
                .chain(std::iter::once(occurrence))
                .collect(),
        );
        let mut def = def.clone();
        def.thickness = thickness.clone();
        def.links = links_to(&plan.seen, &target);
        if let Some(link) = &mut def.plane_link {
            link.target = target;
        }
        let def = FeatureDef::FramePlate(def);
        let feature = match there {
            Some((_, feature)) => {
                state.edit_feature(feature, &def)?;
                feature
            }
            None => add_feature(state, def, component)?,
        };
        let body = BodyUid::new(feature, 0);
        if new {
            // A mated plate takes the second member's.
            let from = match &state.entry(feature).map(|e| &e.def) {
                Some(FeatureDef::FramePlate(d)) => shortens_or_covers(d).0,
                _ => plan.member_part,
            };
            copy_look(state, BodyUid::new(from, 0), body);
        }
        let joint = plate_joint(plan, feature, occurrence);
        let old = state
            .assembly
            .component(component)
            .and_then(|c| c.build.as_ref())
            .and_then(|r| r.joint)
            .filter(|j| state.position(*j).is_some());
        let joint = match old {
            Some(j) => {
                state.edit_feature(j, &FeatureDef::Joint(joint))?;
                j
            }
            None => add_feature(state, FeatureDef::Joint(joint), host)?,
        };
        if let Some(c) = state.assembly.component_mut(component) {
            c.build = Some(BuildRecord {
                role: BuildRole::FramePlate,
                part: Some(feature),
                joint: Some(joint),
                added_by: Some(lead.map_or(plan.member, |(c, _, _)| c)),
                ..BuildRecord::default()
            });
        }
        match lead {
            Some(_) => adds.push(BuildItem::Component(component)),
            None => lead = Some((component, occurrence, feature)),
        }
        made.plates.push(FramePlateMade {
            component,
            occurrence: Some(occurrence),
            kind: plan.kind,
            member: plan.member,
            end: plan.end,
            other: plan.other,
            name: state.assembly.name(component),
            new,
        });
    }
    let (lead, lead_occurrence, lead_feature) =
        lead.ok_or_else(|| refuse("the frame plate has no plate"))?;
    // Plates of the place no longer wanted (a second one).
    let surplus: BTreeSet<ComponentUid> = plan
        .existing
        .iter()
        .skip(plan.defs.len())
        .copied()
        .collect();
    if !surplus.is_empty() {
        for c in &surplus {
            free_thickness(state, *c)?;
        }
        state.delete_components(surplus);
    }
    // Ends no plate stands in the place of any more: their lengths again.
    for (part, end) in before {
        if !plan.shortened.contains(&(part, end)) {
            set_cut_back(state, part, end, None)?;
        }
    }
    // What the plate cuts of its members.
    let level = matches!(plan.defs[0].level, PlateLevel::Up | PlateLevel::Plane);
    let mut cuts: Vec<(FeatureUid, ComponentUid, Vec<OccurrenceUid>, bool, bool)> = Vec::new();
    if level {
        cuts.push((
            plan.member_part,
            plan.member,
            plan.member_root_path.clone(),
            true,
            false,
        ));
    }
    for (part, component, path) in &plan.drilled {
        cuts.push((*part, *component, path.clone(), false, true));
    }
    for (part, component, path, level, holes) in cuts {
        let cut = PlateCutDef::<ValueInput> {
            member: part,
            plate: lead_feature,
            links: links_to(&plan.seen, &OccurrencePath(path)),
            level,
            holes,
            values: Default::default(),
        };
        let cut = add_feature(state, FeatureDef::PlateCut(cut), component)?;
        adds.push(BuildItem::Feature(cut));
    }
    for piece in &plan.pieces {
        let frame = if piece.nut_side { "nut" } else { "bolt" };
        let (c, _, _) = make_piece(
            state,
            &Piece {
                source: piece.source.clone(),
                values: BTreeMap::new(),
                name: piece.name.clone(),
                kind: JointKind::Rigid,
                slide: SlideAxis::Z,
                own: piece.own.clone(),
                own_override: None,
                b: JointOrigin {
                    occurrence: OccurrencePath(vec![lead_occurrence]),
                    geometry: GeomRef::Mount {
                        feature: lead_feature,
                        name: format!("{frame}{}", piece.hole + 1),
                    },
                    direction: None,
                    frame_override: (piece.back > 0.0).then(|| FrameOverride {
                        shift: Some([0.0, 0.0, -piece.back]),
                        ..FrameOverride::default()
                    }),
                },
                flip: piece.flip,
                angle: 0.0,
                slide_value: None,
                record: BuildRecord {
                    role: BuildRole::Fastener,
                    added_by: Some(lead),
                    standard: piece.standard.clone(),
                    ..BuildRecord::default()
                },
            },
            host,
        )?;
        adds.push(BuildItem::Component(c));
        made.bolts.push(c);
    }
    if let Some(record) = state
        .assembly
        .component_mut(lead)
        .and_then(|c| c.build.as_mut())
    {
        record.adds = adds;
        record.plate = Some(given(input, plan.region));
    }
    if let Some(record) = state
        .assembly
        .component_mut(plan.member)
        .and_then(|c| c.build.as_mut())
        && !record.adds.contains(&BuildItem::Component(lead))
    {
        record.adds.push(BuildItem::Component(lead));
    }
    Ok(())
}

/// What a lead's record keeps of the command (`BuildRecord::plate`).
fn given(input: &FramePlateInput, region: Option<StandardsRegion>) -> serde_json::Value {
    let gusset = input.kind == PlateKind::Gusset;
    let mut given = serde_json::json!({
        "bolts": input.bolts,
        "fit": input.fit,
        "offset": input.offset.as_ref().filter(|_| gusset),
        "spacing": input.spacing.as_ref().filter(|_| gusset),
    });
    if let Some(region) = region.filter(|_| input.bolts.is_some()) {
        given["standards_region"] = serde_json::json!(region);
    }
    given
}

/// The rigid joint that puts a plate on its member's end.
fn plate_joint(
    plan: &FramePlatePlan,
    feature: FeatureUid,
    occurrence: OccurrenceUid,
) -> JointDef<ValueInput> {
    JointDef {
        kind: JointKind::Rigid,
        slide_axis: SlideAxis::default(),
        a: JointOrigin {
            occurrence: OccurrencePath(vec![occurrence]),
            geometry: GeomRef::Mount {
                feature,
                name: SEAT.to_owned(),
            },
            direction: None,
            frame_override: None,
        },
        b: JointOrigin {
            occurrence: OccurrencePath(plan.member_path.clone()),
            geometry: GeomRef::Mount {
                feature: plan.member_part,
                name: plan.end.frame().to_owned(),
            },
            direction: None,
            frame_override: None,
        },
        x_offset: None,
        y_offset: None,
        offset: None,
        angle: None,
        flip: true,
        limits: BTreeMap::new(),
        position: BTreeMap::new(),
        start: BTreeMap::new(),
        offset_from: Default::default(),
        gap: None,
        place: None,
        aim: None,
    }
}

/// Takes away what a lead plate added but its second plate: its cuts of
/// the members and its bolts.
fn clear_added(state: &mut DocState, lead: ComponentUid) {
    let adds = state
        .assembly
        .component(lead)
        .and_then(|c| c.build.as_ref())
        .map(|r| r.adds.clone())
        .unwrap_or_default();
    let mut features = BTreeSet::new();
    let mut bolts = BTreeSet::new();
    for item in adds {
        match item {
            BuildItem::Feature(f) if state.position(f).is_some() => {
                features.insert(f);
            }
            BuildItem::Component(c)
                if state
                    .assembly
                    .component(c)
                    .and_then(|d| d.build.as_ref())
                    .is_some_and(|r| r.role == BuildRole::Fastener) =>
            {
                bolts.insert(c);
            }
            _ => {}
        }
    }
    if !features.is_empty() {
        state.remove_features(&features);
    }
    if !bolts.is_empty() {
        state.delete_components(bolts);
    }
}

/// Makes a plate's thickness a number of its own, so that the cut back
/// that holds it can go.
fn free_thickness(state: &mut DocState, plate: ComponentUid) -> Result<(), ModelError> {
    let Some((feature, def)) = plate_def(state, plate) else {
        return Ok(());
    };
    if shortens(&def).is_none() {
        return Ok(());
    }
    let thickness = state.parameters.value(def.thickness).unwrap_or(0.0);
    if let FeatureDef::FramePlate(mut input) =
        as_input(&FeatureDef::FramePlate(def), &state.parameters)
    {
        input.thickness = ValueInput::Number(thickness);
        state.edit_feature(feature, &FeatureDef::FramePlate(input))?;
    }
    Ok(())
}

/// The plates that go with the components that go (`build_remove`): those
/// on either of their members, each with its second plate, its bolts and
/// its cuts.
pub(crate) fn plates_of_removed<K: Kernel>(
    doc: &Document<K>,
    components: &mut BTreeSet<ComponentUid>,
    features: &mut BTreeSet<FeatureUid>,
) {
    let plates = doc.frame_plates();
    let mut gone: BTreeSet<ComponentUid> = BTreeSet::new();
    for plate in &plates {
        if components.contains(&plate.member)
            || plate.other.is_some_and(|o| components.contains(&o))
            || components.contains(&plate.component)
        {
            // A second gusset goes alone; the plates of a pair together.
            gone.insert(if plate.def.kind == PlateKind::Gusset {
                plate.component
            } else {
                doc.frame_plate_lead(plate.component)
            });
        }
    }
    for lead in gone {
        components.insert(lead);
        let Some(record) = doc
            .assembly()
            .component(lead)
            .and_then(|c| c.build.as_ref())
        else {
            continue;
        };
        for item in &record.adds {
            match item {
                BuildItem::Component(c) => {
                    components.insert(*c);
                }
                BuildItem::Feature(f) => {
                    features.insert(*f);
                }
            }
        }
    }
}

/// The plates among the components that go: their members that stay get
/// their length back and lose them from what they add. Called before the
/// components are deleted.
pub(crate) fn release_plates(
    state: &mut DocState,
    components: &BTreeSet<ComponentUid>,
) -> Result<(), ModelError> {
    let plates: Vec<(ComponentUid, FramePlateDef)> = components
        .iter()
        .filter_map(|c| Some((*c, plate_def(state, *c)?.1)))
        .collect();
    let mut ends = BTreeSet::new();
    for (plate, def) in &plates {
        if let Some((part, end)) = shortens(def) {
            free_thickness(state, *plate)?;
            if state
                .entry(part)
                .is_some_and(|e| !components.contains(&e.component))
            {
                ends.insert((part, end.is_b()));
            }
        }
    }
    for (part, b) in ends {
        set_cut_back(state, part, if b { CapEnd::B } else { CapEnd::A }, None)?;
    }
    for c in &mut state.assembly.components {
        if let Some(record) = &mut c.build {
            record.adds.retain(|item| {
                !matches!(item, BuildItem::Component(p) if plates.iter().any(|(q, _)| q == p))
            });
        }
    }
    Ok(())
}

/// Refuses a `build_edit` that miters an end with a plate across it: the
/// plate goes on a square end, unless it is level.
pub(crate) fn check_plated_ends<K: Kernel>(
    doc: &Document<K>,
    component: ComponentUid,
    ends: Option<&crate::place::EndsInput>,
    shared: Option<EndFrom>,
) -> Result<(), ModelError> {
    if ends.is_none() && shared.is_none() {
        return Ok(());
    }
    let Some(part) = doc.part_info(component).and_then(|i| i.part) else {
        return Ok(());
    };
    for plate in doc.frame_plates() {
        if !matches!(plate.def.kind, PlateKind::Base | PlateKind::End)
            || plate.def.level != PlateLevel::None
        {
            continue;
        }
        let (on, end) = shortens_or_covers(&plate.def);
        if on != part {
            continue;
        }
        let cut = ends.and_then(|e| {
            if end.is_b() {
                e.b.as_ref()
            } else {
                e.a.as_ref()
            }
        });
        let mitred = match cut {
            Some(Some(cut)) => value_in(doc, &cut.angle, Unit::RAD).unwrap_or(0.0).abs() > 1e-12,
            _ => false,
        };
        if mitred || shared.is_some_and(|s| end_of(s) == end) {
            return Err(refuse(format!(
                "End {} of {} has a plate: it goes on a square end (make it level, or remove it \
                 first)",
                end.letter(),
                doc.assembly().name(component)
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_gussets_stand_half_their_spacing_either_way() {
        let number = ValueInput::Number;
        assert_eq!(spaced(None, &number(40.0)), [number(-20.0), number(20.0)]);
        assert_eq!(
            spaced(Some(&number(5.0)), &number(40.0)),
            [number(-15.0), number(25.0)]
        );
        assert_eq!(
            spaced(None, &ValueInput::Name("apart".to_owned()))[1],
            ValueInput::Name("(0 mm) + (apart) / 2".to_owned())
        );
    }
}
