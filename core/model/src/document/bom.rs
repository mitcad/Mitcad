// SPDX-License-Identifier: MIT
//! Read-only bill-of-materials rows and their geometry/material comparison.
//!
//! The component/library list remains available separately: a BOM represents
//! a component part once, and lists unstructured bodies once. Explicit
//! feature-created, linked and library components, and components with a
//! part number of their own, retain their part identity.

use std::collections::BTreeMap;

use super::component_reuse::same_bom_identity;
use super::{Document, MaterialSource, PartsListRow, same_modification};
use crate::ids::{BodyUid, ComponentUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::properties::PropertyOwner;
use crate::transform::Transform;

/// A part's measured geometry in its component's coordinates. Placements,
/// names and topological feature ids deliberately do not enter the key.
#[derive(Debug, Clone, PartialEq)]
pub struct PartSignature {
    pub volume: f64,
    pub dimensions: [f64; 3],
    pub faces: usize,
    pub materials: Vec<String>,
}

impl PartSignature {
    /// Absolute tolerance, without rounding into bins (nearby values on
    /// opposite sides of a rounding boundary must still match).
    pub fn matches(&self, other: &Self) -> bool {
        const TOLERANCE: f64 = 1e-6;
        self.faces == other.faces
            && self.materials.iter().all(|id| other.materials.contains(id))
            && other.materials.iter().all(|id| self.materials.contains(id))
            && (self.volume - other.volume).abs() <= TOLERANCE
            && self
                .dimensions
                .iter()
                .zip(other.dimensions)
                .all(|(a, b)| (a - b).abs() <= TOLERANCE)
    }
}

/// A BOM row before or after grouping. `names` retains every source row
/// for tooltips; the first member supplies descriptive fields.
#[derive(Debug, Clone)]
pub struct BomRow {
    pub part: PartsListRow,
    pub body: Option<BodyUid>,
    pub names: Vec<String>,
    /// Effective physical material ids, independent of geometry probes.
    pub materials: Vec<String>,
    /// Measured only when grouping is requested; None when unsupported.
    pub signature: Option<PartSignature>,
    /// Whose properties the row shows (mitcad#3538): its component's, or
    /// the body's for a body listed on its own; several when rows of
    /// different owners were combined (Group identical parts, components
    /// with options in the same values), each once.
    pub owners: Vec<PropertyOwner>,
    /// The parts the row stands for, each with how many of the row's
    /// quantity are it (mitcad#6166): one, or more when rows were combined.
    /// What an order list counts, as combined parts may be different
    /// articles.
    pub needs: Vec<BomNeed>,
}

/// How many of one part a Bill of Materials' row stands for, in the whole
/// design (mitcad#6166).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BomNeed {
    pub component: ComponentUid,
    /// A body listed on its own; None for the component as one part.
    pub body: Option<BodyUid>,
    pub quantity: usize,
}

impl BomRow {
    /// The one owner whose properties the row's cells set (mitcad#3538);
    /// None for a row that combines several owners.
    pub fn owner(&self) -> Option<PropertyOwner> {
        match self.owners.as_slice() {
            [owner] => Some(*owner),
            _ => None,
        }
    }

    /// Takes `other`'s owners in (combined rows).
    fn add_owners(&mut self, other: &[PropertyOwner]) {
        for owner in other {
            if !self.owners.contains(owner) {
                self.owners.push(*owner);
            }
        }
    }
}

/// A component's identity in the bill of materials when it has options
/// (`Document::bom_identity`).
type ConfiguredIdentity = (
    crate::build::SourceId,
    BTreeMap<String, crate::part_options::PartValue>,
);

impl<K: Kernel> Document<K> {
    /// The rows of components with options counted by their source and
    /// values and by their designation (mitcad#2691): two components of one
    /// source in the same values (variants that differ only in values kept
    /// per occurrence among them) are one row, the first's, with the
    /// others' quantities and names, when their materials are the same too.
    /// The rows of equal library parts (`same`, [`Document::counted_as`])
    /// are one too, and so are those of what they hold, body by body where
    /// its bodies are listed alone (mitcad#7319).
    fn merge_configured_rows(
        &self,
        rows: Vec<BomRow>,
        same: &BTreeMap<ComponentUid, ComponentUid>,
    ) -> Vec<BomRow> {
        let mut identities: BTreeMap<ComponentUid, Option<ConfiguredIdentity>> = BTreeMap::new();
        let mut merged: Vec<(Option<ConfiguredIdentity>, BomRow)> = Vec::with_capacity(rows.len());
        for row in rows {
            let component = row.part.component;
            // (`same` compares the library parts.)
            let configured =
                row.body.is_none() && !component.is_root() && row.part.library.is_none();
            let identity = if configured {
                identities
                    .entry(component)
                    .or_insert_with(|| self.bom_identity(component))
                    .clone()
            } else {
                None
            };
            let found = identity.as_ref().and_then(|identity| {
                merged.iter().position(|(other, kept)| {
                    other
                        .as_ref()
                        .is_some_and(|other| same_bom_identity(other, identity))
                        && kept.part.designation == row.part.designation
                        && kept.materials == row.materials
                })
            });
            let counted = |component| same.get(&component).copied().unwrap_or(component);
            let found = found.or_else(|| {
                merged.iter().position(|(_, kept)| {
                    kept.part.component != component
                        && counted(kept.part.component) == counted(component)
                        && match (kept.body, row.body) {
                            (None, None) => true,
                            (Some(_), Some(_)) => {
                                kept.part.designation == row.part.designation
                                    && kept.part.part_number == row.part.part_number
                                    && kept.part.supplier == row.part.supplier
                                    && kept.needs.iter().all(|n| n.component != component)
                            }
                            _ => false,
                        }
                        && kept.materials == row.materials
                })
            });
            match found {
                Some(at) => {
                    let kept = &mut merged[at].1;
                    kept.part.quantity += row.part.quantity;
                    kept.add_owners(&row.owners);
                    kept.needs.extend(row.needs);
                    kept.names.extend(row.names);
                }
                None => merged.push((identity, row)),
            }
        }
        merged.into_iter().map(|(_, row)| row).collect()
    }

    /// Unknown/unsupported geometry is never considered equal to another
    /// unknown part. Measurements come from the kernel, not display meshes.
    pub fn part_signature(&self, bodies: &[BodyUid]) -> Option<PartSignature> {
        if bodies.is_empty() {
            return None;
        }
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        let mut volume = 0.0;
        let mut faces = 0;
        let mut materials = Vec::new();
        for body in bodies {
            let shape = self.body_shape(*body)?;
            let bounds = self.kernel().bounding_box(shape).ok()??;
            let mass = self.kernel().mass_properties(shape).ok()?;
            if !mass.volume.is_finite()
                || !bounds.min.iter().chain(&bounds.max).all(|x| x.is_finite())
            {
                return None;
            }
            volume += mass.volume.abs();
            faces += self.kernel().face_count(shape).ok()?;
            for axis in 0..3 {
                min[axis] = min[axis].min(bounds.min[axis]);
                max[axis] = max[axis].max(bounds.max[axis]);
            }
            // A body without a material lists none (mitcad#1817), never steel.
            if let Some(material) = self.body_material_named(*body, None) {
                materials.push(material.id.clone());
            }
        }
        if !volume.is_finite() {
            return None;
        }
        materials.sort();
        materials.dedup();
        Some(PartSignature {
            volume,
            dimensions: std::array::from_fn(|i| max[i] - min[i]),
            faces,
            materials,
        })
    }

    /// A drawing's first-level assembly row includes its descendants, in
    /// the assembly's own frame. Material paths remain in the drawing's
    /// context; a placement's world translation does not enter the key.
    pub fn component_part_signature(
        &self,
        component: ComponentUid,
        context: ComponentUid,
        path: &[OccurrenceUid],
    ) -> Option<PartSignature> {
        let mut open = vec![(
            component,
            Transform::IDENTITY,
            path.to_vec(),
            vec![component],
        )];
        let live = self.live_assembly();
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        let mut volume = 0.0;
        let mut faces = 0;
        let mut materials = Vec::new();
        while let Some((component, transform, path, ancestors)) = open.pop() {
            for body in self.physical_component_bodies(component) {
                let original = self.body_shape(body)?;
                let moved;
                let shape = if transform == Transform::IDENTITY {
                    original
                } else {
                    moved = self
                        .kernel()
                        .transform_shape(original, &transform, None)
                        .ok()?;
                    &moved
                };
                let bounds = self.kernel().bounding_box(shape).ok()??;
                let mass = self.kernel().mass_properties(shape).ok()?;
                if !mass.volume.is_finite()
                    || !bounds.min.iter().chain(&bounds.max).all(|x| x.is_finite())
                {
                    return None;
                }
                volume += mass.volume.abs();
                faces += self.kernel().face_count(shape).ok()?;
                for axis in 0..3 {
                    min[axis] = min[axis].min(bounds.min[axis]);
                    max[axis] = max[axis].max(bounds.max[axis]);
                }
                materials.push(self.body_material_under(body, context, &path).0.id.clone());
            }
            for occurrence in live.children(component) {
                if ancestors.contains(&occurrence.component) || ancestors.len() >= 64 {
                    return None;
                }
                let mut child_path = path.clone();
                child_path.push(occurrence.uid);
                // Not a placement a Remove Component step ended (mitcad#8216).
                if live.ended().ends(&child_path) {
                    continue;
                }
                let mut child_ancestors = ancestors.clone();
                child_ancestors.push(occurrence.component);
                let placement = self
                    .placement(occurrence.uid)
                    .unwrap_or(occurrence.transform);
                open.push((
                    occurrence.component,
                    transform.after(&placement),
                    child_path,
                    child_ancestors,
                ));
            }
        }
        if materials.is_empty() || !volume.is_finite() {
            return None;
        }
        materials.sort();
        materials.dedup();
        Some(PartSignature {
            volume,
            dimensions: std::array::from_fn(|i| max[i] - min[i]),
            faces,
            materials,
        })
    }

    /// Physical materials of a component and its descendants, with the
    /// same drawing-relative paths as `component_part_signature`, but no
    /// geometry query (also usable in an ungrouped report).
    pub fn component_part_materials(
        &self,
        component: ComponentUid,
        context: ComponentUid,
        path: &[OccurrenceUid],
    ) -> Option<Vec<String>> {
        let bodies = self.body_materials_in(component, context, path)?;
        let mut materials: Vec<String> = bodies.into_iter().map(|(id, _)| id).collect();
        materials.dedup();
        Some(materials)
    }

    /// The material of each body of a component and its descendants, sorted,
    /// with whether anything names it (else it only stands for a density).
    pub(super) fn body_materials_in(
        &self,
        component: ComponentUid,
        context: ComponentUid,
        path: &[OccurrenceUid],
    ) -> Option<Vec<(String, bool)>> {
        let live = self.live_assembly();
        let mut open = vec![(component, path.to_vec(), vec![component])];
        let mut materials = Vec::new();
        while let Some((component, path, ancestors)) = open.pop() {
            materials.extend(
                self.physical_component_bodies(component)
                    .into_iter()
                    .map(|body| {
                        let (material, source) = self.body_material_under(body, context, &path);
                        (material.id.clone(), source != MaterialSource::Default)
                    }),
            );
            for occurrence in live.children(component) {
                if ancestors.contains(&occurrence.component) || ancestors.len() >= 64 {
                    return None;
                }
                let mut child_path = path.clone();
                child_path.push(occurrence.uid);
                // Not a placement a Remove Component step ended (mitcad#8216).
                if live.ended().ends(&child_path) {
                    continue;
                }
                let mut child_ancestors = ancestors.clone();
                child_ancestors.push(occurrence.component);
                open.push((occurrence.component, child_path, child_ancestors));
            }
        }
        materials.sort();
        Some(materials)
    }

    /// A report only: no saved state, occurrence, undo item or body changes.
    /// An unstructured multi-body component is replaced by its bodies, not
    /// counted again. Explicit component parts keep their catalogue identity:
    /// made by a feature, linked, from a library, or with a part number of
    /// their own (mitcad#1663: a bearing of nine bodies brought in from the
    /// web is one part, not nine).
    pub fn bom_rows(&self, group_identical: bool) -> Vec<BomRow> {
        let mut rows = Vec::new();
        let instances = self.instances();
        let mut by_body = std::collections::BTreeMap::new();
        // A machined occurrence (mitcad#2131) is still the part it machines:
        // its pieces count as the body they stand for, once per occurrence.
        let machined = &self.result.machined;
        for instance in &instances {
            let body = machined.replaced_by(instance.body).unwrap_or(instance.body);
            let placed = by_body.entry(body).or_insert_with(Vec::new);
            if !placed
                .iter()
                .any(|i: &&super::InstanceView| i.path == instance.path)
            {
                placed.push(instance);
            }
        }
        let mut parts = self.parts_list();
        let same = self.counted_as(&parts);
        parts.push(PartsListRow {
            component: ComponentUid::ROOT,
            name: String::new(),
            designation: String::new(),
            quantity: 1,
            linked: false,
            library: None,
            supplier: String::new(),
            part_number: String::new(),
            supplier_url: String::new(),
            supplier_parts: Vec::new(),
            modified: None,
        });
        for part in parts {
            // Without the wings that are only references (mitcad#7196).
            let bodies = self.physical_component_bodies(part.component);
            if bodies.is_empty() {
                if !self.component_bodies(part.component).is_empty() {
                    continue;
                }
                // A Drawing Only design's container is no part to make or
                // buy (mitcad#5815): only its purchased items are listed.
                if !part.component.is_root() && !self.is_drawing_container(part.component) {
                    rows.push(BomRow {
                        names: vec![part.name.clone()],
                        owners: vec![PropertyOwner::Component(part.component)],
                        part,
                        body: None,
                        materials: Vec::new(),
                        signature: None,
                        needs: Vec::new(),
                    });
                }
                continue;
            }
            let separate = self.lists_bodies_alone(&part, bodies.len());
            let sets = if separate {
                bodies.iter().map(|body| vec![*body]).collect::<Vec<_>>()
            } else {
                vec![bodies]
            };
            for own_bodies in sets {
                let body = own_bodies[0];
                let mut own = part.clone();
                if separate {
                    own.name = self.body_name(body);
                    own.designation = own.name.clone();
                    // A Flex item is designated by its item: its type's name
                    // (mitcad#1713).
                    if let Some(flex) = self.flex_length(body.feature) {
                        own.designation = flex.item;
                    }
                    // A body listed on its own has its own Part number and
                    // Supplier (mitcad#3538): its Property Sets' values; its
                    // component's Supplier while it has none.
                    let owner = PropertyOwner::Body(body);
                    own.part_number = self
                        .owner_stored_text(owner, super::properties::PART_NUMBER_KEY)
                        .unwrap_or_default();
                    if let Some(supplier) = self.owner_stored_text(owner, "Supplier") {
                        own.supplier = supplier;
                    }
                }
                let owner = if separate {
                    PropertyOwner::Body(body)
                } else {
                    PropertyOwner::Component(part.component)
                };
                own.quantity = 0;
                let mut by_material: Vec<(Vec<String>, BomRow)> = Vec::new();
                let measured = if group_identical {
                    // One that counts as another part (its threads modeled,
                    // mitcad#6716) as that one.
                    match same.get(&part.component) {
                        Some(other) if !separate => {
                            self.part_signature(&self.physical_component_bodies(*other))
                        }
                        _ => self.part_signature(&own_bodies),
                    }
                } else {
                    None
                };
                for instance in by_body.get(&body).into_iter().flatten() {
                    let mut material: Vec<String> = own_bodies
                        .iter()
                        .filter_map(|body| self.body_material_named(*body, Some(&instance.path)))
                        .map(|material| material.id.clone())
                        .collect();
                    material.sort();
                    material.dedup();
                    let name = if separate && !part.component.is_root() {
                        format!("{} / {}", part.name, own.name)
                    } else {
                        own.name.clone()
                    };
                    // The same component can inherit different materials through
                    // different assembly paths. Those placements stay separate.
                    if let Some((_, row)) = by_material.iter_mut().find(|(id, _)| *id == material) {
                        row.part.quantity += 1;
                    } else {
                        let mut signature = measured.clone();
                        if let Some(signature) = &mut signature {
                            signature.materials = material.clone();
                        }
                        let mut one = own.clone();
                        one.quantity = 1;
                        by_material.push((
                            material.clone(),
                            BomRow {
                                part: one,
                                body: separate.then_some(body),
                                names: vec![name],
                                materials: material,
                                signature,
                                owners: vec![owner],
                                needs: Vec::new(),
                            },
                        ));
                    }
                }
                // Unplaced definitions are still useful in a BOM, with quantity 0.
                if by_material.is_empty() {
                    by_material.push((
                        Vec::new(),
                        BomRow {
                            names: vec![own.name.clone()],
                            part: own,
                            body: separate.then_some(body),
                            materials: {
                                let mut materials: Vec<String> = own_bodies
                                    .iter()
                                    .filter_map(|body| self.body_material_named(*body, None))
                                    .map(|material| material.id.clone())
                                    .collect();
                                materials.sort();
                                materials.dedup();
                                materials
                            },
                            signature: measured,
                            owners: vec![owner],
                            needs: Vec::new(),
                        },
                    ));
                }
                rows.extend(by_material.into_iter().map(|(_, row)| row));
            }
        }
        // Each row's own part, before rows are combined (mitcad#6166).
        for row in &mut rows {
            row.needs = vec![BomNeed {
                component: row.part.component,
                body: row.body,
                quantity: row.part.quantity,
            }];
        }
        let rows = self.merge_configured_rows(rows, &same);
        if !group_identical {
            return rows;
        }
        let mut grouped: Vec<BomRow> = Vec::new();
        for row in rows {
            let found = row.signature.as_ref().and_then(|key| {
                grouped.iter_mut().find(|g| {
                    g.signature.as_ref().is_some_and(|k| k.matches(key))
                        && same_modification(g.part.modified.as_ref(), row.part.modified.as_ref())
                })
            });
            if let Some(group) = found {
                group.part.quantity += row.part.quantity;
                group.add_owners(&row.owners);
                group.needs.extend(row.needs);
                group.names.extend(row.names);
            } else {
                grouped.push(row);
            }
        }
        grouped
    }

    /// Whether a component's bodies are each a BOM row of their own: the
    /// root's, and those of a component of several bodies that is no
    /// part of its own. A part number (Identity › Part number, or a library
    /// or BUILD part's) names one thing to buy or make, whatever its
    /// bodies, as do a component made by a feature, a linked one and a
    /// library part.
    fn lists_bodies_alone(&self, part: &PartsListRow, bodies: usize) -> bool {
        if part.component.is_root() {
            return true;
        }
        let numbered = !part.part_number.trim().is_empty();
        let atomic = numbered
            || self
                .assembly()
                .component(part.component)
                .is_some_and(|c| c.created_by.is_some() || c.link.is_some() || c.library.is_some());
        bodies > 1 && !atomic
    }

    /// Whether a body is a BOM row of its own (mitcad#3538): a body of the
    /// root, or of a component of several bodies that is no part of its
    /// own ([`Document::bom_rows`]). Its Property Sets then list its own
    /// Part number, which its row and a drawing's parts list read.
    pub fn body_listed_alone(&self, body: BodyUid) -> bool {
        let Some(component) = self.result.owners.get(&body).copied() else {
            return false;
        };
        if component.is_root() {
            return true;
        }
        let bodies = self.physical_component_bodies(component).len();
        if bodies < 2 {
            return false;
        }
        let part_number = self
            .stored_text(component, super::properties::PART_NUMBER_KEY)
            .or_else(|| self.library_part_number(component))
            .unwrap_or_default();
        let part = PartsListRow {
            component,
            name: String::new(),
            designation: String::new(),
            quantity: 0,
            linked: false,
            library: None,
            supplier: String::new(),
            part_number,
            supplier_url: String::new(),
            supplier_parts: Vec::new(),
            modified: None,
        };
        self.lists_bodies_alone(&part, bodies)
    }
}
