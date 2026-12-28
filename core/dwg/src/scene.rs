// SPDX-License-Identifier: MIT
//! A drawing's 3D content for the import: its blocks (model space too)
//! with their bodies (B-rep records), meshes (3D faces, polyface and
//! polygon meshes, subdivision meshes) and inserts, the account of every
//! entity, and the [`Plan`] of the components the import makes.
//!
//! - The 3D faces of a block on one layer in one colour make one mesh
//!   body; each polyface, polygon and subdivision mesh is one.
//! - A named block becomes a component, placed by each rigid insert of it
//!   (an array insert places it once per cell); its nested blocks keep
//!   their nesting. Anonymous blocks, and blocks placed by an insert that
//!   scales or mirrors (an occurrence is a rigid placement), are copied
//!   into the component that inserts them, moved by the insert.
//! - What the drawing does not show is planned as hidden (mitcad#6300):
//!   entities that are invisible or on a layer that is off or frozen, and
//!   all that an insert on a frozen layer places. A block's content on
//!   layer `0` has the colour and the state of its insert's layer.
//! - Coordinates are drawing units; the plan's translations and the
//!   import's bodies are millimetres (`unit_mm`).

use std::collections::{BTreeMap, BTreeSet};

use mitcad_dxf::Units;
use mitcad_geom2d::triangulate::{Plane, is_convex, triangulate};
use mitcad_vec3::{cross, unit_div};

use crate::objects::{Color, EntityData, Insert, Kind, types};
use crate::solid::{self, Form};
use crate::{DwgFile, Version};

/// An affine map `p' = m p + t` (rows of `m`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine {
    pub m: [[f64; 3]; 3],
    pub t: [f64; 3],
}

impl Affine {
    pub const IDENTITY: Affine = Affine {
        m: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        t: [0.0; 3],
    };

    pub fn apply(&self, p: [f64; 3]) -> [f64; 3] {
        let m = &self.m;
        [
            m[0][0] * p[0] + m[0][1] * p[1] + m[0][2] * p[2] + self.t[0],
            m[1][0] * p[0] + m[1][1] * p[1] + m[1][2] * p[2] + self.t[1],
            m[2][0] * p[0] + m[2][1] * p[1] + m[2][2] * p[2] + self.t[2],
        ]
    }

    /// `self` after `first`: p -> self(first(p)).
    pub fn after(&self, first: &Affine) -> Affine {
        let mut m = [[0.0; 3]; 3];
        for (i, row) in m.iter_mut().enumerate() {
            for (j, v) in row.iter_mut().enumerate() {
                *v = (0..3).map(|k| self.m[i][k] * first.m[k][j]).sum();
            }
        }
        let t0 = self.apply(first.t);
        Affine { m, t: t0 }
    }

    pub fn determinant(&self) -> f64 {
        let m = &self.m;
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    }

    /// A rotation and a translation (no scale, no mirror).
    pub fn is_rigid(&self) -> bool {
        for i in 0..3 {
            for j in 0..3 {
                let d: f64 = (0..3).map(|k| self.m[k][i] * self.m[k][j]).sum();
                let want = if i == j { 1.0 } else { 0.0 };
                if (d - want).abs() > 1e-9 {
                    return false;
                }
            }
        }
        self.determinant() > 0.0
    }

    pub fn is_identity(&self) -> bool {
        self.m == Affine::IDENTITY.m && self.t == [0.0; 3]
    }

    /// The same map in other length units: the translation scaled.
    pub fn scaled(&self, factor: f64) -> Affine {
        Affine {
            m: self.m,
            t: [self.t[0] * factor, self.t[1] * factor, self.t[2] * factor],
        }
    }

    fn translation(t: [f64; 3]) -> Affine {
        Affine {
            t,
            ..Affine::IDENTITY
        }
    }
}

/// The object coordinate system of an extrusion direction (the arbitrary
/// axis algorithm): columns are its x, y and z axes in world coordinates.
pub fn ocs(extrusion: [f64; 3]) -> Affine {
    let Some(z) = unit_div(extrusion) else {
        return Affine::IDENTITY;
    };
    if (z[0] - 0.0).abs() < 1e-12 && (z[1] - 0.0).abs() < 1e-12 && z[2] > 0.0 {
        return Affine::IDENTITY;
    }
    let limit = 1.0 / 64.0;
    let x = if z[0].abs() < limit && z[1].abs() < limit {
        cross([0.0, 1.0, 0.0], z)
    } else {
        cross([0.0, 0.0, 1.0], z)
    };
    let x = unit_div(x).unwrap_or([1.0, 0.0, 0.0]);
    let y = cross(z, x);
    Affine {
        m: [[x[0], y[0], z[0]], [x[1], y[1], z[1]], [x[2], y[2], z[2]]],
        t: [0.0; 3],
    }
}

/// The transforms an insert places its block with: one, or one per cell
/// of an array, row by row. `base` is the block's base point. Made as they
/// are taken: an array may have 32767 × 32767 cells (mitcad#931).
pub fn insert_transforms(insert: &Insert, base: [f64; 3]) -> impl Iterator<Item = Affine> {
    let (s, c) = insert.rotation.sin_cos();
    let rotate = Affine {
        m: [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]],
        t: [0.0; 3],
    };
    let scale = Affine {
        m: [
            [insert.scale[0], 0.0, 0.0],
            [0.0, insert.scale[1], 0.0],
            [0.0, 0.0, insert.scale[2]],
        ],
        t: [0.0; 3],
    };
    let to_base = Affine::translation([-base[0], -base[1], -base[2]]);
    let local = rotate.after(&scale).after(&to_base);
    let ocs = ocs(insert.extrusion);
    let p = insert.point;
    let (column_spacing, row_spacing) = (insert.column_spacing, insert.row_spacing);
    let columns = insert.columns.max(1);
    (0..insert.rows.max(1)).flat_map(move |row| {
        (0..columns).map(move |col| {
            let cell = rotate.apply([
                f64::from(col) * column_spacing,
                f64::from(row) * row_spacing,
                0.0,
            ]);
            let at = Affine::translation([p[0] + cell[0], p[1] + cell[1], p[2] + cell[2]]);
            ocs.after(&at.after(&local))
        })
    })
}

/// A layer as the import uses it.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerInfo {
    pub name: String,
    pub color: Option<[u8; 3]>,
    pub frozen: bool,
    pub off: bool,
}

/// What a block holds.
#[derive(Clone, Debug, PartialEq)]
pub enum ItemKind {
    /// A B-rep record and the entity type that holds it.
    Brep {
        form: Form,
        bytes: Vec<u8>,
        entity: String,
    },
    /// Triangles (indices into `vertices`), in drawing units.
    Mesh {
        vertices: Vec<[f64; 3]>,
        triangles: Vec<[u32; 3]>,
        entity: String,
        /// The entities it was made of (3D faces merge).
        entities: usize,
    },
    Insert {
        insert: Insert,
        entity: String,
    },
}

/// An item of a block.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// The entity's handle (the first one for merged 3D faces).
    pub handle: u64,
    pub layer: Option<u64>,
    pub color: Color,
    /// Invisible on its own, whatever its layer.
    pub invisible: bool,
    pub kind: ItemKind,
}

/// A block (model space too).
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub handle: u64,
    pub name: String,
    pub base: [f64; 3],
    pub anonymous: bool,
    pub items: Vec<Item>,
}

/// The account of a drawing's entities.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct Account {
    /// Entities by type, of model space and the blocks.
    pub entities: BTreeMap<String, usize>,
    /// Entities taken as bodies, meshes or inserts, by type.
    pub taken: BTreeMap<String, usize>,
    /// Entities left out, by type, with why.
    pub left_out: BTreeMap<String, (usize, String)>,
    /// Entities of paper space (not imported).
    pub paper_space: usize,
    pub warnings: Vec<String>,
}

impl Account {
    fn left_out(&mut self, entity: &str, why: &str) {
        let e = self
            .left_out
            .entry(entity.to_owned())
            .or_insert((0, why.to_owned()));
        e.0 += 1;
    }

    fn take(&mut self, entity: &str) {
        *self.taken.entry(entity.to_owned()).or_insert(0) += 1;
    }
}

/// The drawing's 3D content.
#[derive(Clone, Debug)]
pub struct Scene {
    pub version: Version,
    pub units: Units,
    /// Millimetres per drawing unit (1 when the drawing names no unit).
    pub unit_mm: f64,
    /// The drawing names no unit: millimetres were assumed.
    pub units_assumed: bool,
    /// The model space's `$EXTMIN` and `$EXTMAX`, drawing units.
    pub extents: Option<([f64; 3], [f64; 3])>,
    pub layers: BTreeMap<u64, LayerInfo>,
    pub blocks: BTreeMap<u64, Block>,
    pub model_space: u64,
    pub account: Account,
    /// The blocks the paper space's own inserts insert (paper space is not
    /// imported; the plan's warnings say so of their blocks).
    pub paper_inserts: BTreeSet<u64>,
}

/// 2D entities: drawn, not modelled.
const DRAWN: &[&str] = &[
    "LINE",
    "ARC",
    "CIRCLE",
    "ELLIPSE",
    "SPLINE",
    "LWPOLYLINE",
    "POINT",
    "TEXT",
    "MTEXT",
    "ATTRIB",
    "ATTDEF",
    "DIMENSION",
    "LEADER",
    "MLEADER",
    "HATCH",
    "SOLID",
    "TRACE",
    "SHAPE",
    "RAY",
    "XLINE",
    "TOLERANCE",
    "MLINE",
    "VIEWPORT",
    "IMAGE",
    "WIPEOUT",
];

/// A face of a mesh cut into triangles, its corners in `vertices`: a convex
/// one as a fan from its first corner, one with an inward corner by ear
/// clipping in its plane (mitcad#6466: a fan lay partly outside it).
fn cut_face(vertices: &[[f64; 3]], face: &[u32], out: &mut Vec<[u32; 3]>) {
    if face.len() > 3 {
        let corners: Vec<[f64; 3]> = face.iter().map(|&i| vertices[i as usize]).collect();
        let inward = Plane::of(&corners).is_some_and(|plane| {
            let flat: Vec<[f64; 2]> = corners.iter().map(|&p| plane.flat(p)).collect();
            !is_convex(&flat)
        });
        if inward {
            out.extend(triangulate(vertices, face, &[]));
            return;
        }
    }
    for k in 1..face.len().saturating_sub(1) {
        out.push([face[0], face[k], face[k + 1]]);
    }
}

impl Scene {
    pub fn of(file: &DwgFile) -> Scene {
        let mut account = Account {
            warnings: file.warnings.clone(),
            ..Default::default()
        };
        let header = file.header.clone().unwrap_or_default();
        let units = header
            .insunits
            .and_then(|c| Units::from_code(i32::from(c)))
            .unwrap_or_default();
        let (unit_mm, units_assumed) = match units.millimeters() {
            Some(mm) => (mm, false),
            None => (1.0, true),
        };
        if units_assumed {
            account
                .warnings
                .push("the drawing names no length unit: millimeters assumed".into());
        }
        // Extents never computed are stored empty (minimum 1e20, maximum
        // -1e20).
        let extents = header
            .extmin
            .zip(header.extmax)
            .filter(|(a, b)| (0..3).all(|k| a[k] <= b[k]));
        if header.extmin.is_some() && extents.is_none() {
            account
                .warnings
                .push("the drawing's extents ($EXTMIN, $EXTMAX) are not set".into());
        }

        let mut layers = BTreeMap::new();
        let mut blocks = BTreeMap::new();
        let mut model_space = None;
        for o in file.objects.values() {
            match &o.kind {
                Kind::Layer(l) => {
                    layers.insert(
                        o.handle,
                        LayerInfo {
                            name: l.name.clone(),
                            color: l.color.rgb(),
                            frozen: l.frozen,
                            off: l.off,
                        },
                    );
                }
                Kind::BlockHeader(b) => {
                    if b.name.eq_ignore_ascii_case("*Model_Space") {
                        model_space = Some(o.handle);
                    }
                    blocks.insert(
                        o.handle,
                        Block {
                            handle: o.handle,
                            name: b.name.clone(),
                            base: b.base,
                            anonymous: b.name.starts_with('*'),
                            items: Vec::new(),
                        },
                    );
                }
                _ => {}
            }
        }
        let model_space = model_space.unwrap_or_else(|| {
            account.warnings.push(
                "the drawing has no model space block: its entities are taken as model space"
                    .into(),
            );
            0
        });
        blocks.entry(model_space).or_insert_with(|| Block {
            handle: model_space,
            name: "*Model_Space".into(),
            base: [0.0; 3],
            anonymous: true,
            items: Vec::new(),
        });

        // The vertices of each polyline, by owner.
        let mut owned: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
        for o in file.objects.values() {
            if let Kind::Entity(c, _) = &o.kind
                && c.entmode == 0
                && let Some(owner) = c.owner
                && matches!(
                    o.type_code,
                    types::VERTEX_MESH
                        | types::VERTEX_PFACE
                        | types::VERTEX_PFACE_FACE
                        | types::SEQEND
                        | types::VERTEX_2D
                        | types::VERTEX_3D
                )
            {
                owned.entry(owner).or_default().push(o.handle);
            }
        }
        // 3D faces merge by block, layer and colour, the invisible ones
        // apart.
        let mut faces: BTreeMap<(u64, Option<u64>, String, bool), MergedFaces> = BTreeMap::new();
        let mut paper_inserts = BTreeSet::new();

        for o in file.objects.values() {
            let Kind::Entity(common, data) = &o.kind else {
                continue;
            };
            let name = o.type_name.as_str();
            // Parts of polylines and inserts are accounted with them.
            if matches!(
                o.type_code,
                types::VERTEX_2D
                    | types::VERTEX_3D
                    | types::VERTEX_MESH
                    | types::VERTEX_PFACE
                    | types::VERTEX_PFACE_FACE
                    | types::SEQEND
                    | types::BLOCK
                    | types::ENDBLK
            ) || (name == "ATTRIB" && common.entmode == 0)
            {
                continue;
            }
            let block = match common.entmode {
                2 => model_space,
                1 => {
                    account.paper_space += 1;
                    if let EntityData::Insert(insert) = data {
                        paper_inserts.insert(insert.block);
                    }
                    continue;
                }
                _ => match common.owner {
                    Some(owner) if blocks.contains_key(&owner) => owner,
                    _ => {
                        account.left_out(name, "its owner is not a block");
                        continue;
                    }
                },
            };
            *account.entities.entry(name.to_owned()).or_insert(0) += 1;
            let item = |kind| Item {
                handle: o.handle,
                layer: common.layer,
                color: common.color,
                invisible: common.invisible,
                kind,
            };
            let new = match data {
                EntityData::Brep(b) => match solid::record(b, file.stored_breps.get(&o.handle)) {
                    Some((form, bytes)) => Some(item(ItemKind::Brep {
                        form,
                        bytes,
                        entity: name.to_owned(),
                    })),
                    None => {
                        if let crate::objects::BrepData::Unreadable(why) = b {
                            account.warnings.push(format!(
                                "{name} {:X}: its B-rep data could not be read ({why})",
                                o.handle
                            ));
                        }
                        account.left_out(name, "no B-rep data");
                        None
                    }
                },
                EntityData::Face3d { corners, .. } => {
                    let color = format!("{:?}", common.color);
                    let key = (block, common.layer, color, common.invisible);
                    let e = faces
                        .entry(key)
                        .or_insert((o.handle, Vec::new(), Vec::new(), 0));
                    let first = e.1.len() as u32;
                    let quad = corners[3] != corners[2];
                    e.1.extend_from_slice(&corners[..if quad { 4 } else { 3 }]);
                    let face: Vec<u32> = (first..e.1.len() as u32).collect();
                    cut_face(&e.1, &face, &mut e.2);
                    e.3 += 1;
                    account.take(name);
                    None
                }
                EntityData::PolyfaceMesh {
                    owned: list,
                    first_last,
                    ..
                } => match polyface(file, o.handle, list, *first_last, &owned) {
                    Ok((vertices, triangles)) => Some(item(ItemKind::Mesh {
                        vertices,
                        triangles,
                        entity: "POLYLINE (polyface mesh)".into(),
                        entities: 1,
                    })),
                    Err(e) => {
                        account.left_out("POLYLINE (polyface mesh)", &e);
                        None
                    }
                },
                EntityData::PolygonMesh {
                    flags,
                    m,
                    n,
                    owned: list,
                    first_last,
                } => {
                    match polygon_mesh(file, o.handle, *flags, *m, *n, list, *first_last, &owned) {
                        Ok((vertices, triangles)) => Some(item(ItemKind::Mesh {
                            vertices,
                            triangles,
                            entity: "POLYLINE (polygon mesh)".into(),
                            entities: 1,
                        })),
                        Err(e) => {
                            account.left_out("POLYLINE (polygon mesh)", &e);
                            None
                        }
                    }
                }
                EntityData::Mesh {
                    vertices, faces, ..
                } => {
                    let mut triangles = Vec::new();
                    for f in faces {
                        cut_face(vertices, f, &mut triangles);
                    }
                    Some(item(ItemKind::Mesh {
                        vertices: vertices.clone(),
                        triangles,
                        entity: name.to_owned(),
                        entities: 1,
                    }))
                }
                EntityData::Insert(insert) => {
                    if blocks.contains_key(&insert.block) {
                        Some(item(ItemKind::Insert {
                            insert: insert.clone(),
                            entity: name.to_owned(),
                        }))
                    } else {
                        account.left_out(name, "its block is not in the drawing");
                        None
                    }
                }
                _ => {
                    let why = if DRAWN.contains(&name) {
                        "a 2D entity (drawn, not modeled)"
                    } else if name.starts_with("POLYLINE") {
                        "a 2D or 3D polyline (a wire)"
                    } else if o.type_name.ends_with("SURFACE") {
                        "a surface without B-rep data"
                    } else {
                        "not converted"
                    };
                    let label = match o.type_code {
                        types::POLYLINE_2D => "POLYLINE (2D)",
                        types::POLYLINE_3D => "POLYLINE (3D)",
                        _ => name,
                    };
                    account.left_out(label, why);
                    None
                }
            };
            if let Some(new) = new {
                match &new.kind {
                    ItemKind::Brep { .. } | ItemKind::Insert { .. } => account.take(name),
                    ItemKind::Mesh { entity, .. } => account.take(entity),
                }
                if let Some(b) = blocks.get_mut(&block) {
                    b.items.push(new);
                }
            }
        }
        for ((block, layer, _, invisible), (handle, vertices, triangles, count)) in faces {
            let color = file
                .objects
                .get(&handle)
                .and_then(|o| match &o.kind {
                    Kind::Entity(c, _) => Some(c.color),
                    _ => None,
                })
                .unwrap_or_default();
            if let Some(b) = blocks.get_mut(&block) {
                b.items.push(Item {
                    handle,
                    layer,
                    color,
                    invisible,
                    kind: ItemKind::Mesh {
                        vertices,
                        triangles,
                        entity: "3DFACE".into(),
                        entities: count,
                    },
                });
            }
        }
        for b in blocks.values_mut() {
            b.items.sort_by_key(|i| i.handle);
        }
        for (handle, kind, why) in &file.failed {
            let kind = if kind.is_empty() { "an object" } else { kind };
            account
                .warnings
                .push(format!("{kind} {handle:X} could not be read: {why}"));
        }
        Scene {
            version: file.version,
            units,
            unit_mm,
            units_assumed,
            extents,
            layers,
            blocks,
            model_space,
            account,
            paper_inserts,
        }
    }

    /// The layer name of an item ("0" when unknown).
    pub fn layer_name(&self, layer: Option<u64>) -> &str {
        layer
            .and_then(|l| self.layers.get(&l))
            .map_or(LAYER_0, |l| l.name.as_str())
    }

    /// Whether a block holds bodies or meshes, itself or through its
    /// inserts.
    pub fn has_content(&self, block: u64) -> bool {
        let mut seen = BTreeSet::new();
        self.content(block, &mut seen)
    }

    fn content(&self, block: u64, seen: &mut BTreeSet<u64>) -> bool {
        if !seen.insert(block) {
            return false;
        }
        let Some(b) = self.blocks.get(&block) else {
            return false;
        };
        b.items.iter().any(|i| match &i.kind {
            ItemKind::Insert { insert, .. } => self.content(insert.block, seen),
            _ => true,
        })
    }

    /// The plan of components, within [`PLAN_BUDGET`].
    pub fn plan(&self) -> Plan {
        self.plan_within(PLAN_BUDGET)
    }

    /// The plan of components, placing at most `limit` bodies and
    /// occurrences in the world (an occurrence's contents count once per
    /// occurrence of it, at every level); what is left over is not planned,
    /// with a warning.
    pub fn plan_within(&self, limit: u64) -> Plan {
        let mut planner = Planner {
            scene: self,
            plan: Plan {
                nodes: vec![Node {
                    name: String::new(),
                    block: Some(self.model_space),
                    bodies: Vec::new(),
                    children: Vec::new(),
                }],
                flattened: 0,
                warnings: Vec::new(),
            },
            nodes: BTreeMap::new(),
            stack: vec![self.model_space],
            budget: Budget {
                total: limit,
                left: limit,
                per_occurrence: BTreeMap::new(),
                exhausted: false,
            },
            when_off: BTreeMap::new(),
        };
        planner.fill(0, self.model_space, Affine::IDENTITY, Within::default(), 1);
        let Planner {
            mut plan, budget, ..
        } = planner;
        if budget.exhausted {
            plan.warnings.push(format!(
                "the drawing places more than {} bodies and occurrences (counting each occurrence's contents): the rest are not imported",
                budget.total
            ));
        }
        // Blocks with bodies that model space does not insert: definitions
        // only, or a layout's content (paper space is not imported).
        let paper = |b: &Block| b.name.to_ascii_lowercase().starts_with("*paper_space");
        let reached = self.inserted_from(vec![self.model_space]);
        let in_paper = self.inserted_from(
            self.blocks
                .values()
                .filter(|b| paper(b))
                .map(|b| b.handle)
                .chain(self.paper_inserts.iter().copied())
                .collect(),
        );
        for b in self.blocks.values() {
            let bodies = b
                .items
                .iter()
                .filter(|i| !matches!(i.kind, ItemKind::Insert { .. }))
                .count();
            if bodies > 0 && !reached.contains(&b.handle) && !paper(b) {
                let where_ = if in_paper.contains(&b.handle) {
                    "inserted only in paper space (a layout)"
                } else {
                    "inserted nowhere"
                };
                plan.warnings.push(format!(
                    "the block {} ({bodies} bodies or meshes) is {where_}: not imported",
                    b.name
                ));
            }
        }
        plan
    }

    /// The blocks `from` and those their inserts insert, at any depth.
    fn inserted_from(&self, mut todo: Vec<u64>) -> BTreeSet<u64> {
        let mut reached = BTreeSet::new();
        while let Some(b) = todo.pop() {
            if !reached.insert(b) {
                continue;
            }
            for item in self.blocks.get(&b).map_or(&[][..], |b| &b.items) {
                if let ItemKind::Insert { insert, .. } = &item.kind {
                    todo.push(insert.block);
                }
            }
        }
        reached
    }

    /// The colour and the state an item has from its layer. `layer_0` is
    /// what stands for layer `0` in a block (its insert's layer); None in
    /// model space, where the layer `0` is a layer like the others.
    fn look(&self, layer: Option<u64>, layer_0: Option<Look>) -> Look {
        match layer_0 {
            Some(look) if self.layer_name(layer) == LAYER_0 => look,
            _ => layer
                .and_then(|l| self.layers.get(&l))
                .map_or_else(Look::default, |l| Look {
                    color: l.color,
                    off: l.off,
                    frozen: l.frozen,
                }),
        }
    }

    /// What an insert on a layer that is off does to its block's content.
    fn when_off(&self, block: u64) -> WhenOff {
        let mut found = WhenOff::default();
        let mut seen = BTreeSet::new();
        let mut todo = vec![(block, Layer0::Insert)];
        while let Some((block, layer_0)) = todo.pop() {
            if !seen.insert((block, layer_0)) {
                continue;
            }
            for item in self.blocks.get(&block).map_or(&[][..], |b| &b.items) {
                if item.invisible {
                    continue;
                }
                let state = if self.layer_name(item.layer) == LAYER_0 {
                    layer_0
                } else {
                    let look = self.look(item.layer, None);
                    if look.frozen {
                        continue;
                    }
                    if look.off { Layer0::Off } else { Layer0::On }
                };
                match (&item.kind, state) {
                    (ItemKind::Insert { insert, .. }, _) => todo.push((insert.block, state)),
                    (_, Layer0::Insert) => found.hides = true,
                    (_, Layer0::On) => found.shows = true,
                    (_, Layer0::Off) => {}
                }
            }
        }
        found
    }
}

/// The layer whose content in a block takes the layer of the insert that
/// places it.
const LAYER_0: &str = "0";

/// What a layer gives an item: the colour "by layer" and its state.
#[derive(Clone, Copy, Debug, Default)]
struct Look {
    color: Option<[u8; 3]>,
    off: bool,
    frozen: bool,
}

/// What the layer `0` of a block's content is, for [`Scene::when_off`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Layer0 {
    /// The layer of the insert asked about.
    Insert,
    /// A layer that is on, whatever that insert's is.
    On,
    /// A layer that is off, whatever that insert's is.
    Off,
}

/// A block's content placed by an insert on a layer that is off.
#[derive(Clone, Copy, Debug, Default)]
struct WhenOff {
    /// Some of it is on layer `0`: hidden.
    hides: bool,
    /// Some of it is on layers of its own that are on: shown.
    shows: bool,
}

/// What a block's content takes from the insert that places it.
#[derive(Clone, Copy, Debug, Default)]
struct Within {
    /// The colour "by block".
    by_block: Option<[u8; 3]>,
    /// What stands for layer `0`; None in model space.
    layer_0: Option<Look>,
    /// Everything is hidden (content copied in place of an insert that is
    /// hidden).
    hidden: bool,
}

/// A plan while it is made.
struct Planner<'a> {
    scene: &'a Scene,
    plan: Plan,
    /// The nodes by block, and whether they are the one whose content on
    /// layer `0` is hidden while the rest shows ([`Planner::fill`]).
    nodes: BTreeMap<(u64, bool), usize>,
    /// The blocks being filled, outermost first.
    stack: Vec<u64>,
    budget: Budget,
    /// [`Scene::when_off`] of the blocks asked about.
    when_off: BTreeMap<u64, WhenOff>,
}

impl Planner<'_> {
    /// Adds a block's items to node `node`, moved by `at` (identity unless
    /// the block is copied into the node). `copies` is how many times the
    /// node is placed in the world so far (what each item added here costs
    /// of the budget). Returns the instances the items place per
    /// occurrence of the node.
    ///
    /// An insert that hides all it places (invisible, on a frozen layer, or
    /// on a layer that is off with all content on layer `0`) is a hidden
    /// occurrence of the shared node. One on a layer that is off whose
    /// content is partly on layers of its own shows that part: a node of
    /// its own, in which the bodies on layer `0` are hidden (mitcad#6300).
    /// Inserts that hide what they place come last: a node takes the
    /// colours of its first insert, a shown one when there is one here.
    fn fill(&mut self, node: usize, block: u64, at: Affine, within: Within, copies: u64) -> u64 {
        let scene = self.scene;
        let Some(b) = scene.blocks.get(&block) else {
            return 0;
        };
        let mut placed_here = 0u64;
        let mut hiding = Vec::new();
        for last in [false, true] {
            let items = if last {
                std::mem::take(&mut hiding)
            } else {
                (0..b.items.len()).collect()
            };
            for index in items {
                if self.budget.exhausted {
                    return placed_here;
                }
                let item = &b.items[index];
                let look = scene.look(item.layer, within.layer_0);
                let color = match item.color {
                    Color::ByBlock => within.by_block,
                    Color::ByLayer => look.color,
                    c => c.rgb(),
                };
                let hidden = within.hidden || item.invisible || look.frozen;
                let ItemKind::Insert { insert, .. } = &item.kind else {
                    if !self.budget.take(copies) {
                        return placed_here;
                    }
                    self.plan.nodes[node].bodies.push(PlacedItem {
                        block,
                        item: index,
                        transform: at,
                        color,
                        layer: item.layer,
                        hidden: hidden || look.off,
                    });
                    placed_here = placed_here.saturating_add(1);
                    continue;
                };
                let Some(inner) = scene.blocks.get(&insert.block) else {
                    continue;
                };
                if !scene.has_content(insert.block) {
                    continue;
                }
                // Whether all it places is hidden, else whether only the
                // content on layer `0` is.
                let (mut hides, mut hides_layer_0) = (hidden, false);
                if !hidden && look.off {
                    let content = *self
                        .when_off
                        .entry(insert.block)
                        .or_insert_with(|| scene.when_off(insert.block));
                    hides = content.hides && !content.shows;
                    hides_layer_0 = content.hides && content.shows;
                }
                if hides && !last {
                    hiding.push(index);
                    continue;
                }
                if self.stack.contains(&insert.block) {
                    self.plan.warnings.push(format!(
                        "the block {} inserts itself: left out there",
                        inner.name
                    ));
                    continue;
                }
                let inside = Within {
                    by_block: color,
                    layer_0: Some(Look {
                        color: look.color,
                        off: hides_layer_0,
                        frozen: false,
                    }),
                    hidden: false,
                };
                self.stack.push(insert.block);
                let mut copied_warned = false;
                for t in insert_transforms(insert, inner.base) {
                    if self.budget.exhausted {
                        break;
                    }
                    let placed = at.after(&t);
                    if !inner.anonymous && placed.is_rigid() {
                        let key = (insert.block, hides_layer_0);
                        let child = match self.nodes.get(&key).copied() {
                            Some(c) => {
                                // Another occurrence: it places the node's
                                // contents again.
                                let more = self.budget.inside(c).saturating_add(1);
                                if !self.budget.take(copies.saturating_mul(more)) {
                                    break;
                                }
                                c
                            }
                            None => {
                                if !self.budget.take(copies) {
                                    break;
                                }
                                let c = self.plan.nodes.len();
                                self.plan.nodes.push(Node {
                                    name: inner.name.clone(),
                                    block: Some(insert.block),
                                    bodies: Vec::new(),
                                    children: Vec::new(),
                                });
                                self.nodes.insert(key, c);
                                let placed_inside =
                                    self.fill(c, insert.block, Affine::IDENTITY, inside, copies);
                                self.budget.per_occurrence.insert(c, placed_inside);
                                c
                            }
                        };
                        self.plan.nodes[node].children.push(Child {
                            node: child,
                            at: placed.scaled(scene.unit_mm),
                            hidden: hides,
                        });
                        let more = self.budget.inside(child).saturating_add(1);
                        placed_here = placed_here.saturating_add(more);
                    } else {
                        // Copied into this node, moved by the insert.
                        self.plan.flattened += 1;
                        // Once per insert, not per cell of an array.
                        if !inner.anonymous && !copied_warned {
                            copied_warned = true;
                            self.plan.warnings.push(format!(
                                "an insert of {} scales or mirrors it: its contents are copied in place, not an occurrence",
                                inner.name
                            ));
                        }
                        let inside = Within {
                            hidden: hides,
                            ..inside
                        };
                        let placed_inside = self.fill(node, insert.block, placed, inside, copies);
                        placed_here = placed_here.saturating_add(placed_inside);
                    }
                }
                self.stack.pop();
            }
        }
        placed_here
    }
}

/// The most bodies and occurrences a plan places in the world (counting an
/// occurrence's contents once per occurrence): an insert array may have
/// 32767 × 32767 cells, and nested arrays multiply (mitcad#931).
pub const PLAN_BUDGET: u64 = 1_000_000;

/// What a plan may still place.
struct Budget {
    total: u64,
    left: u64,
    /// Per node: the instances one occurrence of it places (its bodies,
    /// its occurrences and their contents).
    per_occurrence: BTreeMap<usize, u64>,
    /// Something did not fit: nothing more is planned.
    exhausted: bool,
}

impl Budget {
    /// Takes `n` instances; false, taking nothing, when they do not fit.
    fn take(&mut self, n: u64) -> bool {
        if self.exhausted || n > self.left {
            self.exhausted = true;
            return false;
        }
        self.left -= n;
        true
    }

    /// The instances one occurrence of a node places in it.
    fn inside(&self, node: usize) -> u64 {
        self.per_occurrence.get(&node).copied().unwrap_or(0)
    }
}

/// A body of a node: a block's item, moved by `transform` (drawing
/// units) within the node.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedItem {
    pub block: u64,
    pub item: usize,
    pub transform: Affine,
    pub color: Option<[u8; 3]>,
    /// The entity's own layer (layer `0` too, where its colour and state
    /// are its insert's layer's).
    pub layer: Option<u64>,
    /// The drawing does not show it.
    pub hidden: bool,
}

/// An occurrence of a node in another one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Child {
    pub node: usize,
    /// Its placement, in millimetres.
    pub at: Affine,
    /// The drawing shows nothing of what it places.
    pub hidden: bool,
}

/// A component of the plan (node 0 is the root, the model space).
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub name: String,
    pub block: Option<u64>,
    pub bodies: Vec<PlacedItem>,
    /// Occurrences of other nodes.
    pub children: Vec<Child>,
}

/// The components the import makes.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub nodes: Vec<Node>,
    /// Inserts whose blocks were copied in place.
    pub flattened: usize,
    pub warnings: Vec<String>,
}

impl Plan {
    /// How many times each node is placed (the root once).
    pub fn occurrences(&self) -> Vec<usize> {
        let mut count = vec![0usize; self.nodes.len()];
        count[0] = 1;
        for n in &self.nodes {
            for c in &n.children {
                count[c.node] += 1;
            }
        }
        count
    }
}

/// The vertices of a polyline, in order: its list, or its chain from the
/// first to the last, or those it owns by handle.
fn vertex_handles(
    file: &DwgFile,
    polyline: u64,
    list: &[u64],
    first_last: Option<(u64, u64)>,
    owned: &BTreeMap<u64, Vec<u64>>,
) -> Vec<u64> {
    if !list.is_empty() {
        return list.to_vec();
    }
    if let Some((first, last)) = first_last {
        let mut out = vec![first];
        let mut at = first;
        while at != last && out.len() < 1_000_000 {
            let next = match file.objects.get(&at).map(|o| &o.kind) {
                Some(Kind::Entity(c, _)) => c.next,
                _ => None,
            };
            match next {
                Some(n) if file.objects.contains_key(&n) => {
                    out.push(n);
                    at = n;
                }
                _ => break,
            }
        }
        if out.last() == Some(&last) {
            return out;
        }
    }
    let mut v = owned.get(&polyline).cloned().unwrap_or_default();
    v.sort_unstable();
    v
}

type MeshData = (Vec<[f64; 3]>, Vec<[u32; 3]>);

/// 3D faces merged: the first one's handle, the vertices, the triangles
/// and how many faces.
type MergedFaces = (u64, Vec<[f64; 3]>, Vec<[u32; 3]>, usize);

fn polyface(
    file: &DwgFile,
    handle: u64,
    list: &[u64],
    first_last: Option<(u64, u64)>,
    owned: &BTreeMap<u64, Vec<u64>>,
) -> Result<MeshData, String> {
    let mut vertices = Vec::new();
    let mut faces: Vec<Vec<u32>> = Vec::new();
    for h in vertex_handles(file, handle, list, first_last, owned) {
        match file.objects.get(&h).map(|o| &o.kind) {
            Some(Kind::Entity(_, EntityData::MeshVertex { point, .. })) => vertices.push(*point),
            Some(Kind::Entity(_, EntityData::FaceRecord { indices })) => {
                let face: Vec<u32> = indices
                    .iter()
                    .filter(|&&i| i != 0)
                    .map(|&i| u32::from(i.unsigned_abs()) - 1)
                    .collect();
                // Two corners are an edge of its own, not a face.
                if face.len() >= 3 {
                    faces.push(face);
                }
            }
            _ => {}
        }
    }
    if faces
        .iter()
        .flatten()
        .any(|&i| i as usize >= vertices.len())
    {
        return Err("a face refers to a vertex the mesh does not have".into());
    }
    if faces.is_empty() {
        return Err("no faces".into());
    }
    let mut triangles = Vec::new();
    for face in &faces {
        cut_face(&vertices, face, &mut triangles);
    }
    Ok((vertices, triangles))
}

#[allow(clippy::too_many_arguments)]
fn polygon_mesh(
    file: &DwgFile,
    handle: u64,
    flags: i16,
    m: i16,
    n: i16,
    list: &[u64],
    first_last: Option<(u64, u64)>,
    owned: &BTreeMap<u64, Vec<u64>>,
) -> Result<MeshData, String> {
    let mut vertices = Vec::new();
    for h in vertex_handles(file, handle, list, first_last, owned) {
        if let Some(Kind::Entity(_, EntityData::MeshVertex { point, .. })) =
            file.objects.get(&h).map(|o| &o.kind)
        {
            vertices.push(*point);
        }
    }
    let (m, n) = (m.max(0) as usize, n.max(0) as usize);
    if m < 2 || n < 2 || vertices.len() < m * n {
        return Err(format!("a {m} x {n} mesh of {} vertices", vertices.len()));
    }
    let closed_m = flags & 1 != 0;
    let closed_n = flags & 32 != 0;
    let mut triangles = Vec::new();
    let rows = if closed_m { m } else { m - 1 };
    let cols = if closed_n { n } else { n - 1 };
    for i in 0..rows {
        for j in 0..cols {
            let a = (i * n + j) as u32;
            let b = (i * n + (j + 1) % n) as u32;
            let c = (((i + 1) % m) * n + (j + 1) % n) as u32;
            let d = (((i + 1) % m) * n + j) as u32;
            cut_face(&vertices, &[a, b, c, d], &mut triangles);
        }
    }
    Ok((vertices, triangles))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testfile;

    /// The meshes and inserts of a scene's blocks, each with its block.
    fn meshes_and_inserts(scene: &Scene) -> Vec<(u64, &ItemKind)> {
        scene
            .blocks
            .values()
            .flat_map(|b| b.items.iter().map(|i| (b.handle, &i.kind)))
            .filter(|(_, kind)| !matches!(kind, ItemKind::Brep { .. }))
            .collect()
    }

    #[test]
    fn the_test_drawing_as_a_scene_and_a_plan() {
        let read = |v| crate::read(&testfile::write(&testfile::test_drawing(), v)).unwrap();
        let newest = read(Version::R2018);
        let newest = Scene::of(&newest);
        assert!(!meshes_and_inserts(&newest).is_empty());
        for v in Version::ALL {
            let file = read(v);
            let scene = Scene::of(&file);
            // The faces', polyface's and mesh's points and triangles and
            // the inserts are the same whatever version stored them.
            assert_eq!(
                meshes_and_inserts(&scene),
                meshes_and_inserts(&newest),
                "{v}"
            );
            assert_eq!(scene.unit_mm, 1.0, "{v}");
            assert_eq!(scene.units_assumed, v < Version::R2000, "{v}");
            let a = &scene.account;
            assert_eq!(a.taken["3DSOLID"], 2, "{v}");
            assert_eq!(a.taken["3DFACE"], 2, "{v}");
            assert_eq!(a.taken["POLYLINE (polyface mesh)"], 1, "{v}");
            assert_eq!(a.taken["MESH"], 1, "{v}");
            assert_eq!(a.left_out["LINE"].0, 1, "{v}");
            let plan = scene.plan();
            // The root, Segment and Brace.
            assert_eq!(plan.nodes.len(), 3, "{v}");
            let names: Vec<&str> = plan.nodes.iter().map(|n| n.name.as_str()).collect();
            assert_eq!(names, ["", "Segment", "Brace"]);
            // Segment twice, Brace twice in each Segment and six times in
            // the array (rigid); the scaled insert is copied.
            assert_eq!(plan.occurrences(), [1, 2, 8], "{v}");
            assert_eq!(plan.flattened, 1);
            // The root: the 3D faces (one mesh), the polyface mesh, the
            // subdivision mesh and the scaled brace's cube.
            assert_eq!(plan.nodes[0].bodies.len(), 4, "{v}");
            assert_eq!(plan.nodes[1].bodies.len(), 1);
            assert_eq!(plan.nodes[2].bodies.len(), 1);
            let scaled = plan.nodes[0]
                .bodies
                .iter()
                .find(|b| !b.transform.is_identity())
                .unwrap();
            assert_eq!(scaled.transform.apply([1.0, 1.0, 1.0]), [72.0, 2.0, 2.0]);
            // The second Segment turned a quarter.
            let t = plan.nodes[0].children[1].at;
            let p = t.apply([1.0, 0.0, 0.0]);
            assert!(
                (p[0] - 0.0).abs() < 1e-12 && (p[1] - 21.0).abs() < 1e-12,
                "{p:?}"
            );
            // The brace's colour comes from its layer (red), the chord's
            // is its own (green).
            assert_eq!(plan.nodes[2].bodies[0].color, Some([255, 0, 0]));
            assert_eq!(plan.nodes[1].bodies[0].color, Some([0, 255, 0]));
        }
    }

    /// The area of a mesh and the volume it encloses.
    fn area_and_volume(vertices: &[[f64; 3]], triangles: &[[u32; 3]]) -> (f64, f64) {
        let (mut area, mut volume) = (0.0, 0.0);
        for t in triangles {
            let [a, b, c] = t.map(|i| vertices[i as usize]);
            let n = cross(mitcad_vec3::sub(b, a), mitcad_vec3::sub(c, a));
            area += mitcad_vec3::norm(n) / 2.0;
            volume += mitcad_vec3::dot(a, n) / 6.0;
        }
        (area, volume)
    }

    #[test]
    fn a_mesh_face_with_an_inward_corner_is_cut_inside_itself() {
        // mitcad#6466: a fan from the first corner gave the subdivision
        // mesh an area of 16 (its volume right all the same), the
        // polyface mesh one of 20 and the others one of 12.
        let drawing = testfile::test_case("inward-corners").unwrap();
        for v in Version::ALL {
            let file = crate::read(&testfile::write(&drawing, v)).unwrap();
            let scene = Scene::of(&file);
            let mesh = |handle: u64| {
                scene.blocks[&scene.model_space]
                    .items
                    .iter()
                    .find_map(|i| match &i.kind {
                        ItemKind::Mesh {
                            vertices,
                            triangles,
                            ..
                        } if i.handle == handle => Some((vertices, triangles)),
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("{v}: no mesh {handle:x}"))
            };
            // The L-shaped prism: two faces of area 3, sides of area 8.
            let (vertices, triangles) = mesh(0x64);
            assert_eq!(triangles.len(), 20, "{v}");
            let (area, volume) = area_and_volume(vertices, triangles);
            assert!((area - 14.0).abs() < 1e-9, "{v}: {area}");
            assert!((volume - 3.0).abs() < 1e-9, "{v}: {volume}");
            // The arrowhead of area 4 and the rectangle of area 8, which
            // keeps the diagonal from its first corner.
            let (vertices, triangles) = mesh(0x65);
            assert_eq!(triangles.len(), 4, "{v}");
            let (area, _) = area_and_volume(vertices, triangles);
            assert!((area - 12.0).abs() < 1e-9, "{v}: {area}");
            assert_eq!(triangles[2..], [[0, 3, 4], [0, 4, 5]], "{v}");
            // The 3D face, an arrowhead as well.
            let (vertices, triangles) = mesh(0x6f);
            let (area, _) = area_and_volume(vertices, triangles);
            assert!((area - 4.0).abs() < 1e-9, "{v}: {area}");
            // A polygon mesh of one cell, on the arrowhead's vertices.
            let grid = [0x66, 0x67, 0x69, 0x68];
            let none = BTreeMap::new();
            let (vertices, triangles) =
                polygon_mesh(&file, 0x65, 0, 2, 2, &grid, None, &none).unwrap();
            let (area, _) = area_and_volume(&vertices, &triangles);
            assert!((area - 4.0).abs() < 1e-9, "{v}: {area}");
        }
    }

    #[test]
    fn bodies_have_their_layers_colour_and_know_a_layer_that_is_off() {
        // mitcad#6291: the layers as each version stores them.
        let drawing = testfile::test_case("layers").unwrap();
        for v in [
            Version::R2000,
            Version::R2004,
            Version::R2010,
            Version::R2018,
        ] {
            let file = crate::read(&testfile::write(&drawing, v)).unwrap();
            let scene = Scene::of(&file);
            let plan = scene.plan();
            let of = |name: &str| {
                let mut on = plan.nodes[0]
                    .bodies
                    .iter()
                    .filter(|b| scene.layer_name(b.layer) == name);
                let body = on.next().unwrap_or_else(|| panic!("{v}: none on {name}"));
                assert!(on.next().is_none(), "{v}: {name}");
                (body.color, body.hidden)
            };
            assert_eq!(of("Indexed"), (Some([0, 255, 0]), false), "{v}");
            let (color, off) = of("True");
            assert!(!off, "{v}");
            if v >= Version::R2004 {
                assert_eq!(color, Some([200, 100, 50]), "{v}");
            } else {
                // R2000 has no true colour of a layer: an index's.
                assert!(color.is_some(), "{v}");
            }
            assert_eq!(of("Off"), (Some([0, 0, 255]), true), "{v}");
            // The other layers are on.
            assert_eq!(scene.layers.values().filter(|l| l.off).count(), 1, "{v}");
        }
    }

    /// The versions mitcad#6300 names: each stores a layer's and an
    /// entity's state its own way.
    const STATE_VERSIONS: [Version; 4] = [
        Version::R2000,
        Version::R2004,
        Version::R2010,
        Version::R2018,
    ];
    const CYAN: Option<[u8; 3]> = Some([0, 255, 255]);
    const RED: Option<[u8; 3]> = Some([255, 0, 0]);
    const GREEN: Option<[u8; 3]> = Some([0, 255, 0]);
    const BLUE: Option<[u8; 3]> = Some([0, 0, 255]);

    /// The scene and the plan of the test case `hidden` in a version.
    fn hidden_case(v: Version) -> (Scene, Plan) {
        let drawing = testfile::test_case("hidden").unwrap();
        let scene = Scene::of(&crate::read(&testfile::write(&drawing, v)).unwrap());
        let plan = scene.plan();
        (scene, plan)
    }

    /// The bodies of a node by their entities' handles: colour and hidden.
    fn looks(scene: &Scene, node: &Node) -> Vec<(u64, Option<[u8; 3]>, bool)> {
        node.bodies
            .iter()
            .map(|b| {
                let handle = scene.blocks[&b.block].items[b.item].handle;
                (handle, b.color, b.hidden)
            })
            .collect()
    }

    /// The only node of a block.
    fn node_of(plan: &Plan, name: &str) -> usize {
        let mut found = (0..plan.nodes.len()).filter(|&i| plan.nodes[i].name == name);
        let node = found.next().unwrap_or_else(|| panic!("no {name}"));
        assert_eq!(found.next(), None, "{name}");
        node
    }

    /// The occurrences of a node in model space, by their places along x:
    /// hidden or not.
    fn placed_at(plan: &Plan, node: usize) -> Vec<(f64, bool)> {
        plan.nodes[0]
            .children
            .iter()
            .filter(|c| c.node == node)
            .map(|c| (c.at.t[0], c.hidden))
            .collect()
    }

    #[test]
    fn a_body_on_a_frozen_layer_and_an_invisible_one_are_hidden() {
        for v in STATE_VERSIONS {
            let (scene, plan) = hidden_case(v);
            let root = looks(&scene, &plan.nodes[0]);
            let of = |handle| {
                let mut on = root.iter().filter(|b| b.0 == handle);
                let body = on.next().unwrap_or_else(|| panic!("{v}: no {handle:X}"));
                assert!(on.next().is_none(), "{v}: {handle:X}");
                (body.1, body.2)
            };
            // The frozen layer's body; the invisible one's layer is on.
            assert_eq!(of(0x70), (GREEN, true), "{v}");
            assert_eq!(of(0x71), (RED, true), "{v}");
            // An invisible 3D face is not merged with the shown ones of its
            // layer and colour.
            assert_eq!(of(0x42), (BLUE, false), "{v}");
            assert_eq!(of(0x7d), (BLUE, true), "{v}");
            // Those of the drawing without the case are shown.
            assert_eq!(of(0x44), (RED, false), "{v}");
            assert_eq!(scene.layers.values().filter(|l| l.frozen).count(), 1, "{v}");
        }
    }

    #[test]
    fn an_insert_s_layer_and_visibility_hide_its_occurrence_not_the_body() {
        for v in STATE_VERSIONS {
            let (scene, plan) = hidden_case(v);
            // A block all on layer 0: its body in the shown insert's
            // layer's colour, the occurrences on the layer that is off, on
            // the frozen one and the invisible one hidden.
            let plate = node_of(&plan, "Plate");
            assert_eq!(
                looks(&scene, &plan.nodes[plate]),
                [(0x34, CYAN, false)],
                "{v}"
            );
            assert_eq!(
                placed_at(&plan, plate),
                [(20.0, false), (22.0, true), (24.0, true), (26.0, true)],
                "{v}"
            );
            // The same through a block that inserts it on layer 0.
            let cell = node_of(&plan, "Cell");
            assert_eq!(placed_at(&plan, cell), [(30.0, false), (34.0, true)], "{v}");
            let inside = &plan.nodes[cell].children;
            assert_eq!(inside.len(), 1, "{v}");
            assert!(inside[0].node == plate && !inside[0].hidden, "{v}");
        }
    }

    #[test]
    fn content_on_layers_of_its_own_shows_where_the_insert_s_layer_is_off() {
        for v in STATE_VERSIONS {
            let (scene, plan) = hidden_case(v);
            // Frame has a body on layer 0 and one on a layer of its own.
            // Shown and frozen inserts share a node, the frozen one's
            // occurrence hidden; the insert on the layer that is off hides
            // only the body on layer 0, in a node of its own.
            let frames: Vec<usize> = (0..plan.nodes.len())
                .filter(|&i| plan.nodes[i].name == "Frame")
                .collect();
            assert_eq!(frames.len(), 2, "{v}");
            assert_eq!(
                looks(&scene, &plan.nodes[frames[0]]),
                [(0x35, CYAN, false), (0x36, RED, false)],
                "{v}"
            );
            assert_eq!(
                placed_at(&plan, frames[0]),
                [(40.0, false), (48.0, true)],
                "{v}"
            );
            assert_eq!(
                looks(&scene, &plan.nodes[frames[1]]),
                [(0x35, BLUE, true), (0x36, RED, false)],
                "{v}"
            );
            assert_eq!(placed_at(&plan, frames[1]), [(44.0, false)], "{v}");
            // Scaled inserts are copied: on the layer that is off the same,
            // on the frozen one everything is hidden.
            let copies: Vec<_> = plan.nodes[0]
                .bodies
                .iter()
                .filter(|b| b.block == testfile::FRAME)
                .map(|b| (b.transform.t[0], b.item, b.color, b.hidden))
                .collect();
            assert_eq!(
                copies,
                [
                    (52.0, 0, BLUE, true),
                    (52.0, 1, RED, false),
                    (56.0, 0, GREEN, true),
                    (56.0, 1, RED, true),
                ],
                "{v}"
            );
        }
    }

    #[test]
    fn model_space_s_layer_0_is_a_layer_like_the_others() {
        let (mut scene, _) = hidden_case(Version::R2018);
        for layer in scene.layers.values_mut().filter(|l| l.name == LAYER_0) {
            layer.off = true;
        }
        let plan = scene.plan();
        // The 3D faces on it are hidden, the Plate on a layer that is on is
        // not, though its body is on layer 0.
        let root = looks(&scene, &plan.nodes[0]);
        assert!(root.contains(&(0x42, BLUE, true)), "{root:?}");
        let plate = node_of(&plan, "Plate");
        assert_eq!(placed_at(&plan, plate)[0], (20.0, false));
        assert!(!plan.nodes[plate].bodies[0].hidden);
        // Segment's inserts are on layer 0, its content is not: shown.
        let segment = node_of(&plan, "Segment");
        assert!(placed_at(&plan, segment).iter().all(|p| !p.1));
        assert!(!plan.nodes[segment].bodies[0].hidden);
    }

    #[test]
    fn the_solids_parse_and_convert_in_every_form() {
        for v in Version::ALL {
            let file = crate::read(&testfile::write(&testfile::test_drawing(), v)).unwrap();
            let scene = Scene::of(&file);
            let mut faces = Vec::new();
            let mut forms = Vec::new();
            for b in scene.blocks.values() {
                for item in &b.items {
                    if let ItemKind::Brep { form, bytes, .. } = &item.kind {
                        let asm = solid::parse(*form, bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
                        let options = mitcad_asm::convert::Options {
                            scale: scene.unit_mm,
                            ..Default::default()
                        };
                        let bodies = mitcad_asm::convert::convert_file(&asm, &options);
                        assert_eq!(bodies.len(), 1, "{v}");
                        assert!(bodies[0].issues.is_empty(), "{v}: {:?}", bodies[0].issues);
                        faces.push(bodies[0].body.faces.len());
                        forms.push(*form);
                    }
                }
            }
            faces.sort_unstable();
            assert_eq!(faces, [3, 6], "{v}");
            if v >= Version::R2013 {
                assert_eq!(forms, [Form::Stored, Form::Stored]);
            } else {
                assert!(
                    forms.contains(&Form::Text) && forms.contains(&Form::Binary),
                    "{v}"
                );
            }
        }
    }

    #[test]
    fn blocks_model_space_does_not_insert_are_named_in_the_warnings() {
        // Two copies of the Brace block: one inserted by paper space's own
        // insert, one by nothing (a public sample drawing's 3D content was
        // inserted only from its layouts, which the warning called
        // "inserted nowhere").
        let file =
            crate::read(&testfile::write(&testfile::test_drawing(), Version::R2018)).unwrap();
        let mut scene = Scene::of(&file);
        let brace = scene.blocks[&testfile::BRACE].clone();
        for (handle, name) in [(0x501, "Sheet"), (0x502, "Spare")] {
            scene.blocks.insert(
                handle,
                Block {
                    handle,
                    name: name.into(),
                    ..brace.clone()
                },
            );
        }
        scene.paper_inserts.insert(0x501);
        let warnings = scene.plan().warnings;
        assert!(
            warnings.contains(&"the block Sheet (1 bodies or meshes) is inserted only in paper space (a layout): not imported".to_owned()),
            "{warnings:?}"
        );
        assert!(
            warnings.contains(
                &"the block Spare (1 bodies or meshes) is inserted nowhere: not imported"
                    .to_owned()
            ),
            "{warnings:?}"
        );
    }

    /// The bodies and occurrences a plan places in the world: each node's
    /// contents once per occurrence of it.
    fn world_instances(plan: &Plan, node: usize) -> u64 {
        let n = &plan.nodes[node];
        n.bodies.len() as u64
            + n.children
                .iter()
                .map(|c| 1 + world_instances(plan, c.node))
                .sum::<u64>()
    }

    /// The test drawing's scene, each insert of `block` in `owner` made an
    /// array of `columns` × `rows` cells.
    fn with_arrays(scene: &mut Scene, owner: u64, block: u64, columns: i16, rows: i16) {
        for item in &mut scene.blocks.get_mut(&owner).unwrap().items {
            if let ItemKind::Insert { insert, .. } = &mut item.kind
                && insert.block == block
            {
                insert.columns = columns;
                insert.rows = rows;
            }
        }
    }

    #[test]
    fn the_budget_counts_each_occurrence_s_contents() {
        let file =
            crate::read(&testfile::write(&testfile::test_drawing(), Version::R2018)).unwrap();
        let scene = Scene::of(&file);
        // Root: 4 bodies; Segment twice (each its chord and two braces);
        // Brace six times in the array: 4 + 2 × (1 + 5) + 6 × (1 + 1).
        let plan = scene.plan();
        assert_eq!(world_instances(&plan, 0), 28);
        assert_eq!(scene.plan_within(28), plan);
        let short = scene.plan_within(27);
        assert!(
            short
                .warnings
                .iter()
                .any(|w| w.contains("more than 27 bodies and occurrences")),
            "{:?}",
            short.warnings
        );
        assert!(world_instances(&short, 0) <= 27);
    }

    #[test]
    fn an_insert_of_10000_by_10000_cells_plans_within_the_budget() {
        // Each cell's transform was made up front and planned (mitcad#931):
        // 10^8 placements.
        let file =
            crate::read(&testfile::write(&testfile::test_drawing(), Version::R2018)).unwrap();
        let mut scene = Scene::of(&file);
        let model = scene.model_space;
        with_arrays(&mut scene, model, testfile::BRACE, 10_000, 10_000);
        let plan = scene.plan();
        let entries: usize = plan
            .nodes
            .iter()
            .map(|n| n.bodies.len() + n.children.len())
            .sum();
        assert!(entries as u64 <= PLAN_BUDGET, "{entries}");
        assert!(world_instances(&plan, 0) <= PLAN_BUDGET);
        assert!(
            plan.warnings
                .iter()
                .any(|w| w.contains("bodies and occurrences")),
            "{:?}",
            plan.warnings
        );
    }

    #[test]
    fn nested_arrays_multiply_within_the_budget() {
        // Segment's braces in arrays of 100 × 100 and the Segments too: the
        // contents multiply (2 × 10^4 × 2 × 10^4 braces); the plan's own
        // entries stay few, its placements in the world within the budget.
        let file =
            crate::read(&testfile::write(&testfile::test_drawing(), Version::R2018)).unwrap();
        let mut scene = Scene::of(&file);
        let model = scene.model_space;
        with_arrays(&mut scene, testfile::SEGMENT, testfile::BRACE, 100, 100);
        with_arrays(&mut scene, model, testfile::SEGMENT, 100, 100);
        let plan = scene.plan_within(100_000);
        assert!(world_instances(&plan, 0) <= 100_000);
        assert!(
            plan.warnings
                .iter()
                .any(|w| w.contains("more than 100000 bodies and occurrences")),
            "{:?}",
            plan.warnings
        );
        // Scaled arrays are copied in place, cell by cell: bounded too.
        let mut scene = Scene::of(&file);
        for item in &mut scene.blocks.get_mut(&model).unwrap().items {
            if let ItemKind::Insert { insert, .. } = &mut item.kind {
                insert.scale = [2.0; 3];
                insert.columns = 1000;
                insert.rows = 1000;
            }
        }
        let plan = scene.plan_within(50_000);
        assert!(world_instances(&plan, 0) <= 50_000);
        assert!(plan.nodes[0].bodies.len() <= 50_000);
        assert!(!plan.warnings.is_empty());
    }

    #[test]
    fn object_coordinate_systems() {
        let t = ocs([0.0, 0.0, -1.0]);
        let x = t.apply([1.0, 0.0, 0.0]);
        assert!((x[0] + 1.0).abs() < 1e-12, "{x:?}");
        assert!(t.is_rigid());
        let t = ocs([1.0, 0.0, 0.0]);
        assert_eq!(t.apply([0.0, 0.0, 1.0]), [1.0, 0.0, 0.0]);
        assert!(t.is_rigid());
    }
}
