// SPDX-License-Identifier: MIT
//! The material new designs start with (mitcad#6570, Preferences › Design
//! › Default material): a built-in material or one of MitCad's or the
//! user's library, found by the key the application keeps
//! ([`StartMaterial::find`]) and given to a new design as its root's
//! default material ([`Document::new_design_with_material`]). A library's
//! material is copied into the design with its appearances and its origin,
//! as a choice of it in the Material tool copies it; a built-in one is
//! named by its id. It is the new design's initial state, as its unit is:
//! no undo step, the design not modified. Without one (the built-in
//! default, steel) a new design is as it was before: nothing in it names a
//! material.

use super::{DocState, Document};
use crate::appearance::{Appearance, library_appearance};
use crate::expr::LengthUnit;
use crate::ids::ComponentUid;
use crate::kernel::Kernel;
use crate::material::{DEFAULT_MATERIAL, Material, MaterialOrigin, built_in_material};
use crate::print_library::{ItemData, ItemKind, Libraries, LibraryKind, carried, user_library};
use crate::project_policy::StartPreset;

/// A material a new design's root can start with.
#[derive(Debug, Clone, PartialEq)]
pub struct StartMaterial {
    material: Material,
    /// The appearances a library's item carries.
    appearances: Vec<Appearance>,
    /// The library's item it is; none for a built-in material.
    origin: Option<MaterialOrigin>,
}

impl StartMaterial {
    /// The material `key` names, `<place>/<id>` as the application's lists
    /// name an item: `mitcad/<id>` (a built-in material, else one of
    /// MitCad's library) or `user/<id>` (My library). `Ok(None)` for the
    /// built-in default (steel) and for an empty key: a new design needs
    /// nothing for it. An error when there is no such material (deleted, a
    /// library not on this computer), when its default appearance is
    /// missing, or for another place: a project's or a design's material
    /// is not every design's.
    pub fn find(key: &str) -> Result<Option<Self>, String> {
        if key.is_empty() {
            return Ok(None);
        }
        let (place, id) = key
            .split_once('/')
            .filter(|(_, id)| !id.is_empty())
            .ok_or_else(|| format!("{key} names no material of a library"))?;
        let library = match place {
            "mitcad" => {
                if let Some(material) = built_in_material(id) {
                    return Ok((id != DEFAULT_MATERIAL).then(|| Self {
                        material: material.clone(),
                        appearances: Vec::new(),
                        origin: None,
                    }));
                }
                LibraryKind::Base
            }
            "user" => LibraryKind::User,
            _ => {
                return Err(format!(
                    "new designs start with a built-in material or one of My library, not {key}"
                ));
            }
        };
        // Only the library it is in is read.
        let libraries = if library == LibraryKind::Base {
            let base = match crate::library::link_resolver() {
                Some(resolver) => resolver.print_library()?,
                None => Vec::new(),
            };
            Libraries::load(base, None, None)
        } else {
            Libraries::load(Vec::new(), user_library().as_deref(), None)
        };
        let item = libraries
            .find(Some(library), ItemKind::Material, id)
            .ok_or_else(|| format!("the {} library has no material {id}", library.id()))?;
        let ItemData::Material {
            material,
            appearances,
        } = &item.data
        else {
            return Err(format!("the {} library has no material {id}", library.id()));
        };
        if let Some(look) = material.appearance.as_deref()
            && library_appearance(look).is_none()
            && carried(appearances, Some(look)).is_none()
        {
            return Err(format!(
                "the material {id} names the appearance {look}, which it does not have"
            ));
        }
        Ok(Some(Self {
            material: material.clone(),
            appearances: appearances.clone(),
            origin: Some(MaterialOrigin {
                library: library.id().to_owned(),
                id: id.to_owned(),
                version: Some(item.data.version()),
                declined: None,
            }),
        }))
    }
}

impl DocState {
    /// [`DocState::new_design_start`] with `material` as the root's
    /// default material, when given, and the material's default appearance
    /// as the root's.
    pub(crate) fn new_design_with_material(
        length: LengthUnit,
        start: StartPreset,
        display: Option<&crate::SketchDisplay>,
        ground_first: bool,
        material: Option<&StartMaterial>,
    ) -> Self {
        let mut state = Self::new_design_start(length, start, display, ground_first);
        if let Some(material) = material {
            let id = match &material.origin {
                None => material.material.id.clone(),
                Some(origin) => {
                    let mut copy = material.material.clone();
                    copy.origin = Some(origin.clone());
                    state.put_material(copy, &material.appearances, false)
                }
            };
            // Its default appearance is the root's, so that the bodies
            // show it ([`Document::component_look`]).
            if let Some(look) = state.material(&id).and_then(|m| m.appearance.clone()) {
                state.component_appearances.insert(ComponentUid::ROOT, look);
            }
            state.component_materials.insert(ComponentUid::ROOT, id);
        }
        state
    }
}

impl<K: Kernel> Document<K> {
    /// [`Document::new_design_start`] with `material` as its root's default
    /// material when given (mitcad#6570): a body without a material of its
    /// own is made of it and looks like it. Its initial state: no undo
    /// step, and it is not modified.
    pub fn new_design_with_material(
        kernel: K,
        length: LengthUnit,
        start: StartPreset,
        display: &crate::SketchDisplay,
        ground_first: bool,
        material: Option<&StartMaterial>,
    ) -> Self {
        let state = DocState::new_design_with_material(
            length,
            start,
            Some(display),
            ground_first,
            material,
        );
        let mut document = Self::from_state(kernel, state);
        document.mark_saved();
        document
    }
}
