// SPDX-License-Identifier: MIT
//! New profiles along sketch lines joined to ones placed earlier
//! (mitcad#7751; `reference/build.md`, *Joining profiles placed earlier*):
//! the joints a placing with `existing` makes, one plan for the preview and
//! the placing.
//!
//! The members placed earlier along lines of the same sketch, in the same
//! occurrence, are read as the lines picked first, so the rules are those of
//! lines picked together (`conditions.rs`, [`line_joints`]): an earlier
//! member runs through at a butt, a stem stops at the near side. An earlier
//! member is joined only where it alone meets the new ones and its end is
//! free; anywhere else the new members meet each other as they do without
//! `existing`, the earlier ones stay as they are, and `notes` say why, each
//! with the occurrences of the members it is about (mitcad#7888). So
//! does an end whose joint would make the earlier member longer or shorter
//! than its part is made ([`Earlier::hold_outside`]). Each
//! contact is checked as Ends checks it (`corner`, `side`), so that Ends can
//! change what the placing made.

use crate::BuildMeta;
use crate::conditions::{
    ConditionsCrateOps, Corners, LineJoint, MemberLineOps, PlannedMember, line_joints, side,
    uncut_bounds,
};
use crate::end_meets::{EndMeetsCrateOps, Profile, Standing, corner};
use crate::geometry::{V3, norm, sub};
use crate::lines::{Line, MEET};
use crate::parts::{PartsBuild, as_input};
use crate::place::SourceUse;
use mitcad_model::features::derived_part::{EndCut, Ends};
use mitcad_model::features::edge_frame::EdgeFrameDef;
use mitcad_model::features::{FeatureDef, OccurrencePath, ValueInput};
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::notice::{Notice, NoticePlace};
use mitcad_model::parameters::ParamId;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, ModelError};
use std::collections::BTreeMap;

const JOINED: &str = "An existing profile's end already has a joint there: it is left as it is";
const CHANGED: &str =
    "An existing profile's end there was moved or cut on its own: it is left as it is";
const SEVERAL: &str =
    "An existing profile meets more than one other at a point: it is left as it is there";
const PASSES: &str =
    "An existing profile's center line passes beside a new one's: they are not joined";
const IN_LINE: &str =
    "An existing profile continues in line with a new one: their ends stay square";
const SAME_LINE: &str =
    "A picked line already has a profile: the existing one is not joined to the new ones";

const LONGER: &str =
    "An existing profile would be longer there than its component is made: it is left as it is";
const SHORTER: &str =
    "An existing profile would be shorter there than its component is made: it is left as it is";

/// A member placed earlier along a line of a sketch the picked lines are in.
pub(crate) struct Earlier {
    pub(crate) component: ComponentUid,
    /// Its path from the BUILD host.
    pub(crate) path: Vec<OccurrenceUid>,
    /// Its line from its end A to its end B, in the BUILD host.
    pub(crate) line: Line,
    /// Why its end A and its end B take no new joint; none: free.
    pub(crate) held: [Option<&'static str>; 2],
    pub(crate) standing: Standing,
    /// Its length now, mm, and what its part says of the lengths it has.
    pub(crate) length: f64,
    pub(crate) meta: BuildMeta,
    /// As the ends of planned members are worked out.
    pub(crate) planned: PlannedMember,
}

impl Earlier {
    /// Holds the ends whose joints, moving them in by `offsets`, would make
    /// the member longer or shorter than its part is made: a part is never
    /// built past its limits, so the joint would show a length the body does
    /// not have. Whether an end was held that was free.
    pub(crate) fn hold_outside(&mut self, offsets: [f64; 2]) -> bool {
        let more = -(offsets[0] + offsets[1]);
        let outside = self
            .meta
            .length
            .as_ref()
            .is_some_and(|l| l.outside(self.length + more).is_some());
        let mut held = false;
        if outside && more.abs() > 1e-6 {
            // Every end that moves the wrong way: none goes before another.
            for (end, offset) in self.held.iter_mut().zip(offsets) {
                if offset * more < -1e-9 && end.is_none() {
                    *end = Some(if more > 0.0 { LONGER } else { SHORTER });
                    held = true;
                }
            }
        }
        held
    }
}

/// The joints of a placing with members placed earlier.
pub(crate) struct Joined {
    /// `members` are the new members by their lines' order, then the
    /// earlier ones of `earlier` in its order.
    pub(crate) joints: Vec<LineJoint>,
    /// The earlier members in a joint, by their index among those given.
    pub(crate) earlier: Vec<usize>,
    /// Why earlier members that meet new ones are not joined, in words: each
    /// reason once, with those it is about by their index among those given.
    pub(crate) notes: Vec<(&'static str, Vec<usize>)>,
}

fn near(a: V3, b: V3) -> bool {
    norm(sub(a, b)) <= MEET
}

/// The members' ends at a point: each member with its end (end B: true).
fn ends_at<'a>(lines: impl Iterator<Item = &'a Line>, p: V3) -> Vec<(usize, bool)> {
    lines
        .enumerate()
        .flat_map(|(i, l)| [(i, false, l.start), (i, true, l.end)])
        .filter(|(_, _, at)| near(*at, p))
        .map(|(i, b, _)| (i, b))
        .collect()
}

fn holding<'a>(lines: impl Iterator<Item = &'a Line>, p: V3) -> Vec<usize> {
    lines
        .enumerate()
        .filter(|(_, l)| l.holds_inside(p))
        .map(|(i, _)| i)
        .collect()
}

/// The joints of new members along `lines` (each from its end A to its end
/// B, standing as `stands`) with one another and with `earlier`, as
/// `corners` treats them.
pub(crate) fn joined(
    lines: &[Line],
    stands: &[Standing],
    earlier: &[Earlier],
    corners: Corners,
) -> Joined {
    let mut joints = line_joints(lines, false, corners);
    let mut notes: Vec<(&'static str, Vec<usize>)> = Vec::new();
    let mut note = |text: &'static str, about: &[usize]| {
        let at = notes
            .iter()
            .position(|(known, _)| *known == text)
            .unwrap_or_else(|| {
                notes.push((text, Vec::new()));
                notes.len() - 1
            });
        for member in about {
            if !notes[at].1.contains(member) {
                notes[at].1.push(*member);
            }
        }
    };
    let e = earlier.len();
    if corners == Corners::None || e == 0 {
        return Joined {
            joints,
            earlier: Vec::new(),
            notes: Vec::new(),
        };
    }
    // Of the earlier members and the new ones, the earlier picked first.
    let all: Vec<Line> = earlier
        .iter()
        .map(|m| m.line.clone())
        .chain(lines.iter().cloned())
        .collect();
    let together = line_joints(&all, false, corners);
    let stands_at = |i: usize| match i.checked_sub(e) {
        Some(new) => &stands[new],
        None => &earlier[i].standing,
    };
    // Whether every end that goes somewhere meets the member it goes to, as
    // Ends finds a joint.
    let meets = |j: &LineJoint| {
        j.ends.iter().all(|end| {
            let Some((_, other)) = end.to else {
                return true;
            };
            let (p, q) = (stands_at(end.member), stands_at(other));
            match j.ends.iter().find(|o| o.member == other) {
                Some(o) => corner(p, end.end_b, q, o.end_b).is_some(),
                None => side(p, end.end_b, q).is_some(),
            }
        })
    };
    // The points where a new member may meet an earlier one: every end.
    let mut points: Vec<V3> = Vec::new();
    for l in &all {
        for p in [l.start, l.end] {
            if !points.iter().any(|q| near(*q, p)) {
                points.push(p);
            }
        }
    }
    let mut taken: Vec<LineJoint> = Vec::new();
    for p in points {
        let new_ends = ends_at(lines.iter(), p);
        let new_sides = holding(lines.iter(), p);
        let old_ends = ends_at(earlier.iter().map(|m| &m.line), p);
        let old_sides = holding(earlier.iter().map(|m| &m.line), p);
        // Only where a new member's end meets an earlier member, or an
        // earlier one's end a new one's side.
        let stem = !new_ends.is_empty() && !old_sides.is_empty();
        let at_end = !new_ends.is_empty() && !old_ends.is_empty();
        let host = !new_sides.is_empty() && !old_ends.is_empty();
        if !stem && !at_end && !host {
            continue;
        }
        // Every earlier member there.
        let met: Vec<usize> = old_ends
            .iter()
            .map(|(i, _)| *i)
            .chain(old_sides.iter().copied())
            .collect();
        let here: Vec<&LineJoint> = together.iter().filter(|j| near(j.at, p)).collect();
        match (old_sides.len(), new_sides.len()) {
            // Ends at a corner: one earlier end with the new ones.
            (0, 0) => {
                let [(i, b)] = old_ends.as_slice() else {
                    note(SEVERAL, &met);
                    continue;
                };
                if let Some(why) = earlier[*i].held[usize::from(*b)] {
                    note(why, &[*i]);
                    continue;
                }
                let Some(&j) = here.first() else {
                    note(IN_LINE, &[*i]);
                    continue;
                };
                if !meets(j) {
                    note(PASSES, &[*i]);
                    continue;
                }
                joints.retain(|own| !near(own.at, p));
                taken.push(j.clone());
            }
            // New ends at an earlier member's side: that one stays as it is.
            (1, 0) => {
                let stems: Vec<&LineJoint> = here
                    .iter()
                    .copied()
                    .filter(|j| j.members.first().is_some_and(|m| *m >= e))
                    .collect();
                if stems.iter().any(|j| !meets(j)) {
                    note(PASSES, &old_sides);
                    continue;
                }
                joints.retain(|own| !near(own.at, p));
                taken.extend(stems.into_iter().cloned());
            }
            // Earlier ends at a new member's side; the new members' own
            // ends there stay as they are.
            (0, 1) => {
                for (i, b) in &old_ends {
                    if let Some(why) = earlier[*i].held[usize::from(*b)] {
                        note(why, &[*i]);
                        continue;
                    }
                    let Some(j) = here.iter().find(|j| j.members.first() == Some(i)) else {
                        continue;
                    };
                    if meets(j) {
                        taken.push(LineJoint::clone(j));
                    } else {
                        note(PASSES, &[*i]);
                    }
                }
            }
            _ => note(SEVERAL, &met),
        }
    }
    // An earlier end that stays as drawn is not written.
    for j in &mut taken {
        j.ends.retain(|end| end.member >= e || end.to.is_some());
    }
    let mut used: Vec<usize> = taken
        .iter()
        .flat_map(|j| j.members.iter().copied())
        .filter(|m| *m < e)
        .collect();
    used.sort_unstable();
    used.dedup();
    // The new members first, then the earlier ones used.
    let index = |m: usize| match m.checked_sub(e) {
        Some(new) => new,
        None => lines.len() + used.iter().position(|u| *u == m).unwrap_or(0),
    };
    for j in &mut taken {
        for m in &mut j.members {
            *m = index(*m);
        }
        j.through = j.through.map(index);
        for end in &mut j.ends {
            end.member = index(end.member);
            end.to = end.to.map(|(to, other)| (to, index(other)));
        }
    }
    joints.extend(taken);
    Joined {
        joints,
        earlier: used,
        notes,
    }
}

/// An earlier member as a placing leaves it (mitcad#7751): what the preview
/// draws in its place.
#[derive(Debug, Clone)]
pub struct ExistingMember {
    pub component: ComponentUid,
    /// Its path from the BUILD host.
    pub path: Vec<OccurrenceUid>,
    pub name: String,
    /// Its length now and once joined, mm.
    pub was: f64,
    pub length: f64,
    /// Where it stands in the host once joined.
    pub placement: Transform,
    /// Its end cuts once joined.
    pub ends: Ends<ValueInput>,
    /// Whether the placing changes its length or its cuts.
    pub changed: bool,
    pub source: SourceUse,
    pub values: BTreeMap<String, ValueInput>,
    /// Where its end A is in its own coordinates.
    pub end_a: V3,
}

/// The document's methods of members placed earlier along sketch lines.
pub(crate) trait LineJoinOps<K: Kernel> {
    /// The members placed earlier along lines of the sketches of `sketches`
    /// in the occurrence `path` (from the BUILD host).
    fn earlier_members(&self, sketches: &[FeatureUid], path: &[OccurrenceUid]) -> Vec<Earlier>;

    /// Those of [`Self::earlier_members`] a placing along `lines` may join,
    /// with a note when a picked line has one already.
    fn joinable_members(
        &self,
        lines: &[Line],
        path: &[OccurrenceUid],
    ) -> (Vec<Earlier>, Option<Notice>);

    /// The warning `why` about earlier members, their occurrences its places
    /// (mitcad#7888): the view paints them while the pointer is over it.
    fn not_joined<'a>(&self, why: &str, members: impl IntoIterator<Item = &'a Earlier>) -> Notice;

    /// An earlier member once its ends are moved in by `offsets` (0: as it
    /// is) and cut as `cuts` says at the ends of `joined`; refused when no
    /// length is left.
    fn existing_member(
        &self,
        component: ComponentUid,
        offsets: [f64; 2],
        cuts: &[Option<EndCut<ValueInput>>; 2],
        joined: [bool; 2],
    ) -> Result<ExistingMember, ModelError>;
}

/// Why an end of a member along a line takes no new joint: it has one, or it
/// was moved or cut on its own.
fn held<K: Kernel>(
    doc: &Document<K>,
    frame: &EdgeFrameDef,
    p: &Profile,
    end_b: bool,
) -> Option<&'static str> {
    let (meets, offset) = if end_b {
        (&frame.end_meets, frame.end)
    } else {
        (&frame.start_meets, frame.start)
    };
    if meets.is_some() {
        return Some(JOINED);
    }
    let moved = |id: ParamId| doc.parameters().value(id).is_none_or(|v| v.abs() > 1e-6);
    let cut = p
        .info
        .def
        .as_ref()
        .is_some_and(|d| d.ends.end(end_b).is_some());
    (cut || offset.is_some_and(moved)).then_some(CHANGED)
}

impl<K: Kernel> LineJoinOps<K> for Document<K> {
    fn earlier_members(&self, sketches: &[FeatureUid], path: &[OccurrenceUid]) -> Vec<Earlier> {
        let mut found = Vec::new();
        for p in self.end_profiles() {
            let component = p.info.component;
            let Some((_, length)) = p.info.length else {
                continue;
            };
            let Ok(mine) = self.member_line(component) else {
                continue;
            };
            if mine.def.occurrence.0 != path {
                continue;
            }
            let Some(line) = self
                .member_lines(&[component])
                .ok()
                .and_then(|lines| lines.into_iter().next())
                .filter(|line| sketches.contains(&line.sketch))
            else {
                continue;
            };
            found.push(Earlier {
                component,
                path: p.path.clone(),
                line,
                held: [false, true].map(|b| held(self, &mine.def, &p, b)),
                standing: p.standing(),
                length,
                meta: p.info.meta.clone(),
                planned: PlannedMember {
                    edge: mine.def.edge.clone(),
                    reversed: mine.def.reversed,
                    host: mine.host,
                    world: p.world,
                    bounds: uncut_bounds(self, &p),
                },
            });
        }
        found
    }

    fn joinable_members(
        &self,
        lines: &[Line],
        path: &[OccurrenceUid],
    ) -> (Vec<Earlier>, Option<Notice>) {
        let sketches: Vec<FeatureUid> = lines.iter().map(|l| l.sketch).collect();
        let (picked, members): (Vec<Earlier>, Vec<Earlier>) = self
            .earlier_members(&sketches, path)
            .into_iter()
            .partition(|m| {
                lines
                    .iter()
                    .any(|l| (l.sketch, l.curve) == (m.line.sketch, m.line.curve))
            });
        let same = (!picked.is_empty()).then(|| self.not_joined(SAME_LINE, &picked));
        (members, same)
    }

    fn not_joined<'a>(&self, why: &str, members: impl IntoIterator<Item = &'a Earlier>) -> Notice {
        let host = self.build_host_path();
        Notice::warning(why).with_places(members.into_iter().map(|m| {
            let path = host.iter().chain(&m.path).copied().collect();
            NoticePlace::occurrence(OccurrencePath(path).to_string())
        }))
    }

    fn existing_member(
        &self,
        component: ComponentUid,
        offsets: [f64; 2],
        cuts: &[Option<EndCut<ValueInput>>; 2],
        joined: [bool; 2],
    ) -> Result<ExistingMember, ModelError> {
        let gone = || crate::place::refuse("an existing profile to join is gone");
        let p = self
            .end_profiles()
            .into_iter()
            .find(|p| p.info.component == component)
            .ok_or_else(gone)?;
        let source = p.info.source.clone().ok_or_else(gone)?;
        let (_, was) = p.info.length.ok_or_else(gone)?;
        let entry = p
            .info
            .part
            .and_then(|part| self.feature(part))
            .ok_or_else(gone)?;
        let FeatureDef::DerivedPart(def) = as_input(&entry.def, self.parameters()) else {
            return Err(gone());
        };
        let length = was - offsets[0] - offsets[1];
        if length <= 1e-6 {
            return Err(crate::place::refuse(
                "an existing profile would have no length left at its joints: \
                 choose Square, or leave the existing profiles out",
            ));
        }
        // An end not joined keeps the cut it has.
        let now = [def.ends.a.clone(), def.ends.b.clone()];
        let end = |b: usize| {
            if joined[b] {
                cuts[b].clone()
            } else {
                now[b].clone()
            }
        };
        let ends = Ends {
            a: end(0),
            b: end(1),
        };
        let changed = offsets.iter().any(|o| o.abs() > 1e-6)
            || (0..2).any(|b| joined[b] && cuts[b].is_some());
        Ok(ExistingMember {
            component,
            path: p.path.clone(),
            name: p.info.name.clone(),
            was,
            length,
            placement: p
                .world
                .after(&Transform::translation([0.0, 0.0, offsets[0]])),
            ends,
            changed,
            source: SourceUse {
                def: source,
                new: false,
                meta: p.info.meta.clone(),
                config: def.config.clone(),
                region: None,
            },
            values: def.parameters.clone(),
            end_a: p.end(false).0,
        })
    }
}
