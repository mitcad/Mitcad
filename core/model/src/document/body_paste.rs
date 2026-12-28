// SPDX-License-Identifier: MIT
//! Copy and Paste of bodies between designs (mitcad#4094; `reference/solid-features.md`,
//! "copy_bodies" and "paste_bodies").
//!
//! [`Document::copy_bodies`] takes the chosen bodies (each where it is
//! shown: the root's, or one placement of a component's) and the visible
//! bodies of the chosen occurrences, each placed as it is now in the
//! design's coordinates, with its name and with what the design gives it:
//! its material and appearance (its own, else what its components give it,
//! as a linked design's body takes them, `linked_looks.rs`) and the
//! appearances painted on its faces, and its print appearance
//! (mitcad#6169). The design does not change. The
//! result ([`CopiedBodies`]) holds the shapes' data, so that it can be kept
//! on a clipboard and pasted into any design, also after the design copied
//! from has changed or closed.
//!
//! [`Document::paste_bodies`] adds them to the active component as one base
//! feature with a body of each (no link and no history), at the timeline
//! marker, in one undo step: each keeps its placement relative to the
//! others (the copied design's coordinates are the active component's), its
//! name, and its material and appearances, brought into the design as a
//! linked design's are (the same definition is reused, another one gets a
//! free id and name). The design copied from is never read again.
//!
//! A wing that a Wing Structure stands in the place of is only a reference
//! ([`Document::is_reference_body`]). Pasted with a body of that structure it
//! is one here too, so that the same volume does not count twice; pasted
//! without one it is a body as any other (mitcad#7391).

use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use super::copy::CopySource;
use super::linked_looks::{SourceLook, add_face_looks, linked_face, source_look};
use super::print_appearance::{PrintAppearance, add_print_appearance};
use super::{Document, ModelError, invalid};
use crate::appearance::Appearance;
use crate::assembly::Instance;
use crate::exchange::BodyKind;
use crate::features::{BaseBody, BaseDef, Brep, FeatureDef, ValueInput, is_false};
use crate::ids::{BodyUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::material::Material;
use crate::topo::{FaceName, RoleKey};

/// A body copied from a design ([`Document::copy_bodies`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CopiedBody {
    /// Its name in the design copied from.
    #[serde(default)]
    pub name: String,
    /// Its shape, placed in the coordinates of the design copied from.
    pub brep: Brep,
    /// A mesh body (triangles without surfaces).
    #[serde(default, skip_serializing_if = "is_false")]
    pub mesh: bool,
    /// The material the design gives it, and that material's default
    /// appearance there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<Material>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material_appearance: Option<Appearance>,
    /// Its own appearance there, or the one of the component whose default
    /// material it takes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appearance: Option<Appearance>,
    /// The appearances painted on its faces, by the face's place among the
    /// body's faces (in the order the kernel reads them from `brep`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub face_appearances: BTreeMap<u32, Appearance>,
    /// Its print appearance (mitcad#6169), a face named by its place among
    /// the body's faces (`F0:import(<place>)`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub print_appearance: Option<PrintAppearance>,
    /// The outer shape of a wing whose structure was copied with it: only a
    /// reference there, and here when it is pasted with that structure
    /// (mitcad#7391).
    #[serde(default, skip_serializing_if = "is_false")]
    pub reference: bool,
    /// The number, in this copy, of the wing and structure it belongs to;
    /// None for a body of neither, and where only one of them was copied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wing: Option<u32>,
}

/// What Copy took of a design ([`Document::copy_bodies`]): the bodies, in
/// the order they were chosen, and the design's name.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CopiedBodies {
    /// The name of the design copied from: the pasted feature's source, a
    /// label only.
    #[serde(default)]
    pub source: String,
    pub bodies: Vec<CopiedBody>,
}

/// What [`Document::paste_bodies`] made.
#[derive(Debug, Clone, PartialEq)]
pub struct PastedBodies {
    /// The base feature holding the bodies.
    pub feature: FeatureUid,
    pub name: String,
    /// Its bodies, one per copied body, in their order.
    pub bodies: Vec<BodyUid>,
}

/// Per body with the mark (its wing, whether it is that wing), the wing when
/// both the wing and a body of its structure are among them.
fn complete<T: Ord + Clone>(marks: &[Option<(T, bool)>]) -> Vec<Option<T>> {
    let of = |reference: bool| -> BTreeSet<_> {
        marks
            .iter()
            .flatten()
            .filter(|(_, is)| *is == reference)
            .map(|(wing, _)| wing)
            .collect()
    };
    let (wings, structures) = (of(true), of(false));
    marks
        .iter()
        .map(|mark| {
            let (wing, _) = mark.as_ref()?;
            (wings.contains(wing) && structures.contains(wing)).then(|| wing.clone())
        })
        .collect()
}

impl<K: Kernel> Document<K> {
    /// Copy (mitcad#4094): the bodies `bodies` (each a body with the path
    /// of the occurrences it is shown through, empty for the root's) and
    /// the visible bodies of the occurrences at `occurrences` (paths from
    /// the root), each once, as they are placed now. Nothing changes.
    /// Refused when nothing is chosen, for a body or occurrence the design
    /// does not have at the timeline marker, and when what is chosen shows
    /// no body.
    pub fn copy_bodies(
        &self,
        bodies: &[(BodyUid, Vec<OccurrenceUid>)],
        occurrences: &[Vec<OccurrenceUid>],
    ) -> Result<CopiedBodies, ModelError> {
        if bodies.is_empty() && occurrences.is_empty() {
            return Err(invalid("choose the bodies or components to copy"));
        }
        let a = &self.state.assembly;
        for path in occurrences {
            let mut parent = crate::ids::ComponentUid::ROOT;
            for o in path {
                match a.occurrence(*o) {
                    Some(found) if found.parent == parent => parent = found.component,
                    _ => {
                        return Err(invalid("a component to copy is not in the design any more"));
                    }
                }
            }
        }
        let instances = self.instances();
        let mut chosen = Vec::new();
        let mut seen = BTreeSet::new();
        for (body, path) in bodies {
            let found = instances
                .iter()
                .find(|i| i.body == *body && i.path == *path)
                .ok_or_else(|| {
                    invalid("a body to copy is not in the design at the timeline marker")
                })?;
            if seen.insert((found.path.clone(), found.body)) {
                chosen.push(found);
            }
        }
        for path in occurrences {
            for found in instances
                .iter()
                .filter(|i| i.visible && i.path.starts_with(path))
            {
                if seen.insert((found.path.clone(), found.body)) {
                    chosen.push(found);
                }
            }
        }
        let kernel = self.kernel();
        let made = super::made_from::made_from_map(&self.result);
        // With the materials the Wing Structures give (mitcad#7196).
        let with_materials = super::wing_structures::with_materials(&self.state, &self.result);
        let source: &super::DocState = &with_materials;
        let directory = self.source_directory();
        let origin = CopySource::Document(directory.as_deref());
        let mut copied = Vec::with_capacity(chosen.len());
        // Per copied body, what it is to a wing's structure (mitcad#7391).
        let mut marks = Vec::with_capacity(chosen.len());
        for view in chosen {
            let Some(shape) = self.body_shape(view.body) else {
                continue;
            };
            let kind = kernel
                .body_kind(shape)
                .map_err(|e| invalid(format!("a body could not be read: {e}")))?;
            if kind == BodyKind::Empty {
                continue;
            }
            let instance = Instance {
                path: view.path.clone(),
                component: view.component,
                body: view.body,
                transform: view.transform,
                visible: view.visible,
            };
            let mut look = source_look(source, &made, &instance, &origin);
            add_face_looks(kernel, &self.state, view.body, shape, &origin, &mut look);
            // Its print appearance (mitcad#6169), the faces by their place.
            add_print_appearance(
                kernel,
                &self.state,
                &self.result,
                &super::made_from::made_chain_in(&made, view.body),
                shape,
                &mut look,
            );
            let placed = if view.transform.is_identity() {
                shape.clone()
            } else {
                kernel
                    .transform_shape(shape, &view.transform, None)
                    .map_err(|e| invalid(format!("a body could not be placed: {e}")))?
            };
            let data = kernel
                .brep_data(&placed)
                .map_err(|e| invalid(format!("a body could not be copied: {e}")))?;
            marks.push(
                super::wing_structures::wing_mark(&self.state, &self.result, view.body, &view.path)
                    .map(|mark| (mark.wing, mark.reference)),
            );
            copied.push(CopiedBody {
                name: view.name.clone(),
                brep: Brep::new(data),
                mesh: kind == BodyKind::Mesh,
                material: look.material,
                material_appearance: look.material_look,
                appearance: look.appearance,
                face_appearances: look.face_looks,
                print_appearance: look
                    .print_appearance
                    .map(|print| print.named(|face| Some(linked_face(FeatureUid(0), face)))),
                reference: false,
                wing: None,
            });
        }
        let wings = complete(&marks);
        let mut numbers = BTreeMap::new();
        let mut last = 0u32;
        for ((body, wing), mark) in copied.iter_mut().zip(wings).zip(&marks) {
            if let Some(wing) = wing {
                let number = numbers.entry(wing).or_insert_with(|| {
                    last += 1;
                    last
                });
                body.wing = Some(*number);
                body.reference = mark.as_ref().is_some_and(|(_, reference)| *reference);
            }
        }
        if copied.is_empty() {
            return Err(invalid(
                "what is chosen shows no bodies to copy: show the bodies to copy first",
            ));
        }
        Ok(CopiedBodies {
            source: a.root_name.trim().to_owned(),
            bodies: copied,
        })
    }

    /// Paste (mitcad#4094): `copied` as the bodies of one new base feature
    /// in the active component, at the timeline marker, in one undo step
    /// (see the module). Refused when nothing was copied, when the active
    /// component cannot be changed (a linked one, the assembly around a
    /// design edited in place), and when a copied body has no shape data
    /// or its data cannot be read.
    pub fn paste_bodies(&mut self, copied: &CopiedBodies) -> Result<PastedBodies, ModelError> {
        if copied.bodies.is_empty() {
            return Err(invalid(
                "nothing was copied to paste: copy bodies or components first",
            ));
        }
        let component = self.state.assembly.active;
        self.state.editable(component)?;
        // Each body read as the base feature will read it, which also
        // counts its faces: the base feature numbers them body after body.
        let mut faces = Vec::with_capacity(copied.bodies.len());
        for body in &copied.bodies {
            let Some(data) = body.brep.data() else {
                return Err(invalid(
                    "a copied body has no shape data: copy the bodies again",
                ));
            };
            let (_, count) = self
                .kernel()
                .import_brep(FeatureUid(0), data, 0)
                .map_err(|_| invalid("a copied body could not be read: copy the bodies again"))?;
            faces.push(count);
        }
        let label = match copied.bodies.as_slice() {
            [one] if !one.name.trim().is_empty() => format!("Paste {}", one.name.trim()),
            [_] => "Paste Body".to_owned(),
            many => format!("Paste {} Bodies", many.len()),
        };
        // The bodies keep their names, `Screw (2)` when the design has a
        // body of that name already: no body here changes its name.
        let mut taken: BTreeSet<String> = super::display_names(&self.state, &self.result)
            .into_values()
            .collect();
        // A wing is only a reference beside a body of its structure, also
        // where not all that was copied is given (mitcad#7391).
        let marks: Vec<Option<(u32, bool)>> = copied
            .bodies
            .iter()
            .map(|body| Some((body.wing?, body.reference)))
            .collect();
        let wings = complete(&marks);
        self.apply(|state| {
            let bodies: Vec<BaseBody> = copied
                .bodies
                .iter()
                .zip(&wings)
                .map(|(b, wing)| BaseBody {
                    name: Some(b.name.trim().to_owned()).filter(|n| !n.is_empty()),
                    color: None,
                    mesh: b.mesh,
                    brep: b.brep.clone(),
                    number: None,
                    first_face: None,
                    cage: None,
                    material: None,
                    appearance: None,
                    face_appearances: BTreeMap::new(),
                    source: None,
                    reference: b.reference && wing.is_some(),
                    wing: wing.map(|wing| wing.to_string()),
                })
                .collect();
            let source = Some(copied.source.trim().to_owned()).filter(|s| !s.is_empty());
            let def = FeatureDef::<ValueInput>::Base(BaseDef {
                source,
                ..BaseDef::new(bodies)
            });
            let added = state.add_feature_in(&def, None, component)?;
            let mut uids = Vec::with_capacity(copied.bodies.len());
            let mut next_face = 0u32;
            for ((body, count), index) in copied.bodies.iter().zip(&faces).zip(0u32..) {
                let uid = BodyUid::new(added.uid, index);
                uids.push(uid);
                if !body.name.trim().is_empty() {
                    let name = crate::exchange::unique_name(&body.name, &mut taken);
                    state.body_names.insert(uid, name);
                }
                let given = SourceLook {
                    body: None,
                    material: body.material.clone(),
                    material_look: body.material_appearance.clone(),
                    appearance: body.appearance.clone(),
                    print_down: None,
                    root_print_down: None,
                    print_appearance: None,
                    faces: *count,
                    face_looks: BTreeMap::new(),
                    named_looks: Vec::new(),
                    made_at: None,
                };
                let (material, appearance) = state.take_source_look(&given);
                let mut attributes = state.body_attributes.get(&uid).cloned().unwrap_or_default();
                attributes.material = material;
                attributes.appearance = appearance;
                for (face, look) in &body.face_appearances {
                    if face < count {
                        let id = state.take_look(look);
                        attributes
                            .face_appearances
                            .insert(linked_face(added.uid, next_face.saturating_add(*face)), id);
                    }
                }
                // The print appearance (mitcad#6169), checked as it comes
                // from outside.
                attributes.print_appearance =
                    body.print_appearance.clone().and_then(|mut print| {
                        print.check().ok()?;
                        print.linked = false;
                        Some(
                            print.renamed(|face| match FaceName::from_str(face).ok()?.key? {
                                RoleKey::Index(n) if n < *count => {
                                    Some(linked_face(added.uid, next_face.checked_add(n)?))
                                }
                                _ => None,
                            }),
                        )
                    });
                next_face = next_face.saturating_add(*count);
                if !attributes.is_default() {
                    state.body_attributes.insert(uid, attributes);
                }
            }
            Ok((
                label,
                PastedBodies {
                    feature: added.uid,
                    name: added.name,
                    bodies: uids,
                },
            ))
        })
    }
}
