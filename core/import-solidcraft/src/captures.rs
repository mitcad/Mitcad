// SPDX-License-Identifier: MIT
//! Captured positions (`capture_position`, SolidCraft's format 69) and where
//! they leave the occurrences along the timeline (mitcad#5520).
//!
//! SolidCraft's design keeps, besides each occurrence's placement where the
//! design was saved (`transform`), the timeline's captured positions: each
//! moves occurrences (`moves`: an occurrence, its `space`, a `translate` of
//! expressions, a turn) and sets joints' values (`joints`). It builds its
//! timeline from the placements before the first of them (an occurrence's
//! `base_transform`, a joint's `base_values`) and applies each at its place,
//! the joints placing the occurrences they hold from the grounded ones out
//! (`CaptureStepper` in its `crates/doc/src/eval.rs`,
//! `compute_capture_position_step` and `eval_captured_joint` in
//! `crates/doc/src/assembly.rs`, `motion` and `flip_of` in
//! `crates/doc/src/joints.rs`). A joint makes `T_B · F_b = T_A · F_a · M(q) ·
//! Flip`, so a revolute's change of value from `q` to `q'` turns the side
//! that moves about A's frame's z axis, A's side by `q − q'` and B's by
//! `q' − q`; a slider's moves it along that axis as far.
//!
//! The import does the same: [`Poses`] starts the occurrences where the
//! file builds its first feature (the saved placements, each joint set back
//! to its value before the captured positions, an occurrence moved only by
//! them at its `base_transform`), the features before a captured position
//! are mapped with the occurrences there, and each captured position comes
//! in as MitCad's `capture_position` of the occurrences it places (in their
//! parents' coordinates), or, for a move of one free occurrence by a
//! translation, as a `move_occurrence` whose distances are the file's
//! expressions (its parameters kept). The joints themselves come in after
//! the timeline as before ([`super::assembly`]) and hold where the last
//! captured position leaves the occurrences, where the file places them.
//!
//! A joint's axis is read from the side whose origin the file gives as a
//! frame or a point with its z; a design whose captured joint values need
//! an axis given only on geometry, a kind other than revolute, slider and
//! cylindrical, a loop of joints or an occurrence inside another that
//! moves, is built with every occurrence where the file saved it, as
//! before, and its captured positions are named with the reason.

use std::collections::{HashMap, HashSet};

use mitcad_model::{ComponentUid, Kernel};
use mitcad_solidcraft::Feature;
use mitcad_solidcraft::document::{IDENTITY, Mat, Occurrence, apply_point, apply_vector, mat_mul};
use mitcad_solidcraft::inputs::Kind;
use serde_json::{Value, json};

use super::{Importer, MapResult, Mapped, NotMapped};
use mitcad_import_base::geom::unit;

/// How far two placements may differ and still be the same (mm, and the
/// rotation's entries).
const SAME: f64 = 1e-9;

/// A joint whose values the replay changes.
#[derive(Debug, Clone)]
struct Kin {
    /// Its turn (`rz`) and slide (`tz`) values' places in its values.
    turn: Option<usize>,
    slide: Option<usize>,
    /// Whether A's side moves (else B's).
    moves_a: bool,
    /// The occurrences its value moves (top-level ones).
    moving: Vec<u64>,
    /// A's z axis in the coordinates of `on`'s component: a point on it
    /// and its direction.
    on: u64,
    origin: [f64; 3],
    z: [f64; 3],
    /// Each value's limits (`None`: free).
    limits: Vec<Option<(f64, f64)>>,
}

/// Where the occurrences stand at the point of the timeline the import
/// maps, and the joints' values there.
#[derive(Debug, Clone)]
pub(crate) struct Poses {
    /// Each occurrence's placement in its parent (the file's form), by the
    /// file's occurrence id.
    now: HashMap<u64, Mat>,
    /// Each joint's values now, by the file's joint id.
    values: HashMap<u64, Vec<f64>>,
    /// The joints the replay moves, by id.
    kin: HashMap<u64, Kin>,
    /// The occurrences the joints place.
    placed: HashSet<u64>,
    /// Whether the occurrences move along the timeline: `Ok(false)` for a
    /// design without captured positions (they stand where the file saved
    /// them), `Err` with the reason the replay cannot follow the file.
    pub replay: Result<bool, String>,
}

impl Poses {
    /// The occurrences where the file builds its first feature.
    pub(crate) fn new(design: &mitcad_solidcraft::Design) -> Self {
        let saved = |replay| Poses {
            now: design
                .occurrences
                .iter()
                .map(|o| (o.id, o.transform))
                .collect(),
            values: HashMap::new(),
            kin: HashMap::new(),
            placed: HashSet::new(),
            replay,
        };
        let mut poses = saved(Ok(false));
        let captures: Vec<&Feature> = design
            .features
            .iter()
            .filter(|f| f.kind == "capture_position")
            .collect();
        let based = design
            .occurrences
            .iter()
            .any(|o| o.base_transform.is_some())
            || design
                .joints()
                .iter()
                .any(|j| j.get("base_values").is_some_and(|b| !b.is_null()));
        if captures.is_empty() && !based {
            return poses;
        }
        match poses.start(design, &captures) {
            Ok(()) => poses.replay = Ok(true),
            Err(why) => poses = saved(Err(why)),
        }
        poses
    }

    /// Sets the occurrences back to where the file builds its first
    /// feature: the joints at their values before the captured positions,
    /// the free occurrences at theirs.
    fn start(
        &mut self,
        design: &mitcad_solidcraft::Design,
        captures: &[&Feature],
    ) -> Result<(), String> {
        let joints: Vec<&Value> = design
            .joints()
            .iter()
            .filter(|j| {
                !j.get("suppressed")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
            })
            .collect();
        for j in &joints {
            let id = j.get("id").and_then(Value::as_u64).unwrap_or(0);
            self.values.insert(id, numbers(j.get("values")));
        }
        // The joints whose values change along the timeline.
        let mut driven: HashSet<u64> = HashSet::new();
        for j in &joints {
            let id = j.get("id").and_then(Value::as_u64).unwrap_or(0);
            if let Some(base) = j.get("base_values").filter(|b| !b.is_null())
                && differ(&numbers(Some(base)), &numbers(j.get("values")))
            {
                driven.insert(id);
            }
        }
        for f in captures {
            for cj in f
                .def
                .get("joints")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if let Some(id) = cj.get("joint").and_then(Value::as_u64)
                    && joints
                        .iter()
                        .any(|j| j.get("id").and_then(Value::as_u64) == Some(id))
                {
                    driven.insert(id);
                }
            }
        }
        self.graph(design, &joints, &driven)?;
        // The joints back at their values before the captured positions.
        for j in &joints {
            let id = j.get("id").and_then(Value::as_u64).unwrap_or(0);
            if let Some(base) = j.get("base_values").filter(|b| !b.is_null()) {
                self.set_joint(design, id, &numbers(Some(base)))?;
            }
        }
        // A free occurrence the captured positions move starts where it
        // stood before them.
        for o in &design.occurrences {
            if let Some(base) = o.base_transform
                && !self.placed.contains(&o.id)
            {
                self.now.insert(o.id, base);
            }
        }
        Ok(())
    }

    /// The joints' tree from the grounded occurrences (and the root, which
    /// never moves) out: which side of each driven joint moves, what it
    /// takes along and its axis.
    fn graph(
        &mut self,
        design: &mitcad_solidcraft::Design,
        joints: &[&Value],
        driven: &HashSet<u64>,
    ) -> Result<(), String> {
        let side = |j: &Value, s: &str| j[s].get("occurrence").and_then(Value::as_u64).unwrap_or(0);
        let mut reached: Vec<u64> = vec![0];
        reached.extend(
            design
                .occurrences
                .iter()
                .filter(|o| o.grounded)
                .map(|o| o.id),
        );
        // Tree edges: joint index, the side it hangs from, the side it moves.
        let mut tree: Vec<(usize, u64, u64)> = Vec::new();
        let mut used: HashSet<usize> = HashSet::new();
        loop {
            let mut grew = false;
            for (k, j) in joints.iter().enumerate() {
                if used.contains(&k) {
                    continue;
                }
                let (a, b) = (side(j, "a"), side(j, "b"));
                let (has_a, has_b) = (reached.contains(&a), reached.contains(&b));
                if has_a == has_b {
                    continue;
                }
                used.insert(k);
                let (from, to) = if has_a { (a, b) } else { (b, a) };
                reached.push(to);
                tree.push((k, from, to));
                grew = true;
            }
            if !grew {
                break;
            }
        }
        for (k, j) in joints.iter().enumerate() {
            let id = j.get("id").and_then(Value::as_u64).unwrap_or(0);
            if !used.contains(&k) && driven.contains(&id) {
                return Err(format!(
                    "the joint {} it sets is not held by a grounded part, or closes a loop of joints",
                    joint_name(j)
                ));
            }
        }
        for &(k, _, to) in &tree {
            self.placed.insert(to);
            let j = joints[k];
            let id = j.get("id").and_then(Value::as_u64).unwrap_or(0);
            if !driven.contains(&id) {
                continue;
            }
            // What the moving side takes along: the occurrences hanging
            // from it further out.
            let mut moving = vec![to];
            let mut at = 0;
            while at < moving.len() {
                let o = moving[at];
                at += 1;
                for &(_, from, next) in &tree {
                    if from == o && !moving.contains(&next) {
                        moving.push(next);
                    }
                }
            }
            if moving.iter().any(|o| {
                design
                    .occurrences
                    .iter()
                    .find(|x| x.id == *o)
                    .is_none_or(|x| x.parent != 0)
            }) {
                return Err(format!(
                    "the joint {} it sets moves an occurrence inside another component",
                    joint_name(j)
                ));
            }
            let kind = j.get("kind").and_then(Value::as_str).unwrap_or("");
            let (turn, slide) = match kind {
                "revolute" => (Some(0), None),
                "slider" => (None, Some(0)),
                "cylindrical" => (Some(0), Some(1)),
                "rigid" => (None, None),
                other => {
                    return Err(format!(
                        "the joint {} it sets is a {other} joint, whose positions this import cannot work out",
                        joint_name(j)
                    ));
                }
            };
            let (on, origin, z) = axis(j).ok_or_else(|| {
                format!(
                    "the joint {} it sets has its origins on the parts' geometry, where this import cannot read its axis",
                    joint_name(j)
                )
            })?;
            let limits = j
                .get("limits")
                .and_then(Value::as_array)
                .map(|l| {
                    l.iter()
                        .map(|x| {
                            let x = x.as_array()?;
                            Some((x.first()?.as_f64()?, x.get(1)?.as_f64()?))
                        })
                        .collect()
                })
                .unwrap_or_default();
            self.kin.insert(
                id,
                Kin {
                    turn,
                    slide,
                    moves_a: to == side(j, "a"),
                    moving,
                    on,
                    origin,
                    z,
                    limits,
                },
            );
        }
        Ok(())
    }

    /// Sets joint `id` to `values` (within its limits), moving what its
    /// moving side takes along. A joint the replay does not move keeps its
    /// values.
    fn set_joint(
        &mut self,
        design: &mitcad_solidcraft::Design,
        id: u64,
        values: &[f64],
    ) -> Result<(), String> {
        let Some(k) = self.kin.get(&id).cloned() else {
            return Ok(());
        };
        let old = self.values.get(&id).cloned().unwrap_or_default();
        let mut new = old.clone();
        for (i, v) in values.iter().enumerate() {
            if i < new.len() {
                new[i] = *v;
            } else {
                new.push(*v);
            }
        }
        for (i, v) in new.iter_mut().enumerate() {
            if let Some(Some((lo, hi))) = k.limits.get(i) {
                *v = v.clamp(lo.min(*hi), hi.max(*lo));
            }
        }
        let at = |v: &[f64], i: Option<usize>| i.and_then(|i| v.get(i).copied()).unwrap_or(0.0);
        // A's side turns by q − q', B's by q' − q.
        let sign = if k.moves_a { -1.0 } else { 1.0 };
        let turn = sign * (at(&new, k.turn) - at(&old, k.turn));
        let slide = sign * (at(&new, k.slide) - at(&old, k.slide));
        if turn != 0.0 || slide != 0.0 {
            let world = self.world_of_occurrence(design, k.on);
            let origin = apply_point(&world, k.origin);
            let z = unit(apply_vector(&world, k.z)).ok_or("a joint axis without a direction")?;
            let mut m = rotation(origin, z, turn);
            m[3][0] += z[0] * slide;
            m[3][1] += z[1] * slide;
            m[3][2] += z[2] * slide;
            for o in &k.moving {
                if let Some(t) = self.now.get_mut(o) {
                    *t = mat_mul(&m, t);
                }
            }
        }
        self.values.insert(id, new);
        Ok(())
    }

    /// The placement of an occurrence's component in the design now
    /// (occurrence 0: the root).
    fn world_of_occurrence(&self, design: &mitcad_solidcraft::Design, id: u64) -> Mat {
        let mut m = IDENTITY;
        let mut at = id;
        for _ in 0..1000 {
            if at == 0 {
                break;
            }
            let Some(o) = design.occurrences.iter().find(|o| o.id == at) else {
                break;
            };
            m = mat_mul(&self.placement(o), &m);
            at = design
                .occurrences
                .iter()
                .find(|p| p.component == o.parent && o.parent != 0)
                .map_or(0, |p| p.id);
        }
        m
    }

    /// An occurrence's placement in its parent now.
    pub(crate) fn placement(&self, o: &Occurrence) -> Mat {
        self.now.get(&o.id).copied().unwrap_or(o.transform)
    }

    /// The placement of component `component` in the design now (its first
    /// occurrence's, through its parents): the design's
    /// `component_world` at this point of the timeline.
    pub(crate) fn world(&self, design: &mitcad_solidcraft::Design, component: u64) -> Mat {
        let mut m = IDENTITY;
        let mut c = component;
        for _ in 0..1000 {
            if c == 0 {
                break;
            }
            let Some(o) = design.occurrences.iter().find(|o| o.component == c) else {
                break;
            };
            m = mat_mul(&self.placement(o), &m);
            c = o.parent;
        }
        m
    }
}

/// A list of numbers in the file (others left out).
fn numbers(v: Option<&Value>) -> Vec<f64> {
    v.and_then(Value::as_array)
        .map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect())
        .unwrap_or_default()
}

fn differ(a: &[f64], b: &[f64]) -> bool {
    a.len() != b.len() || a.iter().zip(b).any(|(x, y)| (x - y).abs() > SAME)
}

fn joint_name(j: &Value) -> String {
    j.get("name")
        .and_then(Value::as_str)
        .unwrap_or("Joint")
        .to_owned()
}

/// A joint's A z axis, from the side whose origin the file gives as a frame
/// or a point with its z: the occurrence it is on, a point of the axis and
/// its direction in that occurrence's component. B's z is A's turned over
/// where the joint mates the origins with a half turn (`flip_of`), and an
/// offset across the axis (`offset_xy`) keeps B's origin off it.
fn axis(j: &Value) -> Option<(u64, [f64; 3], [f64; 3])> {
    let vec3 = |v: &Value| -> Option<[f64; 3]> {
        let a = v.as_array()?;
        Some([
            a.first()?.as_f64()?,
            a.get(1)?.as_f64()?,
            a.get(2)?.as_f64()?,
        ])
    };
    let explicit = |s: &Value| -> Option<([f64; 3], [f64; 3])> {
        let snap = &s["snap"];
        match snap.get("type").and_then(Value::as_str)? {
            "frame" => Some((vec3(&snap["origin"])?, vec3(&snap["z"])?)),
            "point" => Some((vec3(&snap["point"])?, vec3(&snap["z"])?)),
            _ => None,
        }
    };
    let occurrence = |s: &Value| s.get("occurrence").and_then(Value::as_u64).unwrap_or(0);
    let inside = |s: &Value| {
        s.get("inside")
            .and_then(Value::as_array)
            .is_some_and(|i| !i.is_empty())
    };
    let (a, b) = (&j["a"], &j["b"]);
    if !inside(a)
        && let Some((o, z)) = explicit(a)
    {
        return Some((occurrence(a), o, z));
    }
    if inside(b) {
        return None;
    }
    let (o, z) = explicit(b)?;
    let across = j["offset_xy"]
        .as_array()
        .is_some_and(|xy| xy.iter().any(|v| v.as_f64().is_some_and(|v| v != 0.0)));
    if across {
        return None;
    }
    let datum = |s: &Value| {
        matches!(
            s["snap"].get("type").and_then(Value::as_str),
            Some("plane" | "axis")
        )
    };
    let flip = j.get("flip").and_then(Value::as_bool).unwrap_or(false);
    let half = (datum(a) && datum(b)) == flip;
    let z = if half { [-z[0], -z[1], -z[2]] } else { z };
    Some((occurrence(b), o, z))
}

/// A turn by `angle` about the axis through `origin` along unit `z`.
fn rotation(origin: [f64; 3], z: [f64; 3], angle: f64) -> Mat {
    let (s, c) = angle.sin_cos();
    let t = 1.0 - c;
    let [x, y, w] = z;
    // Columns, as the file stores a placement.
    let mut m: Mat = [
        [t * x * x + c, t * x * y + s * w, t * x * w - s * y, 0.0],
        [t * x * y - s * w, t * y * y + c, t * y * w + s * x, 0.0],
        [t * x * w + s * y, t * y * w - s * x, t * w * w + c, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let turned = apply_vector(&m, origin);
    m[3] = [
        origin[0] - turned[0],
        origin[1] - turned[1],
        origin[2] - turned[2],
        1.0,
    ];
    m
}

/// The inverse of a rigid placement.
fn rigid_inverse(m: &Mat) -> Mat {
    let mut r = IDENTITY;
    for (i, col) in r.iter_mut().enumerate().take(3) {
        for (k, cell) in col.iter_mut().enumerate().take(3) {
            *cell = m[k][i];
        }
    }
    let t = apply_vector(&r, [m[3][0], m[3][1], m[3][2]]);
    r[3] = [-t[0], -t[1], -t[2], 1.0];
    r
}

fn same(a: &Mat, b: &Mat) -> bool {
    a.iter()
        .flatten()
        .zip(b.iter().flatten())
        .all(|(x, y)| (x - y).abs() <= SAME * (1.0 + x.abs()))
}

impl<K: Kernel> Importer<'_, '_, K> {
    /// A captured position of the file: the occurrences it places, at the
    /// placements it leaves them in.
    pub(crate) fn capture_position(&mut self, f: &Feature, component: ComponentUid) -> MapResult {
        match &self.poses.replay {
            // A design with a captured position replays its placements.
            Ok(_) => {}
            Err(why) => {
                return Err(NotMapped::Unmapped(format!(
                    "the placements it captures cannot be worked out: {why}; the occurrences stand where the file saved them all along the timeline"
                )));
            }
        }
        let design = self.design;
        let mut next = self.poses.clone();
        let mut notes = Vec::new();
        let mut named: Vec<u64> = Vec::new();
        let moves: Vec<Value> = f
            .def
            .get("moves")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut parametric: Option<Value> = None;
        for (k, m) in moves.iter().enumerate() {
            let id = m.get("occurrence").and_then(Value::as_u64).unwrap_or(0);
            let Some(o) = design.occurrences.iter().find(|o| o.id == id) else {
                notes.push("a move of an occurrence the file does not have is left out".to_owned());
                continue;
            };
            named.push(id);
            if next.placed.contains(&id) {
                notes.push(format!(
                    "its move of {} is taken back by the joints that place it, as in the file",
                    o.name
                ));
                continue;
            }
            let delta = self.capture_delta(f, m, k)?;
            let world_space = m.get("space").and_then(Value::as_str) == Some("world");
            let local = if world_space && o.parent != 0 {
                let parent = next.world(design, o.parent);
                mat_mul(&mat_mul(&rigid_inverse(&parent), &delta), &parent)
            } else {
                delta
            };
            let at = next.placement(o);
            next.now.insert(id, mat_mul(&local, &at));
            // One translation of one free occurrence along its parent's
            // axes keeps the file's expressions.
            let turned = m.get("rotation").is_some_and(|r| !r.is_null())
                || m.get("angle").is_some_and(|a| {
                    !a.is_null()
                        && mitcad_solidcraft::inputs::expr_text(a).is_none_or(|e| e.trim() != "0")
                });
            if moves.len() == 1 && !turned && (!world_space || o.parent == 0) {
                parametric = Some(json!({"translate": k, "occurrence": id}));
            }
        }
        let joints: Vec<Value> = f
            .def
            .get("joints")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for cj in &joints {
            let id = cj.get("joint").and_then(Value::as_u64).unwrap_or(0);
            if !next.values.contains_key(&id) {
                notes.push(
                    "it sets the value of a joint the file does not have: left out".to_owned(),
                );
                continue;
            }
            next.set_joint(design, id, &numbers(cj.get("values")))?;
        }
        if !joints.is_empty() {
            parametric = None;
        }
        // The occurrences it names and those it moves, of the feature's
        // component, the grounded ones left where they are.
        let mut ids: Vec<u64> = named;
        for o in &design.occurrences {
            let moved = !same(&self.poses.placement(o), &next.placement(o));
            if moved && !ids.contains(&o.id) {
                ids.push(o.id);
            }
        }
        let own = design
            .components
            .iter()
            .find(|c| self.component_of(c.id) == component)
            .map_or(0, |c| c.id);
        let mut positions = Vec::new();
        for id in &ids {
            let Some(o) = design.occurrences.iter().find(|o| o.id == *id) else {
                continue;
            };
            if o.grounded {
                continue;
            }
            if o.parent != own {
                notes.push(format!(
                    "{} is not placed in the component the captured position is in: left out",
                    o.name
                ));
                continue;
            }
            let Some(uid) = self.occurrences.get(id) else {
                continue;
            };
            let t = super::transform(&next.placement(o));
            positions.push(json!({"occurrence": uid.to_string(),
                "transform": mitcad_model::assembly::matrix_rows(&t)}));
        }
        if positions.is_empty() {
            let why = if notes.is_empty() {
                "it places no occurrence".to_owned()
            } else {
                format!("it places no occurrence: {}", notes.join("; "))
            };
            return Err(NotMapped::Unmapped(why));
        }
        let def = match parametric.filter(|_| positions.len() == 1) {
            Some(p) => {
                let k = p["translate"].as_u64().unwrap_or(0);
                let id = p["occurrence"].as_u64().unwrap_or(0);
                let uid = self
                    .occurrences
                    .get(&id)
                    .map(ToString::to_string)
                    .unwrap_or_default();
                let mut xyz = Vec::new();
                for i in 0..3 {
                    xyz.push(self.slot(f, &format!("/moves/{k}/translate/{i}"))?);
                }
                json!({"type": "move_occurrence", "occurrences": [uid],
                    "transform": {"type": "translate_xyz", "x": xyz[0], "y": xyz[1], "z": xyz[2]}})
            }
            None => json!({"type": "capture_position", "positions": positions}),
        };
        self.add(&def, Some(&f.name), component)?;
        // A suppressed captured position, or one after the marker, places
        // nothing in the file.
        let active = design
            .features
            .iter()
            .position(|x| x.id == f.id)
            .is_some_and(|i| i < design.active_len());
        if active && !f.suppressed {
            self.poses = next;
        }
        Ok(Mapped::partial(notes))
    }

    /// The move of captured move `m` (the `k`-th of `f`) in its space:
    /// a turn (a stored rotation, else `angle` about `rotate_axis` through
    /// `origin`) and the translation, as SolidCraft's `eval_delta`.
    fn capture_delta(&mut self, f: &Feature, m: &Value, k: usize) -> Result<Mat, String> {
        let mut t = [0.0; 3];
        for (i, v) in t.iter_mut().enumerate() {
            let (_, expr) = self.input(f, &format!("/moves/{k}/translate/{i}"));
            *v = match expr {
                Some(e) => self.eval(&e, Kind::Length)?,
                None => 0.0,
            };
        }
        let vec3 = |v: &Value| -> Option<[f64; 3]> {
            let a = v.as_array()?;
            Some([
                a.first()?.as_f64()?,
                a.get(1)?.as_f64()?,
                a.get(2)?.as_f64()?,
            ])
        };
        if let Some(r) = m.get("rotation").filter(|r| !r.is_null()) {
            let mut rot: Mat = serde_json::from_value(r.clone())
                .map_err(|_| "a captured move's turn that is not a placement".to_owned())?;
            rot[3] = [t[0], t[1], t[2], 1.0];
            return Ok(rot);
        }
        let angle = match m
            .get("angle")
            .and_then(mitcad_solidcraft::inputs::expr_text)
        {
            Some(e) => self.eval(&e, Kind::Angle)?,
            None => 0.0,
        };
        let mut origin = [0.0; 3];
        if let Some(o) = m.get("origin").and_then(Value::as_array) {
            for (i, v) in origin.iter_mut().enumerate() {
                *v = match o.get(i).and_then(mitcad_solidcraft::inputs::expr_text) {
                    Some(e) => self.eval(&e, Kind::Length)?,
                    None => 0.0,
                };
            }
        }
        let z = m
            .get("rotate_axis")
            .and_then(vec3)
            .and_then(unit)
            .unwrap_or([0.0, 0.0, 1.0]);
        let mut delta = rotation(origin, z, angle);
        delta[3][0] += t[0];
        delta[3][1] += t[1];
        delta[3][2] += t[2];
        Ok(delta)
    }
}
