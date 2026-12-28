// SPDX-License-Identifier: MIT
//! A library part's material (mitcad#1817): a part placed from a library
//! is made of the material its library gives, as it shows the library's
//! appearance. The material is the one the source design's shown bodies
//! all name (a sheet's `plywood_birch`; a material of the source design's
//! own is copied in; read in the part's combination, so that a material
//! bound to a text option follows it, mitcad#6280), else the one the
//! `material` block of the source's `build` block names for the part's
//! configuration row: a timber member's species, a sheet's or a metal
//! part's product, with the block's density (kg/m³, the timber group
//! files' values). That block
//! becomes a material of the design (`Spruce`, 0.45 g/cm³), found again
//! by its name and density for every part that names it. A block gives no
//! strengths, so a material of the design that has values from elsewhere
//! is not taken for it (mitcad#6283: another part's S355J2 does not give
//! this one its yield strength); values given to the library's own
//! material in the design stay with it. A block that gives only a density
//! is a built-in material of that density, if one has it.
//!
//! BUILD gives it when it places, connects or swaps a part
//! (`mitcad-model-build`, `parts::inherit_appearance`), it follows a part's
//! row and options (`document/build_looks.rs`), and a design saved
//! before gets it on open (`DocState::settle_library_materials`): a body
//! of a derived part without a material of its own (and without a
//! material binding) takes its library's. Nothing is ever steel for lack
//! of a material.

use super::part_info::{part_option_values, part_row};
use super::{BuildMeta, LibrarySourceDef, MaterialMeta};
use crate::document::DocState;
use crate::features::FeatureDef;
use crate::ids::{BodyUid, FeatureUid};
use crate::material::{self, Material, MaterialClass, MaterialReference, SAME_DENSITY};

/// The words of a product that make it a metal.
const METAL_WORDS: [&str; 7] = [
    "steel", "iron", "alumin", "brass", "copper", "zinc", "bronze",
];

/// A text with its first letter upper case (`spruce` → `Spruce`).
fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// An id from a name: lower case letters and digits, others `_`
/// (`Steel, galvanised` → `steel_galvanised`).
fn id_of(name: &str) -> String {
    let mut id = String::new();
    for c in name.trim().to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            id.push(c);
        } else if !id.ends_with('_') && !id.is_empty() {
            id.push('_');
        }
    }
    id.trim_end_matches('_').to_owned()
}

/// The name a library's `material` block gives its material: the species
/// (`Spruce`), the product (`Steel, galvanised`), or both (`Plywood -
/// spruce`, as the dataset names its panels); None when it names neither.
pub fn library_material_name(meta: &MaterialMeta) -> Option<String> {
    let species = meta.species.trim();
    let product = meta.product.trim();
    match (product.is_empty(), species.is_empty()) {
        (true, true) => None,
        (true, false) => Some(capitalised(species)),
        (false, true) => Some(capitalised(product)),
        (false, false) => Some(format!("{} - {}", capitalised(product), species)),
    }
}

/// The density (g/cm³) of a library's `material` block, whose `density`
/// is kg/m³; None without one above zero.
pub fn library_material_density(meta: &MaterialMeta) -> Option<f64> {
    meta.density
        .as_ref()?
        .millimetres()
        .filter(|d| d.is_finite() && *d > 0.0)
        .map(|kg_per_m3| kg_per_m3 / 1000.0)
}

/// The material a library's `material` block makes, by its name and
/// density, of the class Wood for a species and Metal for a metal
/// product; `library` is the library it comes from (its `reference`), and
/// `appearance` its parts' look. None without a name or a density.
pub fn library_material(
    meta: &MaterialMeta,
    library: &str,
    appearance: Option<&str>,
) -> Option<Material> {
    let name = library_material_name(meta)?;
    let density = library_material_density(meta)?;
    let product = meta.product.to_lowercase();
    let class = if !meta.species.trim().is_empty() && product.is_empty() {
        Some(MaterialClass::Wood)
    } else if METAL_WORDS.iter().any(|w| product.contains(w)) {
        Some(MaterialClass::Metal)
    } else if !meta.species.trim().is_empty() {
        Some(MaterialClass::Wood)
    } else {
        None
    };
    let source = if library.trim().is_empty() {
        "library".to_owned()
    } else {
        library.trim().to_owned()
    };
    Some(Material {
        sheet_process: None,
        id: id_of(&name),
        name,
        density,
        appearance: appearance.map(str::to_owned),
        filament: Default::default(),
        slicer: Default::default(),
        variants: Vec::new(),
        user_presets: Default::default(),
        appearances: Vec::new(),
        based_on: None,
        class,
        version: None,
        origin: None,
        properties: Default::default(),
        reference: Some(MaterialReference {
            source,
            material: Some(
                [meta.product.trim(), meta.species.trim()]
                    .into_iter()
                    .filter(|t| !t.is_empty())
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
            grade: None,
            revision: None,
        }),
        machining: None,
    })
}

impl DocState {
    /// The id of the design's material for a library's `material` block
    /// (`library_material`): a material of the design or a built-in one of
    /// its name (or a numbered copy's) and density whose other values are
    /// the library's own material's, the built-in's or none (mitcad#6283;
    /// a library's material of the design offers the part's appearance
    /// from then on), else the block's own, added to the
    /// design (its id and name made free). A block with a density only is
    /// a built-in material of that density, if one has it. None when the
    /// block gives no material.
    pub fn library_block_material(
        &mut self,
        meta: &MaterialMeta,
        library: &str,
        appearance: Option<&str>,
    ) -> Option<String> {
        let density = library_material_density(meta)?;
        let same_density = |m: &Material| (m.density - density).abs() <= SAME_DENSITY;
        let Some(mut made) = library_material(meta, library, appearance) else {
            // A density only (a steel tube's 7850 kg/m³): the built-in
            // material of it, the design's taking a built-in's place.
            return material::built_in()
                .iter()
                .filter_map(|m| self.material(&m.id))
                .find(|m| same_density(m))
                .map(|m| m.id.clone());
        };
        // Values of another source (another part's strengths) are not this
        // library's.
        let own_values = |m: &Material| {
            m.properties.is_empty()
                || m.reference == made.reference
                || material::built_in_material(&m.id).is_some_and(|b| b.same_values(m))
        };
        let name = made.name.to_lowercase();
        let same = |m: &Material| {
            material::numbered_from(&m.name.to_lowercase(), &name)
                && same_density(m)
                && own_values(m)
        };
        if let Some(i) = self.materials.iter().position(same) {
            let own = &mut self.materials[i];
            if let Some(look) = appearance
                && own.reference.as_ref().map(|r| r.source.as_str())
                    == made.reference.as_ref().map(|r| r.source.as_str())
                && !own.offers(look)
            {
                own.appearances.push(look.to_owned());
            }
            return Some(own.id.clone());
        }
        if let Some(found) = material::built_in()
            .iter()
            .filter_map(|m| self.material(&m.id))
            .find(|m| same(m))
        {
            return Some(found.id.clone());
        }
        let base = if made.id.is_empty() {
            "library_material".to_owned()
        } else {
            made.id.clone()
        };
        made.id = std::iter::once(base.clone())
            .chain((2..).map(|n| format!("{base}_{n}")))
            .find(|id| self.material(id).is_none())
            .expect("a free id");
        made.name = material::numbered_name(&made.name, |name| {
            self.material_name_taken(name, &made.id, None)
        });
        let id = made.id.clone();
        self.materials.push(made);
        Some(id)
    }

    /// The source's design as the derived part `part` makes it: in its row
    /// with its values, so that a body's bound material is its options'
    /// (mitcad#6280); the design as it is when it cannot be made so.
    fn library_part_design(
        &self,
        part: FeatureUid,
        source: &LibrarySourceDef,
    ) -> Option<std::sync::Arc<DocState>> {
        if let Some(FeatureDef::DerivedPart(def)) = self.entry(part).map(|e| &e.def) {
            let values: Vec<_> = part_option_values(def, &self.parameters)
                .into_iter()
                .collect();
            let made =
                crate::features::derived_part::configured(source, def.config.as_deref(), &values);
            if let Ok(made) = made {
                return Some(std::sync::Arc::new(made));
            }
        }
        source.design.state().ok()
    }

    /// The `material` block a source gives its derived part `part`: its
    /// build block's for the row the part is in ([`part_row`]).
    pub(crate) fn library_part_block(
        &self,
        part: FeatureUid,
        source: &LibrarySourceDef,
    ) -> Option<MaterialMeta> {
        let row = match self.entry(part).map(|e| &e.def) {
            Some(FeatureDef::DerivedPart(def)) => part_row(
                source,
                self.part_row(part).as_deref(),
                &part_option_values(def, &self.parameters),
            ),
            _ => None,
        };
        BuildMeta::read_row(source.build.as_ref()?, row.as_deref())
            .ok()?
            .material
    }

    /// The material a derived part `part` made from `source` is of, as its
    /// library gives it (see the module): the one its source's shown
    /// bodies all name in the part's combination (a material of the source
    /// design's own copied in, once), else its build block's `material` for
    /// the part's row. None when the library gives none.
    pub fn library_part_material(
        &mut self,
        part: FeatureUid,
        source: &LibrarySourceDef,
    ) -> Option<String> {
        let build = source.build.as_ref()?;
        build.get("material")?;
        let design = self.library_part_design(part, source);
        let shown: Vec<&crate::document::BodyAttributes> = design
            .as_deref()
            .map(|d| d.body_attributes.values().filter(|a| a.visible).collect())
            .unwrap_or_default();
        let common = |pick: &dyn Fn(&crate::document::BodyAttributes) -> Option<String>| {
            let values: Vec<String> = shown.iter().filter_map(|a| pick(a)).collect();
            match values.first() {
                Some(first) if values.iter().all(|v| v == first) => Some(first.clone()),
                _ => None,
            }
        };
        if let Some(id) = common(&|a| a.material.clone()) {
            // A material of the library design's own comes with it, and a
            // built-in one whose values are not this design's: as an
            // inserted component's.
            if let Some(theirs) = design.as_deref().and_then(|d| d.material(&id)) {
                return Some(self.take_material(theirs, None));
            }
            return Some(id);
        }
        let appearance = common(&|a| a.appearance.clone());
        let block = self.library_part_block(part, source)?;
        // A library design's own appearance has no meaning in another
        // design until it is copied there (BUILD copies it with the part).
        let look = appearance.as_deref().filter(|id| self.look(id).is_some());
        self.library_block_material(&block, &source.library.library, look)
    }

    /// The library material of derived part `part` as it is now (see
    /// [`DocState::library_part_material`]); None for a part of no library
    /// source or whose library gives none.
    pub fn library_material_of(&mut self, part: FeatureUid) -> Option<String> {
        let source = match self.entry(part).map(|e| &e.def) {
            Some(FeatureDef::DerivedPart(def)) => self.library_sources.get(def.source).cloned(),
            _ => None,
        }?;
        self.library_part_material(part, &source)
    }

    /// After a part's row or options changed (a member's size or species):
    /// its bodies made of `before`, the material its library gave it, are
    /// made of the one it gives now; a material set by hand stays.
    pub fn follow_library_material(&mut self, part: FeatureUid, before: Option<&str>) {
        let Some(before) = before else {
            return;
        };
        let Some(after) = self.library_material_of(part) else {
            return;
        };
        for (uid, attributes) in self.body_attributes.iter_mut() {
            if uid.feature == part && attributes.material.as_deref() == Some(before) {
                attributes.material = Some(after.clone());
            }
        }
    }

    /// How many bodies a derived part made from `source` has: as many as
    /// its source design shows, at least one.
    pub fn library_part_body_count(source: &LibrarySourceDef) -> usize {
        source
            .design
            .state()
            .map(|d| d.body_attributes.values().filter(|a| a.visible).count())
            .unwrap_or(0)
            .max(1)
    }

    /// Gives the first `count` bodies of `part` that have no material of
    /// their own and follow no material binding `material`; whether any
    /// changed.
    pub fn give_part_material(&mut self, part: FeatureUid, count: usize, material: &str) -> bool {
        let mut changed = false;
        for i in 0..count {
            let entry = self
                .body_attributes
                .entry(BodyUid::new(part, i as u32))
                .or_default();
            if entry.material.is_none() && entry.material_expr.is_none() {
                entry.material = Some(material.to_owned());
                changed = true;
            }
        }
        changed
    }

    /// On open (mitcad#1817): the bodies of every derived part of a
    /// library source that have no material of their own get their
    /// library's, as BUILD gives it when it places the part. A design
    /// saved before BUILD gave materials opens with them.
    pub(crate) fn settle_library_materials(&mut self) {
        let parts: Vec<(FeatureUid, crate::build::SourceId)> = self
            .features
            .iter()
            .filter_map(|f| match &f.def {
                FeatureDef::DerivedPart(def) => Some((f.uid, def.source)),
                _ => None,
            })
            .collect();
        for (part, source) in parts {
            let Some(source) = self.library_sources.get(source).cloned() else {
                continue;
            };
            // A source whose design is still to be read from the project's
            // store waits until it is (`file::resolve` settles again).
            if source.design.text().is_none()
                || source
                    .build
                    .as_ref()
                    .is_none_or(|b| b.get("material").is_none())
            {
                continue;
            }
            let count = Self::library_part_body_count(&source);
            let missing = (0..count).any(|i| {
                self.body_attributes
                    .get(&BodyUid::new(part, i as u32))
                    .is_none_or(|a| a.material.is_none() && a.material_expr.is_none())
            });
            if !missing {
                continue;
            }
            if let Some(material) = self.library_part_material(part, &source) {
                self.give_part_material(part, count, &material);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::build::MetaValue;

    fn block(species: &str, product: &str, density: f64) -> MaterialMeta {
        MaterialMeta {
            species: species.to_owned(),
            product: product.to_owned(),
            density: Some(MetaValue::Number(density)),
            ..MaterialMeta::default()
        }
    }

    #[test]
    fn a_block_names_its_material_by_species_or_product() {
        let spruce = library_material(&block("spruce", "", 450.0), "parts", None).unwrap();
        assert_eq!(
            (spruce.id.as_str(), spruce.name.as_str()),
            ("spruce", "Spruce")
        );
        assert!((spruce.density - 0.45).abs() < 1e-12);
        assert_eq!(spruce.class, Some(MaterialClass::Wood));
        let galvanised =
            library_material(&block("", "steel, galvanised", 7850.0), "parts", None).unwrap();
        assert_eq!(galvanised.id, "steel_galvanised");
        assert_eq!(galvanised.name, "Steel, galvanised");
        assert_eq!(galvanised.class, Some(MaterialClass::Metal));
        let plywood = library_material(&block("spruce", "plywood", 460.0), "parts", None).unwrap();
        assert_eq!(plywood.name, "Plywood - spruce");
        assert!(library_material(&block("", "", 7850.0), "parts", None).is_none());
        let mut none = block("spruce", "", 0.0);
        assert!(library_material(&none, "parts", None).is_none());
        none.density = None;
        assert!(library_material(&none, "parts", None).is_none());
    }

    #[test]
    fn a_block_is_found_again_and_a_density_alone_is_a_built_in() {
        let mut state = DocState::default();
        let first = state
            .library_block_material(&block("spruce", "", 450.0), "parts", Some("wood_oak"))
            .unwrap();
        let again = state
            .library_block_material(&block("spruce", "", 450.0), "parts", Some("wood_maple"))
            .unwrap();
        assert_eq!(first, again);
        assert_eq!(state.materials.len(), 1);
        // The other look of the same library's spruce is offered too.
        assert!(state.materials[0].offers("wood_maple"));
        // A density only: the built-in of it, steel's 7.85 g/cm³.
        assert_eq!(
            state
                .library_block_material(&block("", "", 7850.0), "parts", None)
                .as_deref(),
            Some("steel")
        );
        assert_eq!(
            state.library_block_material(&block("", "", 1234.0), "parts", None),
            None
        );
        // Another density of a taken name: a name and id of its own.
        let other = state
            .library_block_material(&block("spruce", "", 470.0), "parts", None)
            .unwrap();
        assert_eq!(other, "spruce_2");
        assert_eq!(state.materials[1].name, "Spruce (2)");
    }

    /// mitcad#6283: a block says nothing of strengths, so another part's
    /// material of the same name and density is not taken for it; the
    /// library's own material keeps the values the user gave it here.
    #[test]
    fn a_block_does_not_take_another_parts_strengths() {
        let mut state = DocState::default();
        let mut thin = material::built_in_material("steel").unwrap().clone();
        thin.id = "s355j2".to_owned();
        thin.name = "S355J2".to_owned();
        thin.density = 7.85;
        thin.properties.yield_strength = Some(355.0);
        state.materials.push(thin);
        let steel = block("", "S355J2", 7850.0);
        let own = state.library_block_material(&steel, "parts", None).unwrap();
        assert_eq!(own, "s355j2_2");
        assert_eq!(state.materials[1].name, "S355J2 (2)");
        assert!(state.materials[1].properties.is_empty());
        // Found again under its numbered name, with values of its own too.
        for value in [None, Some(295.0)] {
            state.materials[1].properties.yield_strength = value;
            assert_eq!(
                state.library_block_material(&steel, "parts", None),
                Some(own.clone())
            );
            assert_eq!(state.materials.len(), 2);
        }
    }

    /// mitcad#6283: a part made from a library design again finds the
    /// material brought before; one of another strength is its own.
    #[test]
    fn a_library_designs_material_is_copied_once_per_strength() {
        let design = |strength: f64| {
            let mut state = DocState::default();
            let mut steel = material::built_in_material("steel").unwrap().clone();
            steel.id = "s355j2".to_owned();
            steel.name = "S355J2".to_owned();
            steel.properties.yield_strength = Some(strength);
            state.materials.push(steel);
            state
        };
        let (thin, thick) = (design(355.0), design(295.0));
        let needed = BTreeSet::from(["s355j2".to_owned()]);
        let mut state = DocState::default();
        for _ in 0..2 {
            assert!(state.copy_materials(&thin, &needed, false).is_empty());
            let mapped = state.copy_materials(&thick, &needed, false);
            assert_eq!(mapped["s355j2"], "s355j2_1");
        }
        let kept: Vec<_> = state
            .materials
            .iter()
            .map(|m| (m.name.as_str(), m.properties.yield_strength))
            .collect();
        assert_eq!(kept, [("S355J2", Some(355.0)), ("S355J2 (2)", Some(295.0))]);
    }

    /// mitcad#6283: a design's own material in a built-in's place does not
    /// change the built-in where it is copied, nor the other way round; a
    /// component saved as a design keeps it in that place.
    #[test]
    fn a_copy_leaves_the_built_in_materials_as_they_are() {
        let plain = DocState::default();
        let mut edited = DocState::default();
        let mut steel = material::built_in_material("steel").unwrap().clone();
        steel.properties.yield_strength = Some(500.0);
        edited.materials.push(steel);
        let needed = BTreeSet::from(["steel".to_owned()]);
        for (mut target, source) in [(plain.clone(), &edited), (edited.clone(), &plain)] {
            let before = target.material("steel").unwrap().clone();
            let mapped = target.copy_materials(source, &needed, false);
            assert_eq!(target.material("steel"), Some(&before));
            let copy = target.material(&mapped["steel"]).unwrap();
            assert_eq!(copy.name, format!("{} (2)", before.name));
            assert!(copy.same_values(source.material("steel").unwrap()));
        }
        let mut saved = DocState::default();
        assert!(saved.copy_materials(&edited, &needed, true).is_empty());
        assert_eq!(saved.materials, edited.materials);
    }
}
