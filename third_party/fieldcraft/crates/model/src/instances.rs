//! Part instance metadata: placed component occurrences from an assembly design.
//!
//! Instances are stored with translations in SI metres (matching [`Model`]), converted to the
//! geometry or display unit system by [`crate::convert`] and serialized with `#[serde(default)]`
//! so older `.fieldcraft` files with no `instances` field open unchanged.

use std::collections::{BTreeSet, HashMap};

use serde::{Deserialize, Serialize};

use crate::geometry::MAX_GEOMETRY_NAME_LEN;
use crate::{Error, GeometryRef, MAX_COORD, MAX_DEFINITIONS, Model, Result, Set};

fn default_true() -> bool {
    true
}

fn is_true(v: &bool) -> bool {
    *v
}

fn check_text(what: &str, s: &str, allow_empty: bool) -> Result<()> {
    if (!allow_empty && s.is_empty()) || s.len() > MAX_GEOMETRY_NAME_LEN || s.chars().any(char::is_control) {
        let shown: String = s.chars().take(64).filter(|c| !c.is_control()).collect();
        return Err(Error::Invalid(format!("{what} `{shown}` must be non-empty, <= {MAX_GEOMETRY_NAME_LEN} bytes, with no control characters")));
    }
    Ok(())
}

/// Composed 3x3 rotation entries carry at most ~3 epsilon of rounding per product, over at most
/// 64 nested placements, and a squared norm or dot of two rows doubles it: 3 * 64 * 2.
const ORTHO_ULPS: f64 = 384.0;
const ORTHO_TOL: f64 = ORTHO_ULPS * f64::EPSILON;

/// Whether a 4x4 row-major placement `t` is a proper rigid transform: a bottom row of exactly
/// `[0, 0, 0, 1]` (placements are built with it and products keep it), an orthonormal rotation
/// within [`ORTHO_TOL`], and a positive determinant. Returns why not.
pub fn check_rigid_transform(t: &[f64; 16]) -> std::result::Result<(), &'static str> {
    if !t.iter().all(|v| v.is_finite()) {
        return Err("transform contains non-finite numbers");
    }
    if t[12] != 0.0 || t[13] != 0.0 || t[14] != 0.0 || t[15] != 1.0 {
        return Err("transform bottom row must be [0, 0, 0, 1]");
    }
    let x = [t[0], t[4], t[8]];
    let y = [t[1], t[5], t[9]];
    let z = [t[2], t[6], t[10]];
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cross = [x[1] * y[2] - x[2] * y[1], x[2] * y[0] - x[0] * y[2], x[0] * y[1] - x[1] * y[0]];
    if [x, y, z].iter().any(|v| (dot(*v, *v) - 1.0).abs() > ORTHO_TOL)
        || dot(x, y).abs() > ORTHO_TOL
        || dot(x, z).abs() > ORTHO_TOL
        || dot(y, z).abs() > ORTHO_TOL
        || dot(cross, z) <= 0.0
    {
        return Err("transform must be a proper rigid rotation and translation");
    }
    Ok(())
}

/// One placed part or sub-assembly instance in the model's geometry.
///
/// The rigid transform is a 4×4 row-major matrix in SI metres:
/// `[r00, r01, r02, tx, r10, r11, r12, ty, r20, r21, r22, tz, 0.0, 0.0, 0.0, 1.0]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartInstance {
    /// Unique stable identifier within the assembly (occurrence ID path joined by `/`).
    pub id: String,
    /// Occurrence ID path from the root.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub occurrence_path: Vec<u64>,
    /// Display name of this occurrence (e.g. `"Block:1"`).
    pub name: String,
    /// Hierarchical display path from the root (e.g. `"SubAsm:1/Block:2"`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
    /// Component or source part definition name.
    pub component: String,
    /// Parent instance `id` (`None` for top-level occurrences).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// Rigid placement transform in world coordinates (4×4 row-major, translations in metres).
    pub transform: [f64; 16],
    /// Body names in the geometry/mesh belonging to this instance.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<String>,
    /// Whether this instance is visible in the source design.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub visible: bool,
    /// Whether this instance is suppressed in the source design.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub suppressed: bool,
}

impl PartInstance {
    /// Identity placement transform.
    pub const IDENTITY_TRANSFORM: [f64; 16] = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

    /// World origin `[tx, ty, tz]` in SI metres (or the model's current unit frame).
    pub fn origin(&self) -> [f64; 3] {
        [self.transform[3], self.transform[7], self.transform[11]]
    }

    /// Local unit axes `[x_axis, y_axis, z_axis]` in world coordinates.
    pub fn axes(&self) -> [[f64; 3]; 3] {
        [
            [self.transform[0], self.transform[4], self.transform[8]],
            [self.transform[1], self.transform[5], self.transform[9]],
            [self.transform[2], self.transform[6], self.transform[10]],
        ]
    }

    /// Map a local point into world coordinates.
    pub fn transform_point(&self, p: [f64; 3]) -> [f64; 3] {
        let t = &self.transform;
        [
            t[0] * p[0] + t[1] * p[1] + t[2] * p[2] + t[3],
            t[4] * p[0] + t[5] * p[1] + t[6] * p[2] + t[7],
            t[8] * p[0] + t[9] * p[1] + t[10] * p[2] + t[11],
        ]
    }

    /// Validate identifiers, body names, and rigidness of [`Self::transform`].
    pub fn check(&self) -> Result<()> {
        check_text("instance id", &self.id, false)?;
        check_text("instance name", &self.name, false)?;
        check_text("instance path", &self.path, true)?;
        check_text("instance component", &self.component, false)?;
        if let Some(p) = &self.parent {
            check_text("instance parent", p, false)?;
            if p == &self.id {
                return Err(Error::Invalid(format!("instance `{}` cannot be its own parent", self.id)));
            }
        }
        for b in &self.bodies {
            check_text("instance body", b, false)?;
        }
        if !self.transform.iter().all(|v| v.is_finite()) {
            return Err(Error::Invalid(format!("instance `{}` transform contains non-finite numbers", self.id)));
        }
        for v in self.origin() {
            if v.abs() > MAX_COORD {
                return Err(Error::Invalid(format!("instance `{}` translation {v} exceeds coordinate limit", self.id)));
            }
        }
        check_rigid_transform(&self.transform).map_err(|why| Error::Invalid(format!("instance `{}` {why}", self.id)))?;
        Ok(())
    }
}

impl Model {
    /// All part and sub-assembly instances stored on the model.
    pub fn instances(&self) -> &[PartInstance] {
        &self.instances
    }

    /// Look up an instance by unique [`PartInstance::id`], else unique [`PartInstance::path`],
    /// else unique [`PartInstance::name`].
    pub fn instance(&self, key: &str) -> Option<&PartInstance> {
        if let Some(inst) = self.instances.iter().find(|i| i.id == key) {
            return Some(inst);
        }
        let mut by_path = self.instances.iter().filter(|i| i.path == key);
        if let (Some(first), None) = (by_path.next(), by_path.next()) {
            return Some(first);
        }
        let mut by_name = self.instances.iter().filter(|i| i.name == key);
        match (by_name.next(), by_name.next()) {
            (Some(first), None) => Some(first),
            _ => None,
        }
    }

    /// The instance whose [`PartInstance::bodies`] lists `body`.
    pub fn instance_of_body(&self, body: &str) -> Option<&PartInstance> {
        self.instances.iter().find(|i| i.bodies.iter().any(|b| b == body))
    }

    fn hierarchy_index(&self) -> (HashMap<&str, usize>, Vec<Option<usize>>, Vec<Vec<usize>>) {
        let id_to_idx: HashMap<&str, usize> = self.instances.iter().enumerate().map(|(i, inst)| (inst.id.as_str(), i)).collect();
        let mut parents = vec![None; self.instances.len()];
        let mut children = vec![Vec::new(); self.instances.len()];
        for (i, inst) in self.instances.iter().enumerate() {
            if let Some(p) = inst.parent.as_deref()
                && let Some(&parent_idx) = id_to_idx.get(p)
            {
                parents[i] = Some(parent_idx);
                children[parent_idx].push(i);
            }
        }
        (id_to_idx, parents, children)
    }

    fn effective_suppressed(&self, parents: &[Option<usize>]) -> Vec<bool> {
        let mut memo: Vec<Option<bool>> = vec![None; self.instances.len()];
        for i in 0..self.instances.len() {
            if memo[i].is_some() {
                continue;
            }
            let mut chain = Vec::new();
            let mut cur = Some(i);
            let mut sup = false;
            let mut steps = 0usize;
            while let Some(idx) = cur {
                if let Some(known) = memo[idx] {
                    sup = known;
                    break;
                }
                chain.push(idx);
                if self.instances[idx].suppressed {
                    sup = true;
                    break;
                }
                steps += 1;
                if steps > self.instances.len() {
                    break;
                }
                cur = parents[idx];
            }
            for &node in &chain {
                memo[node] = Some(sup);
            }
        }
        memo.into_iter().map(|v| v.unwrap_or(false)).collect()
    }

    fn select_active_bodies(&self, root_indices: &[usize], include_children: bool, include_hidden: bool) -> (Vec<String>, Vec<String>) {
        let (_, parents, children) = self.hierarchy_index();
        let suppressed = self.effective_suppressed(&parents);
        let mut selected = vec![false; self.instances.len()];
        let mut stack: Vec<usize> = root_indices.iter().copied().filter(|&i| !suppressed[i]).collect();
        while let Some(idx) = stack.pop() {
            if selected[idx] || suppressed[idx] {
                continue;
            }
            selected[idx] = true;
            if include_children {
                stack.extend(children[idx].iter().copied().filter(|&c| !suppressed[c]));
            }
        }
        let mut matched_ids = Vec::new();
        let mut bodies = Vec::new();
        let mut seen = BTreeSet::new();
        for (i, inst) in self.instances.iter().enumerate() {
            if !selected[i] || (!include_hidden && !inst.visible) {
                continue;
            }
            matched_ids.push(inst.id.clone());
            for b in &inst.bodies {
                if seen.insert(b.as_str()) {
                    bodies.push(b.clone());
                }
            }
        }
        (matched_ids, bodies)
    }

    /// `id` and all descendant instances in its sub-assembly subtree.
    pub fn instance_subtree(&self, id: &str) -> Vec<&PartInstance> {
        let (id_to_idx, _, children) = self.hierarchy_index();
        let Some(&root_idx) = id_to_idx.get(id) else {
            return Vec::new();
        };
        let mut selected = vec![false; self.instances.len()];
        let mut stack = vec![root_idx];
        while let Some(idx) = stack.pop() {
            if selected[idx] {
                continue;
            }
            selected[idx] = true;
            stack.extend(children[idx].iter().copied());
        }
        self.instances.iter().enumerate().filter(|(i, _)| selected[*i]).map(|(_, inst)| inst).collect()
    }

    /// Replace the model's instance metadata after validating IDs, transforms and parent links.
    pub fn set_instances(&mut self, instances: Vec<PartInstance>) -> Result<()> {
        if instances.len() > MAX_DEFINITIONS {
            return Err(Error::Limit(format!("a model holds at most {MAX_DEFINITIONS} instances")));
        }
        let mut id_to_idx = HashMap::with_capacity(instances.len());
        let mut body_owner: HashMap<&str, &str> = HashMap::new();
        for (i, inst) in instances.iter().enumerate() {
            inst.check()?;
            if id_to_idx.insert(inst.id.as_str(), i).is_some() {
                return Err(Error::Invalid(format!("duplicate instance id `{}`", inst.id)));
            }
            for body in &inst.bodies {
                if let Some(other) = body_owner.insert(body.as_str(), inst.id.as_str())
                    && other != inst.id
                {
                    return Err(Error::Invalid(format!("body `{body}` is owned by both instance `{other}` and `{}`", inst.id)));
                }
            }
        }
        let mut parents = Vec::with_capacity(instances.len());
        for inst in &instances {
            let parent_idx = match inst.parent.as_deref() {
                None => None,
                Some(p) => {
                    let &idx = id_to_idx.get(p).ok_or_else(|| Error::NotFound(format!("parent instance `{p}` for `{}`", inst.id)))?;
                    Some(idx)
                }
            };
            parents.push(parent_idx);
        }
        // Reject any cycle in parent links in O(N) using 0 = unvisited, 1 = visiting, 2 = clean.
        let mut state = vec![0u8; instances.len()];
        let mut trail = Vec::new();
        for start in 0..instances.len() {
            if state[start] != 0 {
                continue;
            }
            trail.clear();
            let mut cur = Some(start);
            while let Some(idx) = cur {
                match state[idx] {
                    2 => break,
                    1 => return Err(Error::Invalid(format!("instance `{}` has a cyclic parent chain", instances[idx].id))),
                    _ => {
                        state[idx] = 1;
                        trail.push(idx);
                        cur = parents[idx];
                    }
                }
            }
            for &idx in &trail {
                state[idx] = 2;
            }
        }
        // Enforce suppression inheritance: an active child cannot sit under a suppressed parent.
        for (i, inst) in instances.iter().enumerate() {
            if !inst.suppressed
                && let Some(p) = parents[i]
                && instances[p].suppressed
            {
                return Err(Error::Invalid(format!("instance `{}` cannot be active while its parent `{}` is suppressed", inst.id, instances[p].id)));
            }
        }
        self.instances = instances;
        Ok(())
    }

    /// Build a geometry [`Set`] selecting the active bodies of instance `key` (and its descendants
    /// when `include_children` is true). Returns `(matched_instance_ids, body_names, set)`.
    pub fn body_set_for_instance(&self, key: &str, include_children: bool, include_hidden: bool) -> Result<(Vec<String>, Vec<String>, Set)> {
        let root = self.instance(key).ok_or_else(|| Error::NotFound(format!("instance `{key}`")))?;
        let root_idx = self.instances.iter().position(|i| i.id == root.id).ok_or_else(|| Error::NotFound(format!("instance `{key}`")))?;
        let (matched_ids, bodies) = self.select_active_bodies(&[root_idx], include_children, include_hidden);
        if bodies.is_empty() {
            return Err(Error::Invalid(format!("instance `{}` has no active visible bodies", root.path)));
        }
        let refs = bodies.iter().map(|b| GeometryRef::body(b.as_str())).collect::<Result<Vec<_>>>()?;
        Ok((matched_ids, bodies, Set::of_geometry(refs)))
    }

    /// Build a geometry [`Set`] selecting the active bodies of every instance of `component`
    /// (and their descendants when `include_children` is true).
    pub fn body_set_for_component(&self, component: &str, include_children: bool, include_hidden: bool) -> Result<(Vec<String>, Vec<String>, Set)> {
        let root_indices: Vec<usize> = self.instances.iter().enumerate().filter(|(_, i)| i.component == component).map(|(idx, _)| idx).collect();
        if root_indices.is_empty() {
            return Err(Error::NotFound(format!("component `{component}`")));
        }
        let (matched_ids, bodies) = self.select_active_bodies(&root_indices, include_children, include_hidden);
        if bodies.is_empty() {
            return Err(Error::Invalid(format!("component `{component}` has no active visible bodies")));
        }
        let refs = bodies.iter().map(|b| GeometryRef::body(b.as_str())).collect::<Result<Vec<_>>>()?;
        Ok((matched_ids, bodies, Set::of_geometry(refs)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::Quantity as Q;

    fn rigid_x(tx: f64) -> [f64; 16] {
        [1.0, 0.0, 0.0, tx, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]
    }

    fn inst(id: &str, name: &str, parent: Option<&str>, tx: f64, bodies: &[&str]) -> PartInstance {
        PartInstance {
            id: id.into(),
            occurrence_path: vec![1],
            name: name.into(),
            path: name.into(),
            component: "Block".into(),
            parent: parent.map(str::to_string),
            transform: rigid_x(tx),
            bodies: bodies.iter().map(|s| (*s).into()).collect(),
            visible: true,
            suppressed: false,
        }
    }

    #[test]
    fn part_instance_validates_rigid_transforms_and_hierarchy() {
        let mut m = Model::default();
        let parent = inst("1", "Sub:1", None, 0.1, &[]);
        let child = inst("1/2", "Pin:1", Some("1"), 0.2, &["P"]);
        m.set_instances(vec![parent, child]).unwrap();
        assert_eq!(m.instances().len(), 2);
        assert_eq!(m.instance("Pin:1").unwrap().id, "1/2");
        assert_eq!(m.instance_of_body("P").unwrap().id, "1/2");

        // Reject reflection (det < 0).
        let mut bad = inst("1", "Bad:1", None, 0.0, &["B"]);
        bad.transform[0] = -1.0;
        assert!(m.set_instances(vec![bad]).is_err());

        // Reject non-orthogonal transform.
        let mut shear = inst("1", "Shear:1", None, 0.0, &["B"]);
        shear.transform[1] = 0.5;
        assert!(m.set_instances(vec![shear]).is_err());

        // Reject duplicate ids, body ownership conflicts, missing parent, and cycles.
        assert!(m.set_instances(vec![inst("1", "A", None, 0.0, &[]), inst("1", "B", None, 0.0, &[])]).is_err());
        assert!(
            m.set_instances(vec![inst("1", "A", None, 0.0, &["shared"]), inst("2", "B", None, 0.1, &["shared"])]).is_err(),
            "body claimed by two distinct instances must be rejected"
        );
        assert!(m.set_instances(vec![inst("1", "A", Some("99"), 0.0, &[])]).is_err());
        assert!(
            m.set_instances(vec![inst("1", "A", Some("2"), 0.0, &[]), inst("2", "B", Some("1"), 0.0, &[])]).is_err(),
            "parent cycle must be rejected"
        );
        assert!(
            m.set_instances(vec![inst("1", "A", Some("3"), 0.0, &[]), inst("2", "B", Some("1"), 0.0, &[]), inst("3", "C", Some("2"), 0.0, &[])])
                .is_err(),
            "3-node parent cycle must be rejected"
        );

        // Shared clean ancestors (multi-branch tree) validate and preserve subtree queries.
        let root = inst("r", "Root:1", None, 0.0, &[]);
        let b1 = inst("r/1", "B1:1", Some("r"), 0.1, &["B1"]);
        let b2 = inst("r/2", "B2:1", Some("r"), 0.2, &[]);
        let leaf = inst("r/2/1", "Leaf:1", Some("r/2"), 0.3, &["L"]);
        m.set_instances(vec![root, b1, b2, leaf]).unwrap();
        let sub_ids: Vec<&str> = m.instance_subtree("r/2").into_iter().map(|i| i.id.as_str()).collect();
        assert_eq!(sub_ids, vec!["r/2", "r/2/1"]);
    }

    /// The bottom row is exact, and rotation rounding of a deep placement chain stays accepted while a 1e-9 drift does not.
    #[test]
    fn rigid_check_takes_the_bottom_row_exactly_and_rounding_of_composed_rotations() {
        let mut off = rigid_x(0.0);
        off[15] = 1.0 + f64::EPSILON;
        assert!(check_rigid_transform(&off).is_err());
        off[15] = 1.0;
        off[12] = 1e-12;
        assert!(check_rigid_transform(&off).is_err());

        // 64 compositions of a 0.1 rad turn about z, as a placement chain builds it.
        let (c, s) = (0.1f64.cos(), 0.1f64.sin());
        let step = [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]];
        let mut acc = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        for _ in 0..64 {
            let mut next = [[0.0; 3]; 3];
            for (i, row) in next.iter_mut().enumerate() {
                for (j, v) in row.iter_mut().enumerate() {
                    *v = (0..3).map(|k| acc[i][k] * step[k][j]).sum();
                }
            }
            acc = next;
        }
        let t =
            [acc[0][0], acc[0][1], acc[0][2], 0.0, acc[1][0], acc[1][1], acc[1][2], 0.0, acc[2][0], acc[2][1], acc[2][2], 0.0, 0.0, 0.0, 0.0, 1.0];
        assert!(check_rigid_transform(&t).is_ok());
        let mut drift = t;
        drift[0] += 1e-9;
        assert!(check_rigid_transform(&drift).is_err());
    }

    #[test]
    fn suppression_inherits_across_hierarchy_validation_and_selection() {
        let mut m = Model::default();
        let mut parent = inst("1", "Sub:1", None, 0.0, &[]);
        parent.suppressed = true;
        let active_child = inst("1/1", "Pin:1", Some("1"), 0.01, &["P1"]);
        assert!(m.set_instances(vec![parent.clone(), active_child]).is_err(), "active child under suppressed parent must fail validation");

        let mut suppressed_child = inst("1/1", "Pin:1", Some("1"), 0.01, &["P1"]);
        suppressed_child.suppressed = true;
        let active_grandchild = inst("1/1/1", "Bolt:1", Some("1/1"), 0.02, &["B1"]);
        assert!(
            m.set_instances(vec![parent.clone(), suppressed_child.clone(), active_grandchild]).is_err(),
            "active grandchild under suppressed subtree must fail validation"
        );

        let mut suppressed_grandchild = inst("1/1/1", "Bolt:1", Some("1/1"), 0.02, &["B1"]);
        suppressed_grandchild.suppressed = true;
        m.set_instances(vec![parent, suppressed_child, suppressed_grandchild]).unwrap();
        assert!(m.body_set_for_instance("1", true, true).is_err());
        assert!(m.body_set_for_instance("1/1/1", false, true).is_err());
        assert!(m.body_set_for_component("Block", true, true).is_err());
    }

    #[test]
    fn model_backward_compatible_without_instances_and_converts_lengths() {
        // Older model JSON without `instances` deserializes cleanly.
        let old_json = serde_json::json!({
            "display_units": "mm-t-s-N-MPa",
            "sets": {},
            "materials": {},
            "sections": {},
            "reference_points": {},
            "couplings": {},
            "boundary_conditions": {},
            "loads": {},
            "steps": []
        });
        let m: Model = serde_json::from_value(old_json).unwrap();
        assert!(m.instances().is_empty());
        // Serializing an empty-instances model omits `instances` to preserve existing files.
        let saved = serde_json::to_value(m.without_mesh()).unwrap();
        assert!(saved.get("instances").is_none());

        // Model with instances converts translations in metres <-> mm cleanly.
        let mut with = Model::default();
        with.set_instances(vec![inst("1", "Block:1", None, 0.125, &["B"])]).unwrap();
        let mm = with.converted(&|q, v| Some(if q == Q::Length { v * 1000.0 } else { v })).unwrap();
        assert!((mm.instances()[0].origin()[0] - 125.0).abs() < 1e-12);
        let back = mm.from_converted(&mm, &with, &|q, v| Some(if q == Q::Length { v / 1000.0 } else { v })).unwrap();
        assert_eq!(back.instances(), with.instances());

        let roundtrip: Model = serde_json::from_value(serde_json::to_value(&with).unwrap()).unwrap();
        assert_eq!(roundtrip.instances(), with.instances());
    }

    #[test]
    fn body_set_for_instance_respects_children_visibility_and_suppression() {
        let mut m = Model::default();
        let sub = inst("1", "Sub:1", None, 0.0, &[]);
        let p1 = inst("1/1", "Pin:1", Some("1"), 0.01, &["P1"]);
        let mut p2 = inst("1/2", "Pin:2", Some("1"), 0.02, &["P2"]);
        p2.visible = false;
        let mut p3 = inst("1/3", "Pin:3", Some("1"), 0.03, &["P3"]);
        p3.suppressed = true;
        m.set_instances(vec![sub, p1, p2, p3]).unwrap();

        let (ids, bodies, set) = m.body_set_for_instance("Sub:1", true, false).unwrap();
        assert_eq!(ids, vec!["1", "1/1"]);
        assert_eq!(bodies, vec!["P1"]);
        assert_eq!(set.geometry, vec![GeometryRef::body("P1").unwrap()]);

        let (_, bodies_vis, _) = m.body_set_for_instance("Sub:1", true, true).unwrap();
        assert_eq!(bodies_vis, vec!["P1", "P2"]);

        assert!(m.body_set_for_instance("1/3", false, true).is_err());
    }
}
