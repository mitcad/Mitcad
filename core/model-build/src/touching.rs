// SPDX-License-Identifier: MIT
//! The profiles that touch a side without standing on its slot
//! (mitcad#7303; `reference/build.md`, "BUILD: profile assemblies",
//! *Middle of Gap*): the member a corner hangs the side from, one lying
//! across its end, a member of another side whose end meets this one. Each
//! takes its part of the side away from the free stretches (`gap.rs`) as a
//! profile standing on it does.
//!
//! Whether one touches is worked out from its box and end cuts where it is
//! now, as `junctions.rs` finds where profiles meet: what of it is right
//! above the side's plane, across the new part's width. A profile farther
//! off, one beside the side and one past its end take nothing.
//!
//! Where it starts and ends along the side is kept as an expression of the
//! slides, offsets and lengths of the joints between the two, so that a
//! part centred against it follows them; a member at rest with the side
//! needs no parameter and is a number.

use std::collections::{BTreeMap, BTreeSet};

use mitcad_model::Document;
use mitcad_model::features::{FeatureDef, FrameOverride, GeomRef};
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::internal::joints::{absolute_override, alignment, apply_override};
use mitcad_model::joints::Motion;
use mitcad_model::kernel::Kernel;
use mitcad_model::parameters::ParamId;
use mitcad_model::transform::Transform;

use crate::BuildRole;
use crate::gap::{Boundary, Standing, slide_param};
use crate::geometry::{V3, add, inverse, parts, scale, z_axis};
use crate::junctions::material_corners;
use crate::parts::PartInfo;
use crate::place::Target;
use crate::prelude::*;

/// Within this of the side's plane a profile touches it, mm (as
/// `junctions.rs` has it); no more than this along or across the side is
/// no contact.
const TOUCH: f64 = 1e-3;

/// A direction within this of square or parallel counts as it.
const SQUARE: f64 = 1e-6;

/// The profiles touching the side `slot` of `target` within `across` (the
/// new part's reach across the slot; the whole side without it), but those
/// whose own joint is on a side of the target (`standing_on` has the ones
/// in the way) and `except`; and none that moves with `except`, which
/// would make a cycle.
pub(crate) fn touching<K: Kernel>(
    doc: &Document<K>,
    target: &Target,
    slot: &str,
    across: Option<(f64, f64)>,
    except: Option<ComponentUid>,
) -> Vec<Standing> {
    let (Some((length_id, length)), Some(slot_local)) =
        (target.info.length, target.info.mount(slot))
    else {
        return Vec::new();
    };
    let Some(side) = doc.part_bounds(target.info.component) else {
        return Vec::new();
    };
    // Across the side: its own width, and the new part's on it.
    let to_slot = inverse(slot_local);
    let wide = side
        .corners()
        .map(|c| to_slot.apply_point(c)[1])
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), y| {
            (lo.min(y), hi.max(y))
        });
    let across = across.map_or(wide, |(lo, hi)| (lo.max(wide.0), hi.min(wide.1)));
    let to_lane = inverse(&target.placement.after(slot_local));
    let avoid = except.and_then(|c| slide_param(doc, c));
    let mut own: Option<Chain> = None;
    let mut out = Vec::new();
    for (component, path) in profiles_in_host(doc) {
        if component == target.info.component || Some(component) == except {
            continue;
        }
        let Some(bounds) = doc.part_bounds(component) else {
            continue;
        };
        let local = to_lane.after(&doc.path_transform(&path));
        let place = |c: V3| local.apply_point(c);
        // Its whole box first: most profiles are nowhere near the side.
        let whole: Vec<V3> = bounds.corners().map(place).collect();
        if footprint(&whole, across, length).is_none() {
            continue;
        }
        let Some(info) = doc.part_info(component) else {
            continue;
        };
        if placed_on(doc, &info, target) {
            continue;
        }
        let long = info
            .length
            .map_or(bounds.max[2] - bounds.min[2], |(_, l)| l);
        let material: Vec<V3> = material_corners(&bounds, &doc.cut_planes(&info, long))
            .into_iter()
            .map(place)
            .collect();
        let Some((near, far)) = footprint(&material, across, length) else {
            continue;
        };
        let Some(chain) = chain(doc, &path) else {
            continue;
        };
        if own.is_none() {
            own = self::chain(doc, &target.path);
        }
        let Some(own) = &own else {
            return out;
        };
        let axis = z_axis(&local);
        let (mut near_terms, mut far_terms) = (BTreeMap::new(), BTreeMap::new());
        if chain.root == own.root || !(chain.held || own.held) {
            let mut shifts = chain.shifts;
            for (id, v) in &own.shifts {
                let at = shifts.entry(*id).or_insert([0.0; 3]);
                *at = add(*at, scale(*v, -1.0));
            }
            for (id, v) in shifts {
                let k = along_side(to_lane.apply_vector(v), axis);
                if k != 0.0 {
                    near_terms.insert(id, k);
                    far_terms.insert(id, k);
                }
            }
            // One lying along the side also ends where its length does.
            if let Some((id, _)) = info.length {
                if axis[0] > 1.0 - SQUARE {
                    *far_terms.entry(id).or_insert(0.0) += 1.0;
                } else if axis[0] < SQUARE - 1.0 {
                    *near_terms.entry(id).or_insert(0.0) -= 1.0;
                }
            }
        } else if far >= length - TOUCH {
            // Joined by something other than profiles (sketch lines): one
            // at the side's end B stays with that end.
            far_terms.insert(length_id, 1.0);
            if near > TOUCH {
                near_terms.insert(length_id, 1.0);
            }
        }
        if avoid.is_some_and(|on| {
            near_terms
                .keys()
                .chain(far_terms.keys())
                .any(|id| follows(doc, *id, on))
        }) {
            continue;
        }
        out.push(Standing {
            component,
            near: boundary(doc, near, &near_terms),
            far: boundary(doc, far, &far_terms),
        });
    }
    out
}

/// Where the convex body of `corners` (in the side's frame: x along it, y
/// across, z off it) stands on the side: its reach along the side right
/// above its plane, within `across`; None when it does not touch the side
/// there or only past its ends (it is `length` long).
fn footprint(corners: &[V3], across: (f64, f64), length: f64) -> Option<(f64, f64)> {
    // The section at TOUCH above the plane: a body that starts no higher
    // reaches it, one that ends at the plane (beside the side) does not.
    let mut section: Vec<[f64; 2]> = Vec::new();
    for (i, p) in corners.iter().enumerate() {
        for q in &corners[i + 1..] {
            let (a, b) = (p[2] - TOUCH, q[2] - TOUCH);
            if (a <= 0.0) != (b <= 0.0) {
                let t = a / (a - b);
                section.push([p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]);
            }
        }
    }
    // What of it is within `across`: the section is convex, so its points
    // there and where the lines between its points cross the two edges
    // reach as far as it does.
    let mut within: Vec<[f64; 2]> = Vec::new();
    for (i, p) in section.iter().enumerate() {
        if across.0 <= p[1] && p[1] <= across.1 {
            within.push(*p);
        }
        for q in &section[i + 1..] {
            for edge in [across.0, across.1] {
                let (a, b) = (p[1] - edge, q[1] - edge);
                if (a < 0.0 && b > 0.0) || (a > 0.0 && b < 0.0) {
                    within.push([p[0] + (q[0] - p[0]) * (a / (a - b)), edge]);
                }
            }
        }
    }
    let reach = |axis: usize| {
        within
            .iter()
            .map(|p| p[axis])
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(v), hi.max(v))
            })
    };
    let ((near, far), (low, high)) = (reach(0), reach(1));
    (high - low > TOUCH && far.min(length) - near.max(0.0) > TOUCH).then_some((near, far))
}

/// How far along the side a move by `v` (in the side's frame) takes the
/// place where a profile with the axis `axis` stands on it: a profile that
/// leans meets the side farther along when it moves off it. Clean of
/// rounding.
fn along_side(v: V3, axis: V3) -> f64 {
    let mut k = v[0];
    if axis[2].abs() > SQUARE {
        k -= v[2] * axis[0] / axis[2];
    }
    let k = (k * 1e9).round() / 1e9;
    if k == 0.0 { 0.0 } else { k }
}

/// A place along the side now at `at`, kept as `terms` of the design's
/// parameters and what is left.
fn boundary<K: Kernel>(doc: &Document<K>, at: f64, terms: &BTreeMap<ParamId, f64>) -> Boundary {
    let params = doc.parameters();
    let mut plus = at;
    let mut named = Vec::new();
    for (id, k) in terms {
        if let Some(value) = params.value(*id)
            && *k != 0.0
        {
            plus -= k * value;
            named.push((params.name(*id), *k));
        }
    }
    Boundary {
        at,
        terms: named,
        plus,
    }
}

/// The BUILD profiles in the BUILD host with the path each is placed by
/// ([`PartsBuild::placed_in_host`]'s), the host's tree walked once.
fn profiles_in_host<K: Kernel>(doc: &Document<K>) -> Vec<(ComponentUid, Vec<OccurrenceUid>)> {
    let assembly = doc.assembly();
    let children = assembly.children_by_parent();
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    let mut todo: Vec<(ComponentUid, Vec<OccurrenceUid>)> = vec![(doc.build_host(), Vec::new())];
    while let Some((component, path)) = todo.pop() {
        let profile = assembly
            .component(component)
            .and_then(|c| c.build.as_ref())
            .is_some_and(|b| b.role == BuildRole::Profile);
        if profile && !path.is_empty() && seen.insert(component) {
            out.push((component, path.clone()));
        }
        if path.len() > 32 {
            continue;
        }
        for o in children.get(&component).into_iter().flatten() {
            let mut next = path.clone();
            next.push(o.uid);
            todo.push((o.component, next));
        }
    }
    out
}

/// Whether a part's own joint is on a side of `target`: its slot says
/// whether it is in the way there.
fn placed_on<K: Kernel>(doc: &Document<K>, info: &PartInfo, target: &Target) -> bool {
    let joint = info.record.joint.and_then(|j| doc.feature(j));
    let Some(FeatureDef::Joint(j)) = joint.map(|e| &e.def) else {
        return false;
    };
    let on_side = matches!(&j.b.geometry, GeomRef::Mount { name, .. } if target.info.is_side(name));
    on_side && j.b.occurrence.0 == target.path
}

/// What moves a part: how far each parameter of the joints it hangs from
/// takes it, per mm, in the BUILD host's coordinates; the profile they
/// start from; and whether that one is `held` by something that is no
/// profile (a sketch line, a face).
struct Chain {
    shifts: BTreeMap<ParamId, V3>,
    root: ComponentUid,
    held: bool,
}

/// The [`Chain`] of the part at `path`: its joint, the joint of the
/// profile that puts it on, and so on. None for no BUILD part.
fn chain<K: Kernel>(doc: &Document<K>, path: &[OccurrenceUid]) -> Option<Chain> {
    let mut part = doc.target(path)?;
    let mut shifts: BTreeMap<ParamId, V3> = BTreeMap::new();
    let mut held = false;
    let mut seen = BTreeSet::new();
    while seen.insert(part.info.component) {
        let Some(joint) = part.info.record.joint else {
            break;
        };
        let Some((parent, moves)) = joint_moves(doc, &part, joint) else {
            held = true;
            break;
        };
        for (id, v) in moves {
            let at = shifts.entry(id).or_insert([0.0; 3]);
            *at = add(*at, v);
        }
        part = parent;
    }
    Some(Chain {
        shifts,
        root: part.info.component,
        held,
    })
}

/// The profile a part's joint puts it on, and how the joint's parameters
/// and the two lengths move the part: its slide along the joint's axis,
/// its offsets, end B of the one it is on, its own end B. None when the
/// joint puts it on no BUILD part's frame.
fn joint_moves<K: Kernel>(
    doc: &Document<K>,
    part: &Target,
    joint: FeatureUid,
) -> Option<(Target, Vec<(ParamId, V3)>)> {
    let entry = doc.feature(joint)?;
    let FeatureDef::Joint(j) = &entry.def else {
        return None;
    };
    if entry.component != doc.build_host() || j.a.occurrence.0 != part.path {
        return None;
    }
    let (GeomRef::Mount { name: own, .. }, GeomRef::Mount { name: on, .. }) =
        (&j.a.geometry, &j.b.geometry)
    else {
        return None;
    };
    let parent = doc.target(&j.b.occurrence.0)?;
    let frame = turned(parent.info.mount(on)?, j.b.frame_override.as_ref())?;
    let frame = parent.placement.after(&frame);
    let mut moves = Vec::new();
    let [_, x, y, z] = parts(&frame);
    for (motion, id) in &j.position {
        match motion {
            Motion::Tx => moves.push((*id, x)),
            Motion::Ty => moves.push((*id, y)),
            Motion::Tz => moves.push((*id, z)),
            Motion::Rx | Motion::Ry | Motion::Rz => {}
        }
    }
    let angle = j
        .angle
        .and_then(|id| doc.parameters().value(id))
        .unwrap_or(0.0);
    let [_, x, y, z] = parts(&frame.after(&alignment(angle, 0.0, false)));
    for (id, along) in [(j.x_offset, x), (j.y_offset, y), (j.offset, z)] {
        if let Some(id) = id {
            moves.push((id, along));
        }
    }
    if let Some(id) = end_length(&parent.info, on, j.b.frame_override.as_ref()) {
        moves.push((id, z_axis(&parent.placement)));
    }
    if let Some(id) = end_length(&part.info, own, j.a.frame_override.as_ref()) {
        moves.push((id, scale(z_axis(&part.placement), -1.0)));
    }
    Some((parent, moves))
}

/// A mount frame as a joint's override turns and moves it.
fn turned(local: &Transform, o: Option<&FrameOverride>) -> Option<Transform> {
    match o {
        Some(o) => apply_override(local, &absolute_override(local, o)).ok(),
        None => Some(*local),
    }
}

/// The length parameter that carries a part's frame `name`, its end B's;
/// None for a frame that stays where it is, and for one whose override
/// gives it an origin of its own.
fn end_length(info: &PartInfo, name: &str, o: Option<&FrameOverride>) -> Option<ParamId> {
    if o.is_some_and(|o| o.origin.is_some() && o.relative.is_none()) {
        return None;
    }
    let (id, length) = info.length?;
    let at = info.mount(name)?.translation[2];
    (info.frame_kind(name) == "end" && length > TOUCH && (at - length).abs() < TOUCH).then_some(id)
}

/// Whether the parameter `id` follows `on`: through expressions, and for a
/// bound length also through what moves the two parts it is measured
/// between.
fn follows<K: Kernel>(doc: &Document<K>, id: ParamId, on: ParamId) -> bool {
    let params = doc.parameters();
    let mut todo = vec![id];
    let mut seen = BTreeSet::new();
    while let Some(p) = todo.pop() {
        if p == on {
            return true;
        }
        if !seen.insert(p) {
            continue;
        }
        if let Some(param) = params.get(p) {
            todo.extend(param.dependencies().iter().copied());
        }
        let owner = params.owner(p).and_then(|f| doc.feature(f));
        if let Some(FeatureDef::BoundLength(b)) = owner.map(|e| &e.def)
            && b.parameter == p
        {
            todo.extend(b.from.shift.values().copied());
            todo.extend(b.add);
            for path in [&b.from.occurrence.0, &b.to.occurrence.0] {
                if let Some(chain) = chain(doc, path) {
                    todo.extend(chain.shifts.into_keys());
                }
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The corners of a box.
    fn body(min: V3, max: V3) -> Vec<V3> {
        mitcad_model::kernel::BoundingBox { min, max }
            .corners()
            .collect()
    }

    fn near(found: Option<(f64, f64)>, expected: (f64, f64)) -> bool {
        found.is_some_and(|(a, b)| (a - expected.0).abs() < 1e-9 && (b - expected.1).abs() < 1e-9)
    }

    #[test]
    fn only_what_touches_the_side_across_the_part_leaves_a_footprint() {
        let across = (-15.0, 15.0);
        // Its end on the side, and one that reaches into it (a miter).
        let end = body([0.0, -15.0, 0.0], [30.0, 15.0, 400.0]);
        assert!(near(footprint(&end, across, 1000.0), (0.0, 30.0)));
        let into = body([970.0, -15.0, -30.0], [1000.0, 15.0, 400.0]);
        assert!(near(footprint(&into, across, 1000.0), (970.0, 1000.0)));
        // Off the side, however little a person sees of it; beside it, flush
        // with its plane; past its end; on the other slot.
        for (min, max) in [
            ([0.0, -15.0, 0.1], [30.0, 15.0, 400.0]),
            ([0.0, -15.0, -30.0], [30.0, 15.0, 0.0]),
            ([-30.0, -15.0, -30.0], [0.0, 15.0, 400.0]),
            ([1000.0, -15.0, -30.0], [1030.0, 15.0, 400.0]),
            ([0.0, 15.0, 0.0], [30.0, 45.0, 400.0]),
        ] {
            assert_eq!(footprint(&body(min, max), across, 1000.0), None, "{min:?}");
        }
        // Partly in the part's way across: as far along as it is there.
        let partly = body([100.0, 10.0, 0.0], [130.0, 60.0, 400.0]);
        assert!(near(footprint(&partly, across, 1000.0), (100.0, 130.0)));
    }

    #[test]
    fn a_leaning_profile_meets_the_side_farther_along_as_it_moves_off() {
        let s = std::f64::consts::FRAC_1_SQRT_2;
        // Square to the side only a move along it counts.
        assert_eq!(along_side([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]), 1.0);
        assert_eq!(along_side([0.0, 0.0, 1.0], [0.0, 0.0, 1.0]), 0.0);
        // At 45 degrees towards end B a move off the side takes the foot as
        // far back; one along its own axis leaves the foot where it is.
        assert_eq!(along_side([0.0, 0.0, 1.0], [s, 0.0, s]), -1.0);
        assert_eq!(along_side([s, 0.0, s], [s, 0.0, s]), 0.0);
    }
}
