// SPDX-License-Identifier: MIT
//! Library sheet rules in a design (mitcad#6984, `sheet_rules_library.rs`):
//! the rules a design copied from a library, their updates and detaching,
//! and the Sheet Rules Library window's operations on the files, each one
//! undo step that writes the files back.
//!
//! - **Choosing** library rules gives a `sheet_rules` feature with their
//!   values, their name and their origin ([`RulesOrigin`]: place, id,
//!   version); the feature never reads the library to rebuild.
//! - **Detaching**: an edit that changes a value takes the origin away
//!   ([`settle_origin`]), as [`Document::detach_sheet_rules`] does on
//!   request; the same values in other units keep it.
//! - **Updates**: a newer version of the origin's item is offered
//!   ([`Document::sheet_rules_updates`]) and taken only on request, for
//!   chosen rules or all, as one undo step that recomputes the sheets of
//!   those rules. "Keep This Design's Settings" is remembered per version.
//! - **Saving** a design's rules writes their evaluated values into a
//!   library; the design's rules then come from that item, as a material
//!   saved to a library does.
//!
//! A standard box's rules are the box's own: they are not listed, saved or
//! updated here.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Deserializer};

use super::library_items::{FileWrite, write_atomic};
use super::{DocState, Document, ModelError, invalid};
use crate::expr::{Expr, Unit};
use crate::features::sheet::SheetRulesDef;
use crate::features::{FeatureDef, FeatureEntry, ValueInput};
use crate::ids::{BodyUid, ComponentUid, FeatureUid};
use crate::kernel::Kernel;
use crate::material::Material;
use crate::notice::said;
use crate::parameters::{ParamId, Parameters, slot_unit};
use crate::sheet_rules_library::{
    PlaceRules, RulesChoice, RulesFolders, RulesImport, RulesItem, RulesLibrary, RulesMaterial,
    RulesOrigin, RulesPlace, StoredRules, file_text, load_place, new_file, numbered, plan_import,
    same_rules,
};
use crate::thread_library::ClashChoice;

/// Sheet rules of the design that can go to a library or come from one.
#[derive(Debug, Clone, PartialEq)]
pub struct DesignRules {
    pub uid: FeatureUid,
    pub name: String,
    pub component: ComponentUid,
    pub origin: Option<RulesOrigin>,
    /// Their values now; none when they cannot be read.
    pub rules: Option<SheetRulesDef<f64>>,
}

/// A newer version of the library rules a design's rules were copied from.
#[derive(Debug, Clone, PartialEq)]
pub struct RulesUpdate {
    pub uid: FeatureUid,
    pub name: String,
    pub origin: RulesOrigin,
    pub place: RulesPlace,
    pub item: RulesItem,
}

/// What a command of the Sheet Rules Library wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RulesWrite {
    pub place: RulesPlace,
    pub id: String,
    pub version: u32,
    pub name: String,
    pub file: PathBuf,
}

/// The fields of library rules a command gives (new or changed). The values
/// may be expressions of the design's parameters: they are stored
/// evaluated.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RulesFields {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    /// `null` takes the material away.
    #[serde(default, deserialize_with = "given")]
    pub material: Option<Option<RulesMaterial>>,
    #[serde(default)]
    pub rules: Option<SheetRulesDef<ValueInput>>,
}

/// A field that is there, `null` too.
fn given<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Option<RulesMaterial>>, D::Error> {
    Option::<RulesMaterial>::deserialize(d).map(Some)
}

/// The rules of a definition with their values read from the parameters.
fn values_of(def: &FeatureDef, params: &Parameters) -> Option<SheetRulesDef<f64>> {
    let FeatureDef::SheetRules(rules) = def else {
        return None;
    };
    rules
        .map_params(&mut |_, id: &ParamId| params.value(*id).ok_or(()))
        .ok()
}

/// Rules that came from a library, with their values, before an edit.
pub(crate) fn linked_rules(def: &FeatureDef, params: &Parameters) -> Option<SheetRulesDef<f64>> {
    match def {
        FeatureDef::SheetRules(rules) if rules.origin.is_some() => values_of(def, params),
        _ => None,
    }
}

/// Settles the origin of sheet rules after an edit (mitcad#6984): `old` is
/// what they were before, when they came from a library. An edit that
/// changes a value detaches them; one that does not name the origin and
/// changes none keeps it; another origin (other rules chosen, a newer
/// version taken) stays, as does the same one chosen again.
pub(crate) fn settle_origin(
    old: Option<&SheetRulesDef<f64>>,
    resolved: &mut FeatureDef,
    params: &Parameters,
) {
    if let FeatureDef::SheetRules(rules) = &mut *resolved
        && let Some(origin) = &mut rules.origin
        && std::mem::take(&mut origin.chosen)
    {
        return;
    }
    let Some((old, before)) = old.and_then(|o| Some((o, o.origin.as_ref()?))) else {
        return;
    };
    let Some(now) = values_of(resolved, params) else {
        return;
    };
    let same = same_rules(old, &now);
    let FeatureDef::SheetRules(rules) = resolved else {
        return;
    };
    match &rules.origin {
        None if same => rules.origin = Some(before.clone()),
        Some(origin) if !same && origin.same_version(before) => rules.origin = None,
        _ => {}
    }
}

/// The name of new rules copied from a library: the library's, a number
/// added when a feature of the design has it. None for every other feature.
pub(super) fn feature_name(state: &DocState, def: &FeatureDef<ValueInput>) -> Option<String> {
    copied_name(def).map(|name| copy_name(state, name, None))
}

/// The name in the library of the rules a definition is a copy of. None for
/// rules of the design's own and every other feature.
pub(super) fn copied_name<P>(def: &FeatureDef<P>) -> Option<&str> {
    let FeatureDef::SheetRules(rules) = def else {
        return None;
    };
    let name = rules.origin.as_ref()?.name.trim();
    (!name.is_empty()).then_some(name)
}

/// The name of a copy of the library rules `name`: theirs, a number added
/// when a feature other than `except` has it.
pub(super) fn copy_name(state: &DocState, name: &str, except: Option<FeatureUid>) -> String {
    numbered(name, |n| {
        state
            .features
            .iter()
            .any(|f| Some(f.uid) != except && f.name == n)
    })
}

/// Whether `own` is a name [`copy_name`] gives a copy of the library rules
/// `name`: `Shop 1.5` or `Shop 1.5 (2)`.
pub(super) fn is_copy_name(own: &str, name: &str) -> bool {
    own.strip_prefix(name).is_some_and(|rest| {
        rest.is_empty()
            || rest
                .strip_prefix(" (")
                .and_then(|rest| rest.strip_suffix(')'))
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// The rules of a library as a design's definition, with their origin.
fn copied(place: RulesPlace, item: &RulesItem) -> SheetRulesDef<f64> {
    SheetRulesDef {
        origin: Some(RulesOrigin {
            library: place.id().to_owned(),
            id: item.id.clone(),
            name: item.name.clone(),
            version: item.version,
            declined: None,
            chosen: false,
        }),
        ..item.rules.clone()
    }
}

/// Changes only the origin of a design's rules.
fn set_origin(
    state: &mut DocState,
    uid: FeatureUid,
    origin: Option<RulesOrigin>,
) -> Result<(), ModelError> {
    let position = state.require(uid)?;
    let mut entry: FeatureEntry = (*state.features[position]).clone();
    if let FeatureDef::SheetRules(rules) = &mut entry.def {
        rules.origin = origin;
        state.features[position] = Arc::new(entry);
    }
    Ok(())
}

/// Checks that rules the window showed are still what their file holds.
fn check_stamp(found: &StoredRules, stamp: Option<&str>) -> Result<(), ModelError> {
    match stamp {
        Some(stamp) if stamp != found.stamp => Err(invalid(
            "the library's sheet rules were changed outside MitCad since they were shown: refresh \
             the Sheet Rules Library and try again",
        )),
        _ => Ok(()),
    }
}

/// A place's rules by id.
fn stored<'a>(library: &'a PlaceRules, id: &str) -> Result<&'a StoredRules, ModelError> {
    library.find(id).ok_or_else(|| {
        invalid(said(
            "the library no longer has these sheet rules",
            format!("{} has no sheet rules {id}", library.place.title()),
        ))
    })
}

/// Refuses a name other rules of the place have.
fn check_name(library: &PlaceRules, name: &str, except: Option<&str>) -> Result<(), ModelError> {
    if library.name_taken(name, except) {
        return Err(invalid(
            "the library has sheet rules of that name already: give these another name",
        ));
    }
    Ok(())
}

impl<K: Kernel> Document<K> {
    /// The libraries' sheet rules as their folders hold them now.
    pub fn sheet_rules_library(&self, folders: &RulesFolders) -> RulesLibrary {
        RulesLibrary::load(folders)
    }

    /// The design's sheet rules but those of standard boxes, in timeline
    /// order.
    pub fn design_sheet_rules(&self) -> Vec<DesignRules> {
        let params = self.parameters();
        self.features()
            .filter_map(|entry| {
                let FeatureDef::SheetRules(rules) = &entry.def else {
                    return None;
                };
                rules.standard_box.is_none().then(|| DesignRules {
                    uid: entry.uid,
                    name: entry.name.clone(),
                    component: entry.component,
                    origin: rules.origin.clone(),
                    rules: values_of(&entry.def, params),
                })
            })
            .collect()
    }

    /// The material new sheets of `component` are made of, or the material
    /// `body` is made of: none while neither names one (the default that
    /// only stands for a density is no material to choose rules by).
    pub fn sheet_rules_material(
        &self,
        component: ComponentUid,
        body: Option<BodyUid>,
    ) -> Option<&Material> {
        match body {
            Some(body) => self.body_material_named(body, None),
            None => match self.material_up(vec![component]) {
                (_, super::MaterialSource::Default) => None,
                (material, _) => Some(material),
            },
        }
    }

    /// A design's definition of the library rules `choice` names, with
    /// their origin (mitcad#6984).
    pub fn library_sheet_rules(
        &self,
        folders: &RulesFolders,
        choice: &RulesChoice,
    ) -> Result<SheetRulesDef<f64>, ModelError> {
        let place = RulesPlace::parse(&choice.library).map_err(invalid)?;
        let library = load_place(place, folders.get(place));
        Ok(copied(place, &stored(&library, &choice.id)?.item))
    }

    /// The design's rules whose library item has a newer version than they
    /// were copied from, except a version the design kept its own over.
    pub fn sheet_rules_updates(&self, library: &RulesLibrary) -> Vec<RulesUpdate> {
        self.design_sheet_rules()
            .into_iter()
            .filter(|design| self.state.editable(design.component).is_ok())
            .filter_map(|design| {
                let origin = design.origin?;
                let (place, item) = library.of_origin(&origin)?;
                let offered =
                    item.version > origin.version && origin.declined != Some(item.version);
                offered.then(|| RulesUpdate {
                    uid: design.uid,
                    name: design.name,
                    place,
                    item: item.clone(),
                    origin,
                })
            })
            .collect()
    }

    /// The updates of `chosen` (all offered when none): each named one must
    /// have one.
    fn chosen_rules_updates(
        &self,
        library: &RulesLibrary,
        chosen: Option<&[FeatureUid]>,
    ) -> Result<Vec<RulesUpdate>, ModelError> {
        let updates = self.sheet_rules_updates(library);
        let Some(chosen) = chosen else {
            if updates.is_empty() {
                return Err(invalid(
                    "no sheet rules of the design have a newer version in a library",
                ));
            }
            return Ok(updates);
        };
        chosen
            .iter()
            .map(|uid| {
                updates
                    .iter()
                    .find(|u| u.uid == *uid)
                    .cloned()
                    .ok_or_else(|| {
                        invalid(said(
                            "these sheet rules have no newer version in a library",
                            format!("{uid} has no newer sheet rules to take"),
                        ))
                    })
            })
            .collect()
    }

    /// Takes the newer library rules of `chosen` (all offered when none;
    /// mitcad#6984) as one undo step; the sheets of those rules recompute.
    /// Refused as a whole when one of the rules would fail. Returns the
    /// rules updated.
    pub fn update_sheet_rules(
        &mut self,
        library: &RulesLibrary,
        chosen: Option<&[FeatureUid]>,
    ) -> Result<Vec<FeatureUid>, ModelError> {
        let updates = self.chosen_rules_updates(library, chosen)?;
        let uids: Vec<FeatureUid> = updates.iter().map(|u| u.uid).collect();
        let label = match updates.as_slice() {
            [one] => format!("Update {} from Library", one.name),
            _ => "Update Sheet Rules from Library".to_owned(),
        };
        let mut defs = Vec::new();
        for update in &updates {
            let rules = copied(update.place, &update.item)
                .map_params(&mut |_, value| Ok::<_, ModelError>(ValueInput::Number(*value)))?;
            defs.push((update.uid, FeatureDef::SheetRules(rules)));
        }
        self.apply(move |state: &mut DocState| {
            for (uid, def) in &defs {
                state.edit_feature(*uid, def)?;
            }
            Ok((label, ()))
        })?;
        Ok(uids)
    }

    /// Keeps the design's own values over the newer library rules of
    /// `chosen` (all offered when none): each remembers the version it
    /// declined, which is not offered again. One undo step.
    pub fn keep_sheet_rules(
        &mut self,
        library: &RulesLibrary,
        chosen: Option<&[FeatureUid]>,
    ) -> Result<Vec<FeatureUid>, ModelError> {
        let updates = self.chosen_rules_updates(library, chosen)?;
        let uids = updates.iter().map(|u| u.uid).collect();
        self.apply(move |state: &mut DocState| {
            for update in updates {
                let origin = RulesOrigin {
                    declined: Some(update.item.version),
                    ..update.origin
                };
                set_origin(state, update.uid, Some(origin))?;
            }
            Ok(("Keep This Design's Sheet Rules".to_owned(), ()))
        })?;
        Ok(uids)
    }

    /// The design's rules `uid`, which may change.
    fn own_rules(&self, uid: FeatureUid) -> Result<DesignRules, ModelError> {
        let entry = self.feature(uid).ok_or(ModelError::NoSuchFeature(uid))?;
        self.state.editable(entry.component)?;
        self.design_sheet_rules()
            .into_iter()
            .find(|d| d.uid == uid)
            .ok_or_else(|| {
                invalid(match &entry.def {
                    FeatureDef::SheetRules(_) => {
                        "the sheet rules of a standard box are the box's own"
                    }
                    _ => "the feature is not sheet rules",
                })
            })
    }

    /// Detach from Library (mitcad#6984): the design's rules `uid` forget
    /// where they came from and are never offered an update. Their values
    /// stay. One undo step.
    pub fn detach_sheet_rules(&mut self, uid: FeatureUid) -> Result<(), ModelError> {
        let design = self.own_rules(uid)?;
        if design.origin.is_none() {
            return Err(invalid("these sheet rules come from no library"));
        }
        self.apply(move |state: &mut DocState| {
            set_origin(state, uid, None)?;
            Ok((format!("Detach {} from Library", design.name), ()))
        })
    }

    /// The values of rules a command gives, evaluated with the design's
    /// parameters: a number is in mm, a text an expression.
    fn evaluated_rules(
        &self,
        rules: &SheetRulesDef<ValueInput>,
    ) -> Result<SheetRulesDef<f64>, ModelError> {
        let params = &self.state.parameters;
        let context = params.context();
        rules.map_params(&mut |slot, value| {
            let text = match value {
                ValueInput::Number(number) => return Ok(*number),
                ValueInput::Name(text) => text,
            };
            let unit = match slot_unit(slot) {
                Unit::MM => Unit::of_length(context.default_length_unit),
                unit => unit,
            };
            let wrong = |e: String| invalid(said(e.clone(), format!("{slot}: {e}")));
            Expr::parse(text)
                .map_err(|e| wrong(e.to_string()))?
                .eval_as(params.table(), &context, unit)
                .map(|quantity| quantity.value)
                .map_err(|e| wrong(e.to_string()))
        })
    }

    /// The place's rules as its folder holds them now, and the folder.
    fn rules_place(
        &self,
        folders: &RulesFolders,
        place: RulesPlace,
    ) -> Result<(PlaceRules, PathBuf), ModelError> {
        let folder = folders.writable(place).map_err(invalid)?.to_path_buf();
        Ok((load_place(place, Some(&folder)), folder))
    }

    /// Writes rules' file as one undo step named `label`; `edit` changes
    /// the design in the same step.
    fn write_rules(
        &mut self,
        place: RulesPlace,
        item: &RulesItem,
        file: PathBuf,
        label: String,
        edit: impl FnOnce(&mut DocState) -> Result<(), ModelError>,
    ) -> Result<RulesWrite, ModelError> {
        let text = file_text(std::slice::from_ref(item));
        let write = FileWrite::new(file.clone(), Some(text.into_bytes()));
        self.with_files(label, vec![write], edit)?;
        Ok(RulesWrite {
            place,
            id: item.id.clone(),
            version: item.version,
            name: item.name.clone(),
            file,
        })
    }

    /// A new item of `place`, its name one the place does not have.
    fn new_rules_item(
        library: &PlaceRules,
        name: &str,
        category: String,
        material: Option<RulesMaterial>,
        rules: SheetRulesDef<f64>,
    ) -> Result<RulesItem, ModelError> {
        let item = RulesItem {
            id: library.free_id(),
            version: 1,
            name: name.to_owned(),
            category,
            material,
            rules: SheetRulesDef {
                origin: None,
                standard_box: None,
                ..rules
            },
        }
        .settled()
        .map_err(invalid)?;
        item.check().map_err(invalid)?;
        check_name(library, &item.name, None)?;
        Ok(item)
    }

    /// New: rules of the given fields in `place`, version 1.
    pub fn new_library_rules(
        &mut self,
        folders: &RulesFolders,
        place: RulesPlace,
        fields: &RulesFields,
    ) -> Result<RulesWrite, ModelError> {
        let (library, folder) = self.rules_place(folders, place)?;
        let (Some(name), Some(rules)) = (&fields.name, &fields.rules) else {
            return Err(invalid("new sheet rules need a name and their values"));
        };
        let item = Self::new_rules_item(
            &library,
            name,
            fields.category.clone().unwrap_or_default(),
            fields.material.clone().flatten(),
            self.evaluated_rules(rules)?,
        )?;
        let file = new_file(&folder, &item.name, &BTreeSet::new());
        let label = format!("New Sheet Rules {}", item.name);
        self.write_rules(place, &item, file, label, |_| Ok(()))
    }

    /// Edit and Rename: changes the fields given of the rules `id`. A
    /// change of their values raises their version, past every version the
    /// design has of them; another name, category or material does not. An
    /// edit that changes nothing writes nothing.
    pub fn edit_library_rules(
        &mut self,
        folders: &RulesFolders,
        place: RulesPlace,
        id: &str,
        fields: &RulesFields,
        stamp: Option<&str>,
    ) -> Result<RulesWrite, ModelError> {
        let (library, _) = self.rules_place(folders, place)?;
        let found = stored(&library, id)?;
        check_stamp(found, stamp)?;
        let old = &found.item;
        let mut item = old.clone();
        if let Some(name) = &fields.name {
            item.name = name.clone();
        }
        if let Some(category) = &fields.category {
            item.category = category.clone();
        }
        if let Some(material) = &fields.material {
            item.material = material.clone();
        }
        if let Some(rules) = &fields.rules {
            item.rules = self.evaluated_rules(rules)?;
        }
        let mut item = item.settled().map_err(invalid)?;
        if !item.same_values(old) {
            item.version = self
                .copied_version(place, id)
                .max(old.version)
                .saturating_add(1);
        }
        item.check().map_err(invalid)?;
        check_name(&library, &item.name, Some(id))?;
        if item == *old {
            return Ok(RulesWrite {
                place,
                id: item.id,
                version: item.version,
                name: item.name,
                file: found.file.clone(),
            });
        }
        let label = format!("Edit Library Sheet Rules {}", item.name);
        self.write_rules(place, &item, found.file.clone(), label, |_| Ok(()))
    }

    /// The newest version of a place's item the design has a copy of; 0
    /// without one. An edit after an undone one so never gives a version
    /// the design knows with other values.
    fn copied_version(&self, place: RulesPlace, id: &str) -> u32 {
        self.design_sheet_rules()
            .into_iter()
            .filter_map(|d| d.origin)
            .filter(|o| o.library == place.id() && o.id == id)
            .map(|o| o.version.max(o.declined.unwrap_or(0)))
            .max()
            .unwrap_or(0)
    }

    /// Deletes the rules `id` and their file; designs keep their copies.
    pub fn delete_library_rules(
        &mut self,
        folders: &RulesFolders,
        place: RulesPlace,
        id: &str,
        stamp: Option<&str>,
    ) -> Result<RulesWrite, ModelError> {
        let (library, _) = self.rules_place(folders, place)?;
        let found = stored(&library, id)?;
        check_stamp(found, stamp)?;
        let write = FileWrite::new(found.file.clone(), None);
        self.with_files(
            format!("Delete Sheet Rules {}", found.item.name),
            vec![write],
            |_| Ok(()),
        )?;
        Ok(RulesWrite {
            place,
            id: found.item.id.clone(),
            version: found.item.version,
            name: found.item.name.clone(),
            file: found.file.clone(),
        })
    }

    /// Duplicate and Copy to: a copy of a library's rules (the built-in
    /// ones too) in `to`, with an id of its own, version 1 and a name `to`
    /// does not have.
    pub fn duplicate_library_rules(
        &mut self,
        folders: &RulesFolders,
        from: RulesPlace,
        id: &str,
        to: RulesPlace,
    ) -> Result<RulesWrite, ModelError> {
        let (target, folder) = self.rules_place(folders, to)?;
        let source = load_place(from, folders.get(from));
        let old = &stored(&source, id)?.item;
        let item = Self::new_rules_item(
            &target,
            &target.free_name(&old.name),
            old.category.clone(),
            old.material.clone(),
            old.rules.clone(),
        )?;
        let file = new_file(&folder, &item.name, &BTreeSet::new());
        let label = format!("Copy Sheet Rules {} to Library", old.name);
        self.write_rules(to, &item, file, label, |_| Ok(()))
    }

    /// Copy to of a design's rules (mitcad#6984): their evaluated values as
    /// an item of `place`, named as given or as the feature; parameters
    /// their values follow stay the design's. The design's rules then come
    /// from that item, in the same undo step.
    pub fn save_sheet_rules(
        &mut self,
        folders: &RulesFolders,
        place: RulesPlace,
        uid: FeatureUid,
        fields: &RulesFields,
    ) -> Result<RulesWrite, ModelError> {
        if fields.rules.is_some() {
            return Err(invalid("the values saved are the design's own"));
        }
        let design = self.own_rules(uid)?;
        let (library, folder) = self.rules_place(folders, place)?;
        let rules = design
            .rules
            .ok_or_else(|| invalid("the values of these sheet rules cannot be read"))?;
        let name = match &fields.name {
            Some(name) => name.clone(),
            None => library.free_name(&design.name),
        };
        let item = Self::new_rules_item(
            &library,
            &name,
            fields.category.clone().unwrap_or_default(),
            fields.material.clone().flatten(),
            rules,
        )?;
        let file = new_file(&folder, &item.name, &BTreeSet::new());
        let label = format!("Copy Sheet Rules {} to Library", design.name);
        let origin = copied(place, &item).origin;
        self.write_rules(place, &item, file, label, move |state| {
            set_origin(state, uid, origin)
        })
    }

    /// What [`Document::import_sheet_rules`] would do, writing nothing.
    pub fn plan_rules_import(
        &self,
        folders: &RulesFolders,
        place: RulesPlace,
        path: &Path,
        choice: Option<ClashChoice>,
    ) -> Result<RulesImport, ModelError> {
        let (library, folder) = self.rules_place(folders, place)?;
        let data =
            std::fs::read(path).map_err(|e| invalid(format!("the file could not be read: {e}")))?;
        plan_import(&library, &folder, &data, choice, &|id| {
            self.copied_version(place, id)
        })
        .map_err(invalid)
    }

    /// Import… (mitcad#6984): the file at `path` read into `place`, checked
    /// whole first; clashing rules by `choice`. All or nothing, one undo
    /// step.
    pub fn import_sheet_rules(
        &mut self,
        folders: &RulesFolders,
        place: RulesPlace,
        path: &Path,
        choice: Option<ClashChoice>,
    ) -> Result<RulesImport, ModelError> {
        let plan = self.plan_rules_import(folders, place, path, choice)?;
        if !plan.writes.is_empty() {
            let files = plan
                .writes
                .iter()
                .map(|(path, text)| FileWrite::new(path.clone(), Some(text.clone().into_bytes())))
                .collect();
            self.with_files("Import Sheet Rules".to_owned(), files, |_| Ok(()))?;
        }
        Ok(plan)
    }
}

/// Export… (mitcad#6984): the rules `ids` of a place, or all of it, written
/// to one file at `path`, whole or not at all. Returns how many.
pub fn export_sheet_rules(
    folders: &RulesFolders,
    place: RulesPlace,
    ids: Option<&[String]>,
    path: &Path,
) -> Result<usize, ModelError> {
    let library = load_place(place, folders.get(place));
    let items: Vec<RulesItem> = match ids {
        Some(ids) => ids
            .iter()
            .map(|id| stored(&library, id).map(|r| r.item.clone()))
            .collect::<Result<_, _>>()?,
        None => library.rules.into_iter().map(|r| r.item).collect(),
    };
    if items.is_empty() {
        return Err(invalid("there are no sheet rules to export"));
    }
    write_atomic(path, file_text(&items).as_bytes())
        .map_err(|e| invalid(format!("the file could not be written: {e}")))?;
    Ok(items.len())
}
