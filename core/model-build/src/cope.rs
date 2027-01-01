// SPDX-License-Identifier: MIT
//! Coped ends (mitcad#7286; `reference/build.md`, "Copes"): `build_edit`'s
//! `joint` with the condition `cope` cuts a member's end to the outer
//! surface of the member it meets, by a `cope` feature of the member
//! (`features/cope.rs`) that its record lists among what it `adds`.
//!
//! The member met is the one whose surface the end's axis comes to: also
//! one it passes beside (an offset brace), which has no other condition. The
//! end first reaches past that member's middle: along sketch lines by the
//! condition Far Side of the joint, else by its own length. Several members
//! coped at one member are each cut to the ones before them in the frame's
//! order, as far as they run into each other outside it.
//!
//! Another condition takes the cope off again, and so does removing the
//! member it is cut to.

use std::collections::{BTreeMap, BTreeSet};

use crate::conditions::{
    Condition, ConditionsCrateOps, EndWrite, JointEdit, JointKind, box_placed, overlap,
};
use crate::end_meets::{EndMeetsCrateOps, Move, NEAR, Profile};
use crate::geometry::{V3, Z, cross, dot, norm, scale, sub, unit};
use crate::parts::as_input;
use crate::place::{EndFrom, add_feature, edit_joint, edit_part, refuse};
use crate::prelude::*;
use crate::{BuildItem, BuildRole};
use mitcad_model::expr::Unit;
use mitcad_model::features::cope::{CopeDef, CopeNow};
use mitcad_model::features::edge_frame::MeetSide;
use mitcad_model::features::end_cap::CapEnd;
use mitcad_model::features::{FeatureDef, OccurrencePath, ValueInput};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::internal::build::value_in;
use mitcad_model::kernel::Kernel;
use mitcad_model::links::OccurrenceLink;
use mitcad_model::transform::Transform;
use mitcad_model::{DocState, Document, ModelError};

/// How far past the other member's middle a coped end reaches at least, mm.
const PAST: f64 = 1.0;

/// What a cope of an end is, or would be, as `build_end_meets` reports it.
#[derive(Debug, Clone, PartialEq)]
pub struct CopeNote {
    /// The member it is cut to, then the coped ones it runs into.
    pub to: Vec<ComponentUid>,
    /// Whether the end is coped.
    pub coped: bool,
    /// The gap it is cut with, mm.
    pub gap: f64,
    /// The angle between the two members, radians.
    pub angle: f64,
    /// Why the end cannot be coped, in words; none when it can.
    pub problem: Option<String>,
}

/// The document's public methods of coped ends.
pub trait CopeBuild<K: Kernel> {
    /// The cope of a member's end, if it has one.
    fn cope_on(&self, component: ComponentUid, end: CapEnd) -> Option<CopeNow>;

    /// The angles of a member's coped ends (A, B), radians.
    fn cope_angles(&self, component: ComponentUid) -> [Option<f64>; 2];
}

/// The planning's own methods of coped ends.
pub(crate) trait CopeCrateOps<K: Kernel> {
    /// What coping an end of `p` is; None when it comes to no member.
    fn cope_note(&self, profiles: &[Profile], p: &Profile, end_b: bool) -> Option<CopeNote>;

    /// `build_edit`'s `joint` with the condition `cope`.
    fn set_cope(
        &mut self,
        component: ComponentUid,
        edit: &JointEdit,
    ) -> Result<Vec<String>, ModelError>;

    /// `build_edit`'s `joint` with another condition for a coped end: the
    /// cope off, then the condition.
    fn replace_cope(
        &mut self,
        component: ComponentUid,
        edit: &JointEdit,
    ) -> Result<Vec<String>, ModelError>;
}

fn end_of(end_b: bool) -> CapEnd {
    if end_b { CapEnd::B } else { CapEnd::A }
}

/// How the axis of an end passes another member's.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pass {
    /// From the end along its axis outwards to where the other's axis is
    /// nearest: negative when the end is past it.
    s: f64,
    /// Whether that is between the other member's ends.
    inside: bool,
    cos: f64,
    sin: f64,
    /// Out of the end, square to the other's axis.
    normal: V3,
}

/// How an end of `p` comes to `q`: None when it does not.
fn pass(p: &Profile, pb: bool, q: &Profile) -> Option<Pass> {
    let (pl, po, u) = p.end(pb);
    let (ql, qa, _) = q.end(false);
    let (_, qb, _) = q.end(true);
    let a = unit(sub(qb, qa))?;
    let length = norm(sub(qb, qa));
    let cos = dot(u, a);
    let sin2 = 1.0 - cos * cos;
    if sin2 < 0.0076 {
        return None;
    }
    let sin = sin2.sqrt();
    let n = unit(cross(u, a))?;
    let r = sub(qa, po);
    // Beside each other: the surfaces touch.
    let beside = dot(r, n);
    let either = |m: &Profile, at: V3, w: V3| m.reach(at, w).max(m.reach(at, scale(w, -1.0)));
    if beside.abs() >= either(p, pl, n) + either(q, ql, n) - 1e-6 {
        return None;
    }
    let (ru, ra) = (dot(r, u), dot(r, a));
    let t = (cos * ru - ra) / sin2;
    let s = ru + cos * t;
    let normal = scale(sub(u, scale(a, cos)), 1.0 / sin);
    let in_plane = unit(sub(a, scale(u, cos)))?;
    let wide = either(p, pl, in_plane);
    if t < -(wide / sin + NEAR) || t > length + wide / sin + NEAR {
        return None;
    }
    let near = either(q, ql, normal) / sin + wide * cos.abs() / sin + NEAR;
    if s.abs() > near {
        return None;
    }
    Some(Pass {
        s,
        inside: t > 0.0 && t < length,
        cos,
        sin,
        normal,
    })
}

/// How far an end of `p` moves out to lie past the middle of `q`.
fn short_of(p: &Profile, pb: bool, q: &Profile, pass: &Pass) -> f64 {
    let (pl, _, u) = p.end(pb);
    let (ql, _, _) = q.end(false);
    let middle = (q.reach(ql, pass.normal) - q.reach(ql, scale(pass.normal, -1.0))) / 2.0;
    let (_, qa, _) = q.end(false);
    let (_, qb, _) = q.end(true);
    let a = unit(sub(qb, qa)).unwrap_or(Z);
    let wide = unit(sub(a, scale(u, pass.cos)))
        .map_or(0.0, |w| p.reach(pl, w).max(p.reach(pl, scale(w, -1.0))));
    pass.s + middle / pass.sin + wide * pass.cos.abs() / pass.sin + PAST
}

/// The member an end is coped to: the nearest that runs past it, else the
/// nearest whose end it meets.
fn main_member<'p>(profiles: &'p [Profile], p: &Profile, pb: bool) -> Option<(&'p Profile, Pass)> {
    profiles
        .iter()
        .filter(|q| q.info.component != p.info.component)
        .filter_map(|q| pass(p, pb, q).map(|at| (q, at)))
        .min_by(|(_, a), (_, b)| {
            b.inside
                .cmp(&a.inside)
                .then(a.s.abs().total_cmp(&b.s.abs()))
        })
}

/// Whether two members coped at `main` run into each other outside it.
fn clash(a: (&Profile, bool), b: (&Profile, bool), main: &Profile) -> bool {
    let (Some(pa), Some(pb)) = (pass(a.0, a.1, main), pass(b.0, b.1, main)) else {
        return false;
    };
    let along = |p: (&Profile, bool)| p.0.end(p.1).2;
    // On opposite sides of it, or in line with each other.
    if dot(pa.normal, pb.normal) < -0.5 || norm(cross(along(a), along(b))) < 0.0872 {
        return false;
    }
    // Each from the main member's surface on.
    let outside = |(p, end_b): (&Profile, bool), at: &Pass| {
        let (pl, _, u) = p.end(end_b);
        let (ml, _, _) = main.end(false);
        let surface = main.reach(ml, scale(at.normal, -1.0)) / at.sin;
        let (_, ma, _) = main.end(false);
        let (_, mb, _) = main.end(true);
        let axis = unit(sub(mb, ma)).unwrap_or(Z);
        let wide = unit(sub(axis, scale(u, at.cos)))
            .map_or(0.0, |w| p.reach(pl, w).max(p.reach(pl, scale(w, -1.0))));
        let back = (surface - wide * at.cos.abs() / at.sin).max(0.0);
        let mut bounds = p.bounds;
        if end_b {
            bounds.max[2] = bounds.max[2].min(pl[2] + at.s - back);
        } else {
            bounds.min[2] = bounds.min[2].max(pl[2] - at.s + back);
        }
        (bounds.max[2] > bounds.min[2]).then(|| box_placed(&bounds, &p.world))
    };
    match (outside(a, &pa), outside(b, &pb)) {
        (Some(a), Some(b)) => overlap(&a, &b),
        _ => false,
    }
}

/// Why an end of `p` cannot be coped to `q`, in words.
fn unsuited<K: Kernel>(doc: &Document<K>, p: &Profile, end: CapEnd, q: &Profile) -> Option<String> {
    for m in [p, q] {
        if m.info.meta.role != BuildRole::Profile {
            return Some(format!("{} is no profile or tube", m.info.name));
        }
        if !m.info.slots().is_empty() {
            return Some(format!(
                "{} is a slot profile: a cope is for tubes, bars and beams",
                m.info.name
            ));
        }
    }
    let at = || format!("End {} of {}", end.letter(), p.info.name);
    if crate::tilt::is_tilted(p.info.record.tilt) {
        return Some(format!(
            "{} is tilted on its side: its ends are cut by its tilt",
            p.info.name
        ));
    }
    if doc
        .end_caps()
        .iter()
        .any(|c| c.member == p.info.component && c.end == end)
    {
        return Some(format!("{} has an end cap: remove it first", at()));
    }
    if crate::frame_plate::plate_on_end(doc, p.info.part?, end).is_some() {
        return Some(format!("{} has a plate: remove it first", at()));
    }
    None
}

impl<K: Kernel> CopeBuild<K> for Document<K> {
    fn cope_on(&self, component: ComponentUid, end: CapEnd) -> Option<CopeNow> {
        self.copes()
            .into_iter()
            .find(|c| c.component == component && c.def.end == end)
    }

    fn cope_angles(&self, component: ComponentUid) -> [Option<f64>; 2] {
        [CapEnd::A, CapEnd::B].map(|end| self.cope_angle(&self.cope_on(component, end)?))
    }
}

/// A cope planned: its member's profile and end, what it is cut to, the
/// feature it has and its gap (None: as it is).
struct Planned {
    component: ComponentUid,
    end: CapEnd,
    to: Vec<ComponentUid>,
    feature: Option<FeatureUid>,
    gap: Option<Option<ValueInput>>,
}

impl<K: Kernel> CopeCrateOps<K> for Document<K> {
    fn cope_note(&self, profiles: &[Profile], p: &Profile, end_b: bool) -> Option<CopeNote> {
        let end = end_of(end_b);
        if let Some(cope) = self.cope_on(p.info.component, end) {
            return Some(CopeNote {
                angle: self.cope_angle(&cope).unwrap_or(0.0),
                gap: cope.gap,
                to: cope.to,
                coped: true,
                problem: None,
            });
        }
        let (q, at) = main_member(profiles, p, end_b)?;
        Some(CopeNote {
            to: vec![q.info.component],
            coped: false,
            gap: 0.0,
            angle: at.sin.atan2(at.cos.abs()),
            problem: unsuited(self, p, end, q),
        })
    }

    fn set_cope(
        &mut self,
        component: ComponentUid,
        edit: &JointEdit,
    ) -> Result<Vec<String>, ModelError> {
        let end_b = edit.end == EndFrom::B;
        let end = end_of(end_b);
        let gap = edit
            .gap
            .as_ref()
            .map(|g| value_in(self, g, Unit::MM))
            .transpose()?;
        if gap.is_some_and(|g| g.is_nan() || g < 0.0) {
            return Err(refuse("the cope's gap must be zero or more"));
        }
        let profiles = self.end_profiles();
        let find = |c: ComponentUid| profiles.iter().find(|p| p.info.component == c);
        let p = find(component).ok_or_else(|| {
            refuse(format!(
                "{} is not a profile cut to length: it has no ends to cope",
                self.assembly().name(component)
            ))
        })?;
        let name = p.info.name.clone();
        let had = self.cope_on(component, end);
        // The member it is cut to: the one given, the one it is cut to now,
        // else the one it comes to.
        let given = match &edit.with {
            Some(text) => Some(self.component_by_ref(text)?),
            None => had.as_ref().and_then(|c| c.to.first().copied()),
        };
        let main =
            match given {
                Some(c) => {
                    let q = find(c).ok_or_else(|| {
                        refuse(format!(
                            "{} is not a profile cut to length: an end is coped to one",
                            self.assembly().name(c)
                        ))
                    })?;
                    if pass(p, end_b, q).is_none() {
                        return Err(refuse(format!(
                            "End {} of {name} does not come to {}",
                            end.letter(),
                            q.info.name
                        )));
                    }
                    c
                }
                None => main_member(&profiles, p, end_b)
                    .ok_or_else(|| {
                        refuse(format!(
                            "End {} of {name} comes to no other member: there is nothing to cope \
                             it to",
                            end.letter()
                        ))
                    })?
                    .0
                    .info
                    .component,
            };
        let q = find(main).ok_or_else(|| refuse("the other profile is gone"))?;
        if let Some(problem) = unsuited(self, p, end, q) {
            return Err(refuse(problem));
        }
        // A joint kept along sketch lines: the end through to the far side,
        // so that it follows; an L's other end runs through.
        let joint = self
            .joint_now(&profiles, p, end_b)
            .filter(|j| j.problem.is_none() && j.other == main);
        let mut writes = Vec::new();
        if let Some(j) = &joint {
            writes.push(EndWrite {
                component,
                end_b,
                to: Some((MeetSide::FarSide, main)),
                cut: None,
            });
            if j.kind == JointKind::L
                && let Some(qb) = j.other_end_b
                && !self.runs_through(main, qb)
            {
                writes.push(EndWrite {
                    component: main,
                    end_b: qb,
                    to: Some((MeetSide::FarSide, component)),
                    cut: None,
                });
            }
        }
        let label = format!("Cope of {name} to {}", q.info.name);
        self.taken_back_if_failed(|doc| {
            let depth = doc.undo_depth();
            let mut changed = vec!["joint".to_owned()];
            if !writes.is_empty() {
                doc.write_joints(&writes, &label)?;
                changed.push("along".to_owned());
            }
            changed.extend(doc.reach_past(component, end_b, main, &label)?);
            let planned = doc.plan_node(component, end, main, edit.gap.clone())?;
            let made = doc.write_copes(&planned, &label)?;
            for uid in made {
                if let Some(error) = doc.status(uid).and_then(|s| s.failure()) {
                    return Err(refuse(error.agent_text().to_owned()));
                }
            }
            doc.merge_undo(depth, &label);
            changed.sort();
            changed.dedup();
            Ok(changed)
        })
    }

    fn replace_cope(
        &mut self,
        component: ComponentUid,
        edit: &JointEdit,
    ) -> Result<Vec<String>, ModelError> {
        let end = end_of(edit.end == EndFrom::B);
        let name = self.assembly().name(component);
        self.taken_back_if_failed(|doc| {
            let depth = doc.undo_depth();
            let gone: Vec<FeatureUid> = doc
                .copes()
                .into_iter()
                .filter(|c| c.component == component && c.def.end == end)
                .map(|c| c.feature)
                .collect();
            // Those cut to this member at the same place are cut to the
            // rest.
            let part = doc.part_info(component).and_then(|i| i.part);
            let label = format!("Cope of {name} taken off");
            doc.apply(|state| {
                take_off(state, &gone)?;
                if let Some(part) = part {
                    drop_target(state, &BTreeSet::from([part]))?;
                }
                Ok((label.clone(), ()))
            })?;
            let changed = match doc.build_joint(component, edit) {
                Ok(changed) => changed,
                // An end that is in no joint is square without its cope.
                Err(_) if edit.condition == Condition::Square => vec!["joint".to_owned()],
                Err(e) => return Err(e),
            };
            let label = doc.undo_label().unwrap_or(&label).to_owned();
            doc.merge_undo(depth, &label);
            Ok(changed)
        })
    }
}

/// The steps of [`CopeCrateOps::set_cope`].
trait CopeSteps<K: Kernel> {
    /// Makes a member's end reach past the middle of the one it is cut to.
    fn reach_past(
        &mut self,
        component: ComponentUid,
        end_b: bool,
        main: ComponentUid,
        label: &str,
    ) -> Result<Vec<String>, ModelError>;

    /// The copes at `main` with this one: each cut to it and to those
    /// before it in the frame's order that it runs into.
    fn plan_node(
        &self,
        component: ComponentUid,
        end: CapEnd,
        main: ComponentUid,
        gap: Option<ValueInput>,
    ) -> Result<Vec<Planned>, ModelError>;

    /// Makes and changes the planned copes; their features.
    fn write_copes(
        &mut self,
        planned: &[Planned],
        label: &str,
    ) -> Result<Vec<FeatureUid>, ModelError>;
}

impl<K: Kernel> CopeSteps<K> for Document<K> {
    fn reach_past(
        &mut self,
        component: ComponentUid,
        end_b: bool,
        main: ComponentUid,
        label: &str,
    ) -> Result<Vec<String>, ModelError> {
        let profiles = self.end_profiles();
        let find = |c: ComponentUid| profiles.iter().find(|p| p.info.component == c);
        let (Some(p), Some(q)) = (find(component), find(main)) else {
            return Err(refuse("the profile is gone"));
        };
        let end = end_of(end_b);
        let short = pass(p, end_b, q).map_or(0.0, |at| short_of(p, end_b, q, &at));
        let part = p
            .info
            .part
            .ok_or_else(|| refuse(format!("{} has no derived part", p.info.name)))?;
        let mitred = p
            .info
            .def
            .as_ref()
            .is_some_and(|d| d.ends.end(end_b).is_some());
        // An end long enough stays where it is.
        let planned = if short > 1e-6 {
            let out = p.end(end_b).2;
            self.plan_move(p, end_b, short, out).map_err(|e| {
                refuse(format!(
                    "End {} of {} does not reach {}, and it cannot be made longer: {e}",
                    end.letter(),
                    p.info.name,
                    q.info.name
                ))
            })?
        } else {
            None
        };
        if planned.is_none() && !mitred {
            return Ok(Vec::new());
        }
        let length_name = p.info.meta.length.as_ref().map(|l| l.parameter.clone());
        let mut offsets: BTreeMap<FeatureUid, [Option<f64>; 2]> = BTreeMap::new();
        if let Some(Move::Along {
            frames,
            end_b,
            offset,
        }) = &planned
        {
            offsets.entry(*frames).or_default()[usize::from(*end_b)] = Some(*offset);
        }
        let frame_defs = self.frame_defs(&offsets)?;
        let mut changed = Vec::new();
        let length = match &planned {
            Some(Move::Length(l)) => Some(*l),
            Some(Move::Joint { length, .. } | Move::Grounded { length, .. }) => {
                changed.push("moved".to_owned());
                Some(*length)
            }
            Some(Move::Along { .. }) => {
                changed.push("along".to_owned());
                None
            }
            None => None,
        };
        if length.is_some() {
            changed.push("length".to_owned());
        }
        if mitred {
            changed.push("ends".to_owned());
        }
        let label = label.to_owned();
        self.apply(|state| {
            crate::trim::release_end(state, part, end_b)?;
            edit_part(state, part, |def| {
                if end_b {
                    def.ends.b = None;
                } else {
                    def.ends.a = None;
                }
                if let (Some(l), Some(name)) = (length, length_name) {
                    def.parameters.insert(name, ValueInput::Number(l));
                }
            })?;
            for (uid, def) in &frame_defs {
                state.edit_feature(*uid, def)?;
            }
            match &planned {
                Some(Move::Joint { joint, shift, .. }) => {
                    let shift = *shift;
                    edit_joint(state, *joint, |j| {
                        let mut o = j.b.frame_override.unwrap_or_default();
                        o.shift = Some(shift);
                        j.b.frame_override = Some(o);
                    })?;
                }
                Some(Move::Grounded { occurrence, by, .. }) => {
                    if let Some(o) = state.assembly.occurrence_mut(*occurrence) {
                        o.transform = Transform::translation(*by).after(&o.transform);
                    }
                }
                _ => {}
            }
            Ok((label, ()))
        })?;
        Ok(changed)
    }

    fn plan_node(
        &self,
        component: ComponentUid,
        end: CapEnd,
        main: ComponentUid,
        gap: Option<ValueInput>,
    ) -> Result<Vec<Planned>, ModelError> {
        let profiles = self.end_profiles();
        let find = |c: ComponentUid| profiles.iter().find(|p| p.info.component == c);
        let q = find(main).ok_or_else(|| refuse("the other profile is gone"))?;
        let mut node: Vec<Planned> = self
            .copes()
            .into_iter()
            .filter(|c| {
                c.to.first() == Some(&main) || (c.component == component && c.def.end == end)
            })
            .map(|c| Planned {
                component: c.component,
                end: c.def.end,
                to: c.to,
                feature: Some(c.feature),
                gap: None,
            })
            .collect();
        match node
            .iter_mut()
            .find(|c| c.component == component && c.end == end)
        {
            Some(own) => own.gap = Some(gap),
            None => node.push(Planned {
                component,
                end,
                to: Vec::new(),
                feature: None,
                gap: Some(gap),
            }),
        }
        // The frame's order: as its members were made.
        let order = |c: ComponentUid| {
            self.assembly()
                .components
                .iter()
                .position(|d| d.uid == c)
                .unwrap_or(usize::MAX)
        };
        node.sort_by_key(|c| (order(c.component), c.end));
        let mut out: Vec<Planned> = Vec::new();
        for mut cope in node {
            let mut to = vec![main];
            if let Some(p) = find(cope.component) {
                for before in &out {
                    if before.component != cope.component
                        && !to.contains(&before.component)
                        && let Some(b) = find(before.component)
                        && clash((p, cope.end.is_b()), (b, before.end.is_b()), q)
                    {
                        to.push(before.component);
                    }
                }
            }
            let same = cope.to == to && cope.gap.is_none();
            cope.to = to;
            // One that stays as it is is listed for those after it.
            if same {
                cope.feature = None;
            }
            out.push(cope);
        }
        Ok(out
            .into_iter()
            .filter(|c| c.feature.is_some() || c.gap.is_some())
            .collect())
    }

    fn write_copes(
        &mut self,
        planned: &[Planned],
        label: &str,
    ) -> Result<Vec<FeatureUid>, ModelError> {
        let host =
            mitcad_model::internal::links::first_path(self.assembly(), self.build_host(), None)
                .map_err(refuse)?;
        let place = |c: ComponentUid| -> Result<(FeatureUid, OccurrencePath), ModelError> {
            let info = self
                .part_info(c)
                .ok_or_else(|| refuse("a member of the cope is gone"))?;
            let part = info
                .part
                .ok_or_else(|| refuse(format!("{} has no derived part", info.name)))?;
            let mut path = host.clone();
            path.extend(
                self.placed_in_host(c)
                    .ok_or_else(|| refuse(format!("{} is not in the frame", info.name)))?,
            );
            Ok((part, OccurrencePath(path)))
        };
        let mut defs = Vec::new();
        for cope in planned {
            let (member, target) = place(cope.component)?;
            let mut to = Vec::new();
            let mut links = BTreeMap::new();
            let mut link = |part: FeatureUid, source: OccurrencePath| {
                links.insert(
                    BodyUid::new(part, 0),
                    OccurrenceLink {
                        source,
                        target: target.clone(),
                        position: None,
                    },
                );
            };
            link(member, target.clone());
            for c in &cope.to {
                let (part, path) = place(*c)?;
                link(part, path);
                to.push(part);
            }
            // The gap it has, by its parameter's name.
            let gap = match (&cope.gap, cope.feature) {
                (Some(Some(gap)), _) => Some(gap.clone()),
                (Some(None), None) => None,
                (_, Some(feature)) => match self
                    .feature(feature)
                    .map(|e| as_input(&e.def, self.parameters()))
                {
                    Some(FeatureDef::Cope(def)) => def.gap,
                    _ => None,
                },
                (None, None) => None,
            };
            defs.push((
                cope.component,
                cope.feature,
                CopeDef::<ValueInput> {
                    member,
                    end: cope.end,
                    to,
                    links,
                    gap,
                },
            ));
        }
        let label = label.to_owned();
        self.apply(|state| {
            let mut made = Vec::new();
            for (component, feature, def) in defs {
                let def = FeatureDef::Cope(def);
                let uid = match feature {
                    Some(uid) => {
                        state.edit_feature(uid, &def)?;
                        uid
                    }
                    None => add_feature(state, def, component)?,
                };
                if let Some(record) = state
                    .assembly
                    .component_mut(component)
                    .and_then(|c| c.build.as_mut())
                    && !record.adds.contains(&BuildItem::Feature(uid))
                {
                    record.adds.push(BuildItem::Feature(uid));
                }
                made.push(uid);
            }
            Ok((label, made))
        })
    }
}

/// Takes copes off: their features go, out of their members' records too.
fn take_off(state: &mut DocState, copes: &[FeatureUid]) -> Result<(), ModelError> {
    let gone: BTreeSet<FeatureUid> = copes
        .iter()
        .copied()
        .filter(|f| state.position(*f).is_some())
        .collect();
    if gone.is_empty() {
        return Ok(());
    }
    state.remove_features(&gone);
    for c in &mut state.assembly.components {
        if let Some(record) = &mut c.build {
            record
                .adds
                .retain(|item| !matches!(item, BuildItem::Feature(f) if gone.contains(f)));
        }
    }
    Ok(())
}

/// Takes the cope of an end of `part` off (`delete_set`): those cut to that
/// member at the same place are cut to the rest.
pub(crate) fn uncope(
    state: &mut DocState,
    cope: FeatureUid,
    part: FeatureUid,
) -> Result<(), ModelError> {
    take_off(state, &[cope])?;
    drop_target(state, &BTreeSet::from([part]))
}

/// The copes cut to these parts are cut to the others they have; one with
/// none left, or whose first is one of them, is taken off when that member
/// is gone (`release_copes`).
fn drop_target(state: &mut DocState, parts: &BTreeSet<FeatureUid>) -> Result<(), ModelError> {
    let changed: Vec<(FeatureUid, CopeDef)> = state
        .features
        .iter()
        .filter_map(|entry| match &entry.def {
            FeatureDef::Cope(def) if def.to.iter().skip(1).any(|p| parts.contains(p)) => {
                Some((entry.uid, def.clone()))
            }
            _ => None,
        })
        .collect();
    for (uid, def) in changed {
        let FeatureDef::Cope(mut input) = as_input(&FeatureDef::Cope(def), &state.parameters)
        else {
            continue;
        };
        let first = input.to[0];
        input.to.retain(|p| *p == first || !parts.contains(p));
        input
            .links
            .retain(|body, _| *body == BodyUid::new(first, 0) || !parts.contains(&body.feature));
        state.edit_feature(uid, &FeatureDef::Cope(input))?;
    }
    Ok(())
}

/// The copes of members that stay, cut to members that go (`build_remove`):
/// taken off when it is the member they are cut to first, else cut to the
/// rest. Called before the components are deleted.
pub(crate) fn release_copes(
    state: &mut DocState,
    components: &BTreeSet<ComponentUid>,
) -> Result<(), ModelError> {
    let parts: BTreeSet<FeatureUid> = components
        .iter()
        .filter_map(|c| state.assembly.component(*c)?.build.as_ref()?.part)
        .collect();
    let gone: Vec<FeatureUid> = state
        .features
        .iter()
        .filter(|entry| !components.contains(&entry.component))
        .filter_map(|entry| match &entry.def {
            FeatureDef::Cope(def) if def.to.first().is_some_and(|p| parts.contains(p)) => {
                Some(entry.uid)
            }
            _ => None,
        })
        .collect();
    take_off(state, &gone)?;
    drop_target(state, &parts)
}
