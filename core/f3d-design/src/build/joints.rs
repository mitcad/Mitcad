// SPDX-License-Identifier: MIT
//! Joints, as-built joints, joint origins and ground items (mitcad#66)
//! *(read from the corpus' joints, as-built joints and joint origins, whose
//! stored occurrence placements check the frames, and the reference
//! model with a ground item; no reference model has a joint)*.
//!
//! A joint ([`JOINT`], class versions 3 to 5) after its root part:
//!
//! ```text
//! u8 opposed | 2 bytes (version 3), 10 bytes (version 4) or 11 bytes
//!              (version 5)
//! 2 × side: ref geometry | 6 bytes (versions 4, 5) | u8 1 (no matrix) or
//!           u8 0 + f64[16] frame | [str16 GUID (later writers)]
//! u32 0 | refs alignAngle, alignOffsetZ, alignOffsetX, alignOffsetY
//! 6 bytes | u32 2 | 2 × ref placement | ref state | ...
//! ```
//!
//! *(Version 5: every joint of the reported assembly package's designs
//! that have it, 56 in three designs, reads with the eleven bytes, its
//! sides' frames and the placements' frames agreeing as in version 4; with
//! ten, no side read, mitcad#2530.)*
//!
//! A side's geometry is a frame input ([`FRAME_INPUT`]: the frame and the
//! key point and direction inputs it was built from, with the faces and
//! edges they name), a joint origin ([`JOINT_ORIGIN`]), or an entity input
//! whose target is in another document (a fastener's origin; no matrix:
//! the frame is the identity of its component). The stored frames are in
//! the side's component. The two placements ([`PLACEMENT`]) give each
//! side's occurrence (a path of occurrence GUIDs, from the joint's
//! component down) and a frame: side one's frame with the alignment
//! applied, side two's frame. With the occurrences' placements after the
//! joint (`placements.rs`), `world(one) · frame one ·
//! Rx(π if opposed) · T(−offset) · Rz(−angle) = world(two) · frame two`
//! *(the joint test model's rigid joints at 30°, flipped and not,
//! mitcad#81)*; `opposed` is the joint's flip (`isFlipped`): without it
//! the frames' z axes point the same way.
//!
//! The state ([`JOINT_STATE`]) gives the motion: `u8 1 | u32 n | n × (ref
//! occurrence, u32) | u8 f | [u32 if f = 1] | 6 × (u32 0, or u32 1 +
//! 51-byte motion) | u32 type | u32 ordinal | u8 | u32 placements`. The six
//! slots are the turns about x, y, z and the slides along x, y, z
//! ([`MOTION_SLOTS`]); a motion holds its maximum, minimum and rest values
//! (f64 at 23, 31, 39, whether enabled or not) and an axis code (u8 at
//! 47), not the current value *(the joint test model, mitcad#81: its
//! current values are only in the occurrences' placements and a captured
//! position's parameters)*. An occurrence of the list may be a null
//! reference (`00`) or one into another document in the older form of the
//! context ([`older_context_end`]).
//!
//! Class version 4 (designs saved by builds up to 2.0.9305) has no type:
//! `... | u8 f | [u32 if f = 1] | u32 ordinal | u8 | 6 × (u32 0, or u32 1 +
//! 51-byte motion) | u32 placements`. The type follows from the slots
//! filled ([`kind_of_slots`]), as the states with a type have them *(the
//! corpora's states of class versions 5 and 6: none rigid or a rigid
//! group, `rz` revolute, one slide a slider, `rz tz` cylindrical, `rz tx`
//! pin-slot, `rz tx ty` planar, `rx ry rz` ball; the older states of the
//! reported assembly package: revolutes, a slider and rigid ones,
//! mitcad#2530)*. Without a type, an as-built joint without motions is a
//! rigid group where it has more than two members (with two, a rigid
//! as-built joint holds them the same way).
//!
//! An as-built joint ([`AS_BUILT_JOINT`]): `ref frame input or 00 | ref
//! placement of the geometry | u32 n | n limit parameters | u32 c | c ×
//! placement | ref state | ...`; its occurrences are the first two of the
//! `c` placements, whose frames record the placement of each occurrence
//! relative to the joint's frame. With the motion type 11 the item is a
//! rigid group (`RigidGroup`): its members are the `c` placements' paths
//! (with "include children", the members' children are listed too), each
//! frame the group's frame in that member's component.
//!
//! A ground item ([`GROUND_OCCURRENCE`]) refers to a placement whose path
//! names the grounded occurrence (the reference model's ground item names
//! the occurrence its dump grounds): `root part | u8 grounded | ref
//! placement | ...`. The byte is 1 on an item that grounds its occurrence
//! and 0 on one that frees it again (an unground item, mitcad#2706)
//! *(read from the reported assembly package: a planetary gear assembly's
//! 43 ground items take each of its 15 occurrences in turn 1, 0, 1, 0 …,
//! never twice the same in a row, and its top design grounds its shell and
//! frees it again; every ground item of the reference models and the
//! corpus has 1)*. An occurrence is grounded where its last ground item
//! grounds it ([`grounded`]).
//!
//! A captured position ([`SNAPSHOT`], mitcad#75) lists placements, each
//! with the occurrence's matrix in the item's component *(read from the
//! designs whose joints and as-built joints after a captured position hold
//! at its matrices)*. A path level ([`CONTEXT_LEVEL`]) names `n`
//! occurrences: one in the file, several for a path inside a component of
//! another document *(captured positions of an inserted assembly's
//! parts)*. A captured position of joints' values lists those before its
//! placements ([`snapshot_entries`], mitcad#3003). A path may name an
//! occurrence by a GUID that no occurrence object of the file holds: one
//! the design no longer has *(the reported assembly package's top design:
//! its three rigid groups name only such occurrences, of components that
//! no occurrence of the design places and whose documents are not in the
//! package; two early captured positions name one of a component whose
//! two occurrences in the design were inserted after them, and the
//! timeline's insert items skip the numbers of the inserts deleted)*.

use std::collections::HashMap;

use serde_json::{Map, Value, json};

use super::super::classes::*;
use super::super::decode::{self, ParameterEntry, TimelineEntry};
use super::super::ir::*;
use super::super::recipe;
use super::super::stream::{
    Segment, f64_at, f64s_at, header_end, older_context_end, str16_at, u32_at,
};
use super::{Builder, edge_input, face_input, inputs_of, json_value, paramref, rigid_matrix};

/// Occurrence and component objects by the GUIDs the occurrence paths
/// name: every GUID-shaped `str16` of the objects, kept where only one
/// object of the class has it.
#[derive(Default)]
pub(super) struct Guids {
    occurrences: HashMap<String, Option<u64>>,
    components: HashMap<String, Option<u64>>,
}

/// The 36-character `str16` values of object data, in order.
pub(super) fn guid_strings(d: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut p = 0;
    while p + 4 < d.len() {
        if u32_at(d, p) == Some(36)
            && let Some((s, e)) = str16_at(d, p)
        {
            if is_guid(&s) {
                out.push(s.to_lowercase());
            }
            p = e;
        } else {
            p += 1;
        }
    }
    out
}

fn is_guid(s: &str) -> bool {
    s.len() == 36
        && s.char_indices().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// The text keys of object data, in order, lower case: the `str16` values
/// of 3 to 256 characters with a `|` and no control character. The parts
/// a circuit board places are occurrences named by such a key (a library,
/// a package and two numbers before the part's name), and the occurrence
/// paths of other documents name them by it, not by a GUID (mitcad#2530:
/// 367 of the 409 keys the reported assembly package's paths name are
/// keys of its occurrences; the others' boards are not in the package).
pub(crate) fn text_keys(d: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut p = 0;
    while p + 4 < d.len() {
        if u32_at(d, p).is_some_and(|n| (3..=256).contains(&n))
            && let Some((s, e)) = str16_at(d, p)
            && s.contains('|')
            && !s.chars().any(char::is_control)
        {
            out.push(s.to_lowercase());
            p = e;
        } else {
            p += 1;
        }
    }
    out
}

/// What an occurrence object goes by in occurrence paths: its GUIDs, then
/// its text keys ([`text_keys`]).
pub(crate) fn occurrence_keys(d: &[u8]) -> Vec<String> {
    let mut out = guid_strings(d);
    out.extend(text_keys(d));
    out
}

impl Guids {
    pub(super) fn new(seg: &Segment) -> Self {
        let mut out = Self::default();
        for (class, map) in [
            (OCCURRENCE, &mut out.occurrences),
            (COMPONENT, &mut out.components),
        ] {
            for o in seg.objects_of(class) {
                let d = seg.data(o);
                let keys = if class == OCCURRENCE {
                    occurrence_keys(d)
                } else {
                    guid_strings(d)
                };
                for g in keys {
                    map.entry(g)
                        .and_modify(|v| {
                            if *v != Some(o.id) {
                                *v = None;
                            }
                        })
                        .or_insert(Some(o.id));
                }
            }
        }
        out
    }
}

/// One level of an occurrence path ([`CONTEXT_LEVEL`]).
#[derive(Debug, PartialEq)]
pub(crate) struct Level {
    /// The GUIDs (or text keys, [`text_keys`]) of the occurrences, lower
    /// case, from the outermost down: one for a level in the file, several
    /// for a path inside a component of another document *(captured
    /// positions of an inserted assembly's parts)*, none for the component
    /// itself.
    pub occurrences: Vec<String>,
    /// The GUID of the component the (first) occurrence sits in.
    pub context: Option<String>,
}

/// A level: `u32 n`, `n` occurrences, then the document and the component
/// the last one places, 8 bytes, the document and the component the first
/// one sits in, each a `str16`. An occurrence is a GUID, or the text key of
/// a part a circuit board placed (mitcad#2530), and so may the component
/// be; the documents and the component sat in are GUIDs. Read as laid out,
/// else by the GUIDs it holds *(the levels of the reported assembly
/// package and the corpora: where the GUIDs read a level, the layout reads
/// the same; it also reads the 2270 and 26 levels the GUIDs did not, which
/// were dropped and their paths cut short)*.
pub(crate) fn level(seg: &Segment, id: u64) -> Option<Level> {
    let d = seg.data_of(id);
    let p = seg.root_part(d)?.end;
    let n = u32_at(d, p)? as usize;
    laid_out_level(d, p + 4, n).or_else(|| guid_level(d, p, n))
}

/// A level as laid out ([`level`]), its `n` occurrences from `q`.
fn laid_out_level(d: &[u8], mut q: usize, n: usize) -> Option<Level> {
    if n > 64 {
        return None;
    }
    let mut occurrences = Vec::with_capacity(n);
    for _ in 0..n {
        let (s, e) = str16_at(d, q)?;
        if s.is_empty() {
            return None;
        }
        occurrences.push(s.to_lowercase());
        q = e;
    }
    let mut fields = Vec::with_capacity(4);
    for k in 0..4 {
        if k == 2 {
            q += 8;
        }
        let (s, e) = str16_at(d, q)?;
        fields.push(s);
        q = e;
    }
    (is_guid(&fields[0]) && is_guid(&fields[2]) && is_guid(&fields[3])).then(|| Level {
        occurrences,
        context: Some(fields[3].to_lowercase()),
    })
}

/// A level by the GUIDs it holds after `p`: those of `n` occurrences, of
/// the document and the component the last one places, then of the
/// document and the component the first one sits in.
fn guid_level(d: &[u8], p: usize, n: usize) -> Option<Level> {
    let g = guid_strings(&d[p..]);
    match n {
        0 if g.len() >= 3 => Some(Level {
            occurrences: Vec::new(),
            context: Some(g[2].clone()),
        }),
        1..=64 if g.len() >= n + 4 => Some(Level {
            occurrences: g[..n].to_vec(),
            context: Some(g[n + 3].clone()),
        }),
        _ => None,
    }
}

/// A rigid matrix at `p`: `f64[16]` row-major, last row `0 0 0 1`.
fn matrix_at(d: &[u8], p: usize) -> Option<Mat4> {
    f64s_at(d, p, 16)?;
    rigid_matrix(&d[p..p + 128])
}

/// The end of a reference at `p` that need not resolve (a null reference,
/// one to a deleted object, or one through an assembly context to another
/// document, in the newer or the older form of the context).
fn any_ref_end(seg: &Segment, d: &[u8], p: usize) -> Option<usize> {
    if let Some(r) = seg.ref_at(d, p) {
        return Some(r.end);
    }
    match *d.get(p)? {
        0 => return Some(p + 1),
        1 => {}
        _ => return None,
    }
    let q = p + 9 + if seg.long_refs { 40 } else { 0 };
    if let Some(end) = older_context_end(d, q) {
        return Some(end);
    }
    match d.get(q..q + 2)? {
        [0, 0] => Some(q + 2),
        [1, _] => Some(q + 51),
        _ => None,
    }
}

/// A joint's or as-built joint's state ([`JOINT_STATE`]).
#[derive(Debug, PartialEq)]
pub(crate) struct JointState {
    /// The motion's type code.
    pub kind: u32,
    /// The free motions, in the order of [`MOTION_SLOTS`]: the slot's
    /// motion, the axis code and the stored limits (maximum, minimum, rest;
    /// raw values, whether enabled or not).
    pub motions: Vec<Motion>,
    pub ordinal: u32,
    /// The type was stored (class versions 5 and later); else it follows
    /// from the slots filled, and a state without motions may be a rigid
    /// group as well as a rigid joint.
    pub typed: bool,
}

/// A free motion of a joint state.
#[derive(Debug, PartialEq)]
pub(crate) struct Motion {
    /// `rx`, `ry`, `rz`, `tx`, `ty` or `tz`.
    pub motion: &'static str,
    pub axis: u8,
    pub limits: [f64; 3],
}

/// The six motion slots of a joint state, in their order *(the joint test
/// model: a revolute's turn is in the third slot, sliders along x, y and
/// z in the fourth to sixth, a ball's three turns in the first three)*.
pub(super) const MOTION_SLOTS: [&str; 6] = ["rx", "ry", "rz", "tx", "ty", "tz"];

/// A joint's or as-built joint's state, in the layout of its class version.
pub(super) fn joint_state(seg: &Segment, id: u64) -> Option<JointState> {
    if seg.guid_of(id) != Some(JOINT_STATE) {
        return None;
    }
    let o = seg.object(id)?;
    let typed = seg.version(o)? >= 5;
    let d = seg.data(o);
    let mut p = header_end(d)?;
    if *d.get(p)? != 1 {
        return None;
    }
    let n = u32_at(d, p + 1)?;
    if n > 10_000 {
        return None;
    }
    p += 5;
    for _ in 0..n {
        p = any_ref_end(seg, d, p)? + 4;
    }
    let f = *d.get(p)?;
    if f > 1 {
        return None;
    }
    p += 1 + if f == 1 { 4 } else { 0 };
    // Class version 4: the ordinal and a byte before the slots.
    let ordinal = if typed {
        None
    } else {
        let ordinal = u32_at(d, p)?;
        p += 5;
        Some(ordinal)
    };
    let mut motions = Vec::new();
    for motion in MOTION_SLOTS {
        let present = u32_at(d, p)?;
        p += 4;
        match present {
            0 => {}
            1 => {
                let limits = [f64_at(d, p + 23)?, f64_at(d, p + 31)?, f64_at(d, p + 39)?];
                if limits.iter().any(|v| !v.is_finite()) {
                    return None;
                }
                motions.push(Motion {
                    motion,
                    axis: *d.get(p + 47)?,
                    limits,
                });
                p += 51;
            }
            _ => return None,
        }
    }
    let (kind, ordinal) = match ordinal {
        Some(ordinal) => {
            // The placements' count closes the state.
            u32_at(d, p)?;
            (kind_of_slots(&motions)?, ordinal)
        }
        None => (u32_at(d, p)?, u32_at(d, p + 4)?),
    };
    if kind > 64 {
        return None;
    }
    Some(JointState {
        kind,
        motions,
        ordinal,
        typed,
    })
}

/// The motion type code of a state that does not store it (class version
/// 4), by the slots its motions fill; `None` for a set no stored type has.
pub(crate) fn kind_of_slots(motions: &[Motion]) -> Option<u32> {
    let slots: Vec<&str> = motions.iter().map(|m| m.motion).collect();
    Some(match slots.as_slice() {
        [] => 0,
        ["rz"] => 1,
        ["tx"] | ["ty"] | ["tz"] => 2,
        ["rz", "tz"] => 4,
        ["rz", "tx"] => 6,
        ["rz", "tx", "ty"] => 7,
        ["rx", "ry", "rz"] => 8,
        _ => return None,
    })
}

/// The kind of a motion type code, and its free motions: rigid 0,
/// revolute 1, slider 2, cylindrical 4, pin-slot 6, planar 7, ball 8; 11
/// a rigid group *(the joint test model: one of each, two rigid groups;
/// the corpus' rigid joints and revolute as-built joints)*.
fn kind_of(code: u32) -> Option<(&'static str, usize)> {
    Some(match code {
        0 => ("Rigid", 0),
        1 => ("Revolute", 1),
        2 => ("Slider", 1),
        4 => ("Cylindrical", 2),
        6 => ("PinSlot", 2),
        7 => ("Planar", 3),
        8 => ("Ball", 3),
        _ => return None,
    })
}

/// The motion type code of a rigid group (an as-built joint's class).
pub(super) const RIGID_GROUP: u32 = 11;

/// Whether an as-built joint's state makes it a rigid group, with its
/// `members` (the placements after the geometry's): the rigid group type,
/// or for a state without a type (class version 4) no motions and more
/// than two members.
pub(crate) fn rigid_group(state: &JointState, members: usize) -> bool {
    state.motions.is_empty()
        && if state.typed {
            state.kind == RIGID_GROUP
        } else {
            members > 2
        }
}

/// A key point input ([`KEY_POINT`]): the point (cm) and its code. The
/// point is at 16 bytes after the root part in class version 0, 21 in the
/// later ones, followed by the code *(the reference models' hole points
/// and the corpus' joint origins)*.
pub(super) fn key_point(seg: &Segment, id: u64) -> Option<(Vec3, u32)> {
    if seg.guid_of(id) != Some(KEY_POINT) {
        return None;
    }
    let o = seg.object(id)?;
    let d = seg.data(o);
    let p = seg.root_part(d)?.end + if seg.version(o)? == 0 { 16 } else { 21 };
    let v = f64s_at(d, p, 3)?;
    let code = u32_at(d, p + 24)?;
    (v.iter().all(|x| x.is_finite() && x.abs() < 1e7) && code < 256)
        .then(|| ([v[0], v[1], v[2]], code))
}

/// A direction input ([`DIRECTION_INPUT`]): `u32 | f64 point[3] | f64
/// direction[3] | f64[2] | u32 code` after the root part.
pub(super) fn direction_input(seg: &Segment, id: u64) -> Option<(Vec3, Vec3, u32)> {
    if seg.guid_of(id) != Some(DIRECTION_INPUT) {
        return None;
    }
    let d = seg.data_of(id);
    let p = seg.root_part(d)?.end;
    let v = f64s_at(d, p + 4, 6)?;
    let code = u32_at(d, p + 68)?;
    let dir = [v[3], v[4], v[5]];
    let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    ((len - 1.0).abs() < 1e-6 && v.iter().all(|x| x.is_finite()) && code < 256)
        .then(|| ([v[0], v[1], v[2]], dir, code))
}

fn identity_json() -> Value {
    json_value(&IDENTITY)
}

/// A side of a joint.
struct Side {
    geometry: u64,
    /// The stored frame; `None`: none stored (the identity).
    frame: Option<Mat4>,
}

/// The opposed byte and the two sides of a joint.
fn joint_sides(seg: &Segment, id: u64) -> Option<(u8, [Side; 2])> {
    let o = seg.object(id)?;
    let version = seg.version(o)?;
    let v4 = version >= 4;
    let d = seg.data(o);
    let mut p = seg.root_part(d)?.end;
    let opposed = *d.get(p)?;
    if opposed > 1 {
        return None;
    }
    p += match version {
        5.. => 12,
        4 => 11,
        _ => 3,
    };
    let mut side = || -> Option<Side> {
        let r = seg.ref_at(d, p)?;
        if !matches!(
            seg.guid_of(r.id),
            Some(FRAME_INPUT | JOINT_ORIGIN | ENTITY_REF)
        ) {
            return None;
        }
        let mut q = r.end + if v4 { 6 } else { 0 };
        let frame = match *d.get(q)? {
            0 => {
                let m = matrix_at(d, q + 1)?;
                q += 129;
                Some(m)
            }
            1 => {
                q += 1;
                None
            }
            _ => return None,
        };
        if let Some((s, e)) = str16_at(d, q)
            && is_guid(&s)
        {
            q = e;
        }
        p = q;
        Some(Side {
            geometry: r.id,
            frame,
        })
    };
    let one = side()?;
    let two = side()?;
    Some((opposed, [one, two]))
}

impl Builder<'_> {
    /// A face, edge or plane named by a key point's or direction's input.
    fn snap_entity(&self, snap: u64) -> Option<Reference> {
        let seg = self.seg;
        for r in seg.ref_ids(seg.data_of(snap)) {
            match seg.guid_of(r) {
                Some(FACE_REF) => {
                    return match recipe::of_input(seg, r)?.kind.as_str() {
                        "edge" => edge_input(seg, r),
                        _ => face_input(seg, r),
                    };
                }
                Some(ENTITY_REF) => {
                    return self.entity_target(r);
                }
                _ => {}
            }
        }
        None
    }

    /// A frame input as a `JointGeometry`: its frame's origin and axes (the
    /// identity when it stores no matrix), the
    /// entities its first key point and direction name, and in `_f3d` the
    /// frame, key points and directions.
    pub(super) fn joint_geometry(&self, frame_input: u64) -> Option<Value> {
        let seg = self.seg;
        let d = seg.data_of(frame_input);
        if seg.guid_of(frame_input) != Some(FRAME_INPUT) {
            return None;
        }
        // No matrix stored: the component's own frame.
        let m = rigid_matrix(d).unwrap_or(IDENTITY);
        let col = |c: usize| json!([m[0][c], m[1][c], m[2][c]]);
        let mut out = json!({
            "_type": "JointGeometry",
            "origin": col(3),
            "primaryAxisVector": col(0),
            "secondaryAxisVector": col(1),
            "thirdAxisVector": col(2),
        });
        let mut points = Vec::new();
        let mut directions = Vec::new();
        for r in seg.ref_ids(d) {
            let entity = || self.snap_entity(r).map(|e| json_value(&e));
            if let Some((p, code)) = key_point(seg, r) {
                let mut v = json!({"point": p, "code": code});
                if let Some(e) = entity() {
                    v["entity"] = e;
                }
                points.push(v);
            } else if let Some((p, dir, code)) = direction_input(seg, r) {
                let mut v = json!({"point": p, "direction": dir, "code": code});
                if let Some(e) = entity() {
                    v["entity"] = e;
                }
                directions.push(v);
            }
        }
        let first = |v: &[Value]| v.first().and_then(|x| x.get("entity")).cloned();
        let (one, two) = (first(&points), first(&directions));
        if let Some(e) = &one {
            out["entityOne"] = e.clone();
        }
        if let Some(e) = two.filter(|e| Some(e) != one.as_ref()) {
            out["entityTwo"] = e;
        }
        out["_f3d"] = json!({
            "object_id": frame_input,
            "frame": m,
            "key_points": points,
            "directions": directions,
        });
        Some(out)
    }

    /// A joint side's geometry: a joint origin on the timeline as a
    /// feature reference, another joint origin's or a frame input's
    /// geometry, or the target of an entity input.
    fn side_geometry(&self, geometry: u64) -> Value {
        let seg = self.seg;
        match seg.guid_of(geometry) {
            Some(JOINT_ORIGIN) if self.pos_of.contains_key(&geometry) => {
                json_value(&self.feature_ref(geometry))
            }
            Some(JOINT_ORIGIN) => {
                let g = inputs_of(seg, geometry, FRAME_INPUT)
                    .first()
                    .and_then(|&f| self.joint_geometry(f));
                let mut v = g.unwrap_or_else(|| json!({"_type": "JointOrigin"}));
                v["_f3d"]["joint_origin"] = json!(geometry);
                v
            }
            Some(FRAME_INPUT) => self
                .joint_geometry(geometry)
                .unwrap_or_else(|| json!({"_type": "JointGeometry"})),
            _ => {
                // An entity input: its target, here or in another document.
                let target = decode::target_id(seg, geometry);
                let mut v = json!({"_type": "JointOrigin",
                    "_f3d": {"entity_input": geometry, "target": target}});
                if let Some(t) = target.filter(|&t| seg.guid_of(t) == Some(JOINT_ORIGIN)) {
                    v = self.side_geometry(t);
                }
                v
            }
        }
    }

    /// The occurrence a placement's path names, as a reference: the
    /// component's name, and in `_f3d` the path (occurrence object ids, from
    /// the component the item belongs to down; `null` for a level in
    /// another document), its GUIDs and the component it starts in, and
    /// where there are some, `unknown_levels`: the levels whose GUID no
    /// occurrence object of the file holds (a level inside a component of
    /// another document, or an occurrence the design no longer has).
    pub(super) fn placement_occurrence(&self, placement: u64) -> Option<Value> {
        let seg = self.seg;
        let path = inputs_of(seg, placement, CONTEXT_PATH).into_iter().next()?;
        let levels: Vec<Level> = inputs_of(seg, path, CONTEXT_LEVEL)
            .into_iter()
            .filter_map(|l| level(seg, l))
            .collect();
        let context = levels
            .first()
            .and_then(|l| l.context.as_ref())
            .and_then(|g| self.guids.components.get(g).copied().flatten());
        let guids: Vec<&String> = levels.iter().flat_map(|l| &l.occurrences).collect();
        let ids: Vec<Option<u64>> = guids
            .iter()
            .map(|g| self.guids.occurrences.get(*g).copied().flatten())
            .collect();
        let unknown: Vec<usize> = guids
            .iter()
            .enumerate()
            .filter(|(_, g)| !self.guids.occurrences.contains_key(g.as_str()))
            .map(|(k, _)| k)
            .collect();
        let mut v = json!({"kind": "occurrence",
            "_f3d": {"path": ids, "path_guids": guids, "context_component": context}});
        if !unknown.is_empty() {
            v["_f3d"]["unknown_levels"] = json!(unknown);
        }
        let last = ids.last().copied().flatten();
        if let Some(name) = last
            .and_then(|o| super::occurrence_info(seg, o))
            .filter(|i| i.context.is_none())
            .and_then(|i| self.component_names.get(&i.component))
        {
            v["component"] = json!(name);
        }
        Some(v)
    }

    /// The placements of an item, in order: occurrence and stored frame.
    fn placements(&self, item: u64) -> Vec<(u64, Option<Value>, Option<Mat4>)> {
        inputs_of(self.seg, item, PLACEMENT)
            .into_iter()
            .map(|p| {
                (
                    p,
                    self.placement_occurrence(p),
                    rigid_matrix(self.seg.data_of(p)),
                )
            })
            .collect()
    }

    /// The motion of a joint state, with the limits among the item's
    /// parameters (roles `Rotate…` and `Slide…` ending in `Minimum`,
    /// `Maximum` or `Rest`; one stored is taken as enabled [assumed]).
    fn joint_motion(&self, state: &JointState, params: &[&ParameterEntry]) -> Option<Value> {
        let (kind, free) = kind_of(state.kind)?;
        if free != state.motions.len() {
            return None;
        }
        let mut v = json!({"_type": format!("{kind}JointMotion"),
            "jointType": format!("{kind}JointType")});
        let limits = |prefix: &str| {
            let mut m = Map::new();
            for (suffix, value, enabled) in [
                ("Minimum", "minimumValue", "isMinimumValueEnabled"),
                ("Maximum", "maximumValue", "isMaximumValueEnabled"),
                ("Rest", "restValue", "isRestValueEnabled"),
            ] {
                if let Some(p) = params
                    .iter()
                    .find(|p| p.role == format!("{prefix}{suffix}"))
                {
                    m.insert(value.to_owned(), json_value(&paramref(p)));
                    m.insert(enabled.to_owned(), json!(true));
                }
            }
            (!m.is_empty()).then(|| {
                m.insert("_type".to_owned(), json!("JointLimits"));
                Value::Object(m)
            })
        };
        if let Some(l) = limits("Rotate") {
            v["rotationLimits"] = l;
        }
        if let Some(l) = limits("Slide") {
            v["slideLimits"] = l;
        }
        let motions: Vec<Value> = state
            .motions
            .iter()
            .map(|m| json!({"motion": m.motion, "axis": m.axis, "limits": m.limits}))
            .collect();
        v["_f3d"] = json!({"type_code": state.kind, "motions": motions});
        Some(v)
    }

    fn own_params(&self, fid: u64) -> Vec<&ParameterEntry> {
        self.dec
            .parameters
            .iter()
            .filter(|p| p.owner_feature == Some(fid))
            .collect()
    }

    fn state_of(&self, fid: u64) -> Option<JointState> {
        inputs_of(self.seg, fid, JOINT_STATE)
            .first()
            .and_then(|&s| joint_state(self.seg, s))
    }

    /// A joint's detail (SCHEMA.md §5.3, `Joint`).
    pub(super) fn joint(&self, it: &TimelineEntry) -> Detail {
        let seg = self.seg;
        let fid = it.id;
        let params = self.own_params(fid);
        let role = |r: &str| {
            params
                .iter()
                .find(|p| p.role == r)
                .map(|p| json_value(&paramref(p)))
        };
        let mut map = Map::new();
        let mut f3d = Map::new();
        if let Some((opposed, sides)) = joint_sides(seg, fid) {
            map.insert(
                "geometryOrOriginOne".into(),
                self.side_geometry(sides[0].geometry),
            );
            map.insert(
                "geometryOrOriginTwo".into(),
                self.side_geometry(sides[1].geometry),
            );
            // Flipped: the z axes of the two frames are opposed.
            map.insert("isFlipped".into(), json!(opposed == 1));
            f3d.insert("opposed".into(), json!(opposed));
            f3d.insert(
                "frames".into(),
                json!(
                    sides
                        .iter()
                        .map(|s| s.frame.map_or_else(identity_json, |m| json_value(&m)))
                        .collect::<Vec<_>>()
                ),
            );
        }
        let placements = self.placements(fid);
        for (key, k) in [("occurrenceOne", 0), ("occurrenceTwo", 1)] {
            if let Some(o) = placements.get(k).and_then(|p| p.1.clone()) {
                map.insert(key.into(), o);
            }
        }
        if let Some(m) = placements.first().and_then(|p| p.2) {
            f3d.insert("aligned_frame".into(), json_value(&m));
        }
        if let Some(motion) = self
            .state_of(fid)
            .and_then(|s| self.joint_motion(&s, &params))
        {
            map.insert("jointMotion".into(), motion);
        }
        for (key, r) in [
            ("angle", "alignAngle"),
            ("offset", "alignOffsetZ"),
            ("offsetX", "alignOffsetX"),
            ("offsetY", "alignOffsetY"),
        ] {
            if let Some(p) = role(r) {
                map.insert(key.into(), p);
            }
        }
        if !f3d.is_empty() {
            map.insert("_f3d".into(), Value::Object(f3d));
        }
        Detail::Other(map)
    }

    /// Whether an as-built joint item is a rigid group (its motion type).
    pub(super) fn is_rigid_group(&self, fid: u64) -> bool {
        // The first placement is the geometry's, the members' follow.
        self.state_of(fid).is_some_and(|s| {
            rigid_group(
                &s,
                inputs_of(self.seg, fid, PLACEMENT).len().saturating_sub(1),
            )
        })
    }

    /// A rigid group's detail (SCHEMA.md §5.3, `RigidGroup`): its members.
    fn rigid_group(&self, fid: u64) -> Detail {
        // As an as-built joint's: the first placement is the geometry's.
        let placements = self.placements(fid);
        let members = placements.get(1..).unwrap_or_default();
        let occurrences: Vec<Value> = members.iter().filter_map(|p| p.1.clone()).collect();
        let recorded: Vec<Value> = members
            .iter()
            .map(|(_, o, m)| {
                json!({"occurrence": o, "frame": m.map_or_else(identity_json, |m| json_value(&m))})
            })
            .collect();
        let mut map = Map::new();
        map.insert("occurrences".into(), json!(occurrences));
        map.insert("_f3d".into(), json!({"placements": recorded}));
        Detail::Other(map)
    }

    /// An as-built joint's detail (SCHEMA.md §5.3, `AsBuiltJoint`).
    pub(super) fn as_built_joint(&self, it: &TimelineEntry) -> Detail {
        let seg = self.seg;
        let fid = it.id;
        if self.is_rigid_group(fid) {
            return self.rigid_group(fid);
        }
        let d = seg.data_of(fid);
        let mut map = Map::new();
        let geometry = seg
            .root_part(d)
            .and_then(|r| seg.ref_at(d, r.end))
            .filter(|r| seg.guid_of(r.id) == Some(FRAME_INPUT))
            .map(|r| r.id);
        map.insert(
            "geometry".into(),
            geometry
                .and_then(|g| self.joint_geometry(g))
                .unwrap_or(Value::Null),
        );
        // The first placement is the geometry's; the occurrences' follow.
        let placements = self.placements(fid);
        let occurrences: Vec<&(u64, Option<Value>, Option<Mat4>)> =
            placements.iter().skip(1).collect();
        for (key, k) in [("occurrenceOne", 0), ("occurrenceTwo", 1)] {
            if let Some(o) = occurrences.get(k).and_then(|p| p.1.clone()) {
                map.insert(key.into(), o);
            }
        }
        let params = self.own_params(fid);
        if let Some(motion) = self
            .state_of(fid)
            .and_then(|s| self.joint_motion(&s, &params))
        {
            map.insert("jointMotion".into(), motion);
        }
        let recorded: Vec<Value> = occurrences
            .iter()
            .map(|(_, o, m)| {
                json!({"occurrence": o, "frame": m.map_or_else(identity_json, |m| json_value(&m))})
            })
            .collect();
        map.insert("_f3d".into(), json!({"placements": recorded}));
        Detail::Other(map)
    }

    /// A joint origin's geometry: its frame input.
    pub(super) fn joint_origin_geometry(&self, fid: u64) -> Option<Value> {
        let f = *inputs_of(self.seg, fid, FRAME_INPUT).first()?;
        self.joint_geometry(f)
    }

    /// A ground item's detail: the occurrence, and whether the item
    /// grounds it or frees it again (`isGrounded`, mitcad#2706).
    pub(super) fn ground(&self, it: &TimelineEntry) -> Detail {
        let mut map = Map::new();
        if let Some(o) = inputs_of(self.seg, it.id, PLACEMENT)
            .first()
            .and_then(|&p| self.placement_occurrence(p))
        {
            map.insert("occurrence".into(), o);
        }
        if let Some(on) = ground_flag(self.seg, it.id) {
            map.insert("isGrounded".into(), json!(on));
        }
        Detail::Other(map)
    }

    /// An occurrence item's detail (an insert, a fastener, a paste): the
    /// occurrence it made, as a path from the item's component
    /// (mitcad#75).
    pub(super) fn occurrence_item(&self, it: &TimelineEntry) -> Detail {
        let mut map = Map::new();
        if let Some(o) = super::item_occurrence(self.seg, it.id) {
            map.insert(
                "occurrence".into(),
                json!({"kind": "occurrence", "_f3d": {"path": [o]}}),
            );
        }
        Detail::Other(map)
    }

    /// A captured position's detail (SCHEMA.md §5.3, `Snapshot`): each
    /// occurrence it places with its matrix, and in `_f3d.joint_values`
    /// the joints' values it lists (mitcad#3003).
    pub(super) fn snapshot(&self, it: &TimelineEntry) -> Detail {
        let mut map = Map::new();
        if std::env::var_os("MITCAD_IMPORT_TRACE").is_some() {
            eprintln!(
                "decode: captured position {} at {} is object {}",
                it.name.as_deref().unwrap_or("(no name)"),
                it.pos,
                it.id
            );
        }
        if let Some(records) = snapshot_entries(self.seg, it.id) {
            if !records.joint_values.is_empty() {
                let values: Vec<Value> = records
                    .joint_values
                    .iter()
                    .map(|j| {
                        let mut v = json!({"values": j.values.iter()
                            .map(|(code, value)| json!({"code": code, "value": value}))
                            .collect::<Vec<_>>()});
                        if let Some(o) = j.placement.and_then(|p| self.placement_occurrence(p)) {
                            v["occurrence"] = o;
                        }
                        v
                    })
                    .collect();
                map.insert("_f3d".into(), json!({"joint_values": values}));
            }
            let positions: Vec<Value> = records
                .positions
                .iter()
                .map(|(placement, m)| {
                    let mut v =
                        json!({"transform": m.map_or_else(identity_json, |m| json_value(&m))});
                    if let Some(o) = self.placement_occurrence(*placement) {
                        v["occurrence"] = o;
                    }
                    v
                })
                .collect();
            map.insert("positions".into(), json!(positions));
        }
        Detail::Other(map)
    }
}

/// What a captured position lists ([`snapshot_entries`]).
#[derive(Default)]
struct SnapshotRecords {
    /// The placements with their matrices in the item's component (`None`
    /// where none is stored).
    positions: Vec<(u64, Option<Mat4>)>,
    /// The joints' values it lists.
    joint_values: Vec<JointValue>,
}

/// A joint's values in a captured position: the placement naming the
/// joint's occurrence (where it reads), and each value's code and value
/// (raw: radians or centimetres).
struct JointValue {
    placement: Option<u64>,
    values: Vec<(u32, f64)>,
}

/// The records of a captured position ([`SNAPSHOT`]): after the root part
/// `u32 0` (class version 6 only), `u32 m` and `m` joint values, then `u32
/// n` and `n` placements, each `u8 | ref placement | u8 0 + f64[16]
/// matrix, or u8 1`.
///
/// A joint value is `u32 k | k × value | ref state | ref placement | u32`
/// (class versions 5 and 6) or `ref state | ref placement | u32 | u32 k |
/// k × value` (version 4); a value is `u32 | f64 | ref parameter or 00 |
/// u32 | u32 code | f64 value | u8`. The state is a joint's
/// ([`JOINT_STATE`]), often one of another document through an assembly
/// context; the placement names the joint's occurrence
/// *(mitcad#3003: all 61 captured positions of the reported assembly
/// package and the corpora read so, 254 joint values of one value in the
/// package, codes 2 and 8 with no parameter; the joint test model's 8 of
/// one to three values, codes 2 to 8 each with its parameter holder;
/// before, the count of joint values was read as part of a gap)*. Where a
/// record is laid out otherwise, the import's trace shows its bytes and
/// the classes of the references after it (mitcad#2966).
fn snapshot_entries(seg: &Segment, id: u64) -> Option<SnapshotRecords> {
    if seg.guid_of(id) != Some(SNAPSHOT) {
        return None;
    }
    let o = seg.object(id)?;
    let d = seg.data(o);
    let version = seg.version(o)?;
    let trace = std::env::var_os("MITCAD_IMPORT_TRACE").is_some();
    let mut p = seg.root_part(d)?.end + if version >= 6 { 4 } else { 0 };
    let mut out = SnapshotRecords::default();
    let m = u32_at(d, p)?;
    if m > 100_000 {
        if trace {
            eprintln!(
                "decode: captured position (object {id}, class version {version}): no joint \
                 value count at {p}: {}",
                hex(d, p)
            );
        }
        return None;
    }
    p += 4;
    for k in 0..m {
        let read = if version <= 4 {
            joint_value_refs(seg, d, p).and_then(|(placement, q)| {
                u32_at(d, q)?;
                let (values, end) = joint_value_list(seg, d, q + 4)?;
                Some((placement, values, end))
            })
        } else {
            joint_value_list(seg, d, p).and_then(|(values, q)| {
                let (placement, end) = joint_value_refs(seg, d, q)?;
                u32_at(d, end)?;
                Some((placement, values, end + 4))
            })
        };
        let Some((placement, values, end)) = read else {
            if trace {
                eprintln!(
                    "decode: captured position (object {id}, class version {version}): joint \
                     value {k} of {m} at {p} does not read: {}",
                    hex(d, p)
                );
            }
            return None;
        };
        out.joint_values.push(JointValue { placement, values });
        p = end;
    }
    let n = u32_at(d, p)?;
    if n > 100_000 {
        if trace {
            eprintln!(
                "decode: captured position (object {id}, class version {version}): no entry \
                 count at {p}: {}",
                hex(d, p)
            );
        }
        return None;
    }
    p += 4;
    for k in 0..n {
        let r = seg
            .ref_at(d, p + 1)
            .filter(|r| seg.guid_of(r.id) == Some(PLACEMENT));
        let Some(r) = r else {
            if trace {
                // The references the rest of the object holds: offset, id,
                // class (a context reference: the other document's class).
                let refs: Vec<(usize, u64, &str)> = seg
                    .refs_in(d, p, d.len())
                    .into_iter()
                    .map(|(at, r)| (at, r.id, seg.guid_of(r.id).unwrap_or("?")))
                    .collect();
                let context: Vec<(usize, u64, String)> = seg
                    .context_refs_in(d, p, d.len())
                    .into_iter()
                    .map(|(at, r)| (at, r.id, r.guid))
                    .collect();
                eprintln!(
                    "decode: captured position (object {id}, class version {version}): entry \
                     {k} of {n} at {p} of {} bytes holds no placement: {}; references {refs:?}; \
                     context references {context:?}",
                    d.len(),
                    hex(d, p)
                );
            }
            return None;
        };
        let matrix = match *d.get(r.end)? {
            0 => Some(matrix_at(d, r.end + 1)?),
            1 => None,
            _ => return None,
        };
        p = r.end + if matrix.is_some() { 129 } else { 1 };
        out.positions.push((r.id, matrix));
    }
    let without = out.positions.iter().filter(|(_, m)| m.is_none()).count();
    if trace && without > 0 {
        eprintln!(
            "decode: captured position (object {id}): {without} of its {n} entries without a \
             matrix"
        );
    }
    if trace {
        eprintln!(
            "decode: captured position (object {id}, class version {version}): {m} joint \
             values, {n} entries, {} bytes of {} read",
            p,
            d.len()
        );
    }
    Some(out)
}

/// A joint value's state and placement references at `p`: the placement
/// (where it is one of this segment) and the end.
fn joint_value_refs(seg: &Segment, d: &[u8], p: usize) -> Option<(Option<u64>, usize)> {
    let q = any_ref_end(seg, d, p)?;
    let placement = seg
        .ref_at(d, q)
        .filter(|r| seg.guid_of(r.id) == Some(PLACEMENT));
    let end = match &placement {
        Some(r) => r.end,
        None => any_ref_end(seg, d, q)?,
    };
    Some((placement.map(|r| r.id), end))
}

/// A joint value's `u32 k | k × value` at `p` ([`snapshot_entries`]):
/// each value's code and value, and the end.
fn joint_value_list(seg: &Segment, d: &[u8], p: usize) -> Option<(Vec<(u32, f64)>, usize)> {
    let k = u32_at(d, p)?;
    if k > 16 {
        return None;
    }
    let mut p = p + 4;
    let mut out = Vec::new();
    for _ in 0..k {
        u32_at(d, p)?;
        f64_at(d, p + 4)?;
        let q = any_ref_end(seg, d, p + 12)?;
        u32_at(d, q)?;
        let code = u32_at(d, q + 4)?;
        let value = f64_at(d, q + 8)?;
        d.get(q + 16)?;
        out.push((code, value));
        p = q + 17;
    }
    Some((out, p))
}

/// Up to 96 bytes of `d` from `p` in hex, for the import's trace.
fn hex(d: &[u8], p: usize) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    for b in d.get(p..d.len().min(p + 96)).unwrap_or_default() {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Whether a ground item grounds its occurrence (its byte after the root
/// part 1) or frees it again (0, an unground item, mitcad#2706); `None`
/// where no placement reference follows the byte.
fn ground_flag(seg: &Segment, id: u64) -> Option<bool> {
    let d = seg.data_of(id);
    let p = seg.root_part(d)?.end;
    let flag = *d.get(p)?;
    let r = seg.ref_at(d, p + 1)?;
    (flag <= 1 && seg.guid_of(r.id) == Some(PLACEMENT)).then_some(flag == 1)
}

/// The occurrence object ids the ground items leave grounded (the last
/// level of each path): those whose last ground item in the timeline
/// grounds them; an item that frees its occurrence (`isGrounded` false,
/// mitcad#2706) takes back the grounds before it. An item without the
/// flag grounds.
pub(super) fn grounded(items: &[TimelineItem]) -> Vec<u64> {
    let mut last: Vec<(u64, bool)> = Vec::new();
    for item in items
        .iter()
        .filter(|i| i.object_type() == Some("GroundOccurrence"))
    {
        let Some(Detail::Other(m)) = &item.detail else {
            continue;
        };
        let Some(id) = m
            .get("occurrence")
            .and_then(|o| o.pointer("/_f3d/path"))
            .and_then(Value::as_array)
            .and_then(|p| p.last())
            .and_then(Value::as_u64)
        else {
            continue;
        };
        let on = m.get("isGrounded").and_then(Value::as_bool).unwrap_or(true);
        match last.iter_mut().find(|(o, _)| *o == id) {
            Some(entry) => entry.1 = on,
            None => last.push((id, on)),
        }
    }
    last.into_iter()
        .filter(|&(_, on)| on)
        .map(|(id, _)| id)
        .collect()
}

/// Whether `free` motion values fit the motion type `code` (tests).
#[cfg(test)]
pub(crate) fn kind_fits(code: u32, free: usize) -> bool {
    kind_of(code).is_some_and(|(_, n)| n == free)
}
