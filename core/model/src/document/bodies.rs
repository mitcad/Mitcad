// SPDX-License-Identifier: MIT
//! Body attributes: visibility (the browser's light bulb), transparency
//! (mitcad#1093), physical material and
//! appearance of each body, the appearances of single faces (mitcad#53)
//! and the print orientation, a print bed face (mitcad#731) or a direction
//! (mitcad#2910, `print_bed.rs`). They are part of the definition state, so they are saved
//! with the body's name and undo restores them; they do not change the
//! geometry.
//!
//! A face appearance names its face by topological name, as features
//! refer to faces, so it follows the face through recomputes: a later
//! feature that changes the face keeps its name, pieces of a split face
//! (`#k`) all keep it. When a change of the sketch renames the face (a
//! side face's segment ends on other curves), the name still finds the
//! face of the same feature and role whose key has most in common with it
//! (the same curve for a side face), as a profile's region key does and
//! features' references do (`features/renamed.rs`, which has the rule);
//! unlike a feature's reference, a tie finds every face of it. The name
//! kept is the one assigned, but for the wall of a hole cut into a sheet,
//! which is kept by the cut's own name (`cut_wall_faces.rs`). Setting and
//! clearing a renamed face's look act on that one entry
//! (`face_look_entries.rs`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::face_look_entries::{ClaimedFaces, FaceLookChange};
use super::{DocState, Document, ModelError, invalid};
use crate::features::FeatureDef;
use crate::features::cut_walls::FaceFinder;
use crate::ids::{BodyUid, ComponentUid, FeatureUid};
use crate::kernel::Kernel;
use crate::topo::FaceName;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BodyAttributes {
    pub visible: bool,
    /// A material id (built in or the document's, `crate::material`); None
    /// for its component's default material (steel when none is set).
    pub material: Option<String>,
    /// An appearance id for display; None for the default look. Setting
    /// the material sets it to the material's (mitcad#640).
    pub appearance: Option<String>,
    /// Appearances of single faces, which override the body's: appearance
    /// ids by the face's topological name as it was assigned (canonical
    /// text).
    pub face_appearances: BTreeMap<String, String>,
    /// The planar face that lies on the print bed (mitcad#731,
    /// `print_bed.rs`): its topological name as it was assigned (canonical
    /// text), found as a face appearance's is. None: the design's −Z is
    /// down.
    pub print_bed_face: Option<String>,
    /// The direction in the body's own coordinates that points down onto
    /// the print bed (mitcad#2910, `print_bed.rs`): the body's print
    /// orientation when it is no face. A body has a face or a direction,
    /// not both; None with `print_bed_face` None: none. Before what moves
    /// the body, as `grain`: [`Document::print_orientation`] gives it as it
    /// is now.
    pub print_down: Option<PrintDown>,
    // Bindings (mitcad#800, `bindings.rs`): expressions of parameters that
    // the values above follow; None (or no entry) for a value set by hand.
    /// A text: an appearance id, else a unique appearance name.
    pub appearance_expr: Option<String>,
    /// A text: a material id, else a unique material name.
    pub material_expr: Option<String>,
    /// A condition: the body is shown while it holds.
    pub visible_when: Option<String>,
    /// Appearances of single faces from expressions, by the face's
    /// topological name as assigned (canonical text).
    pub face_appearance_exprs: BTreeMap<String, String>,
    /// Drawn see-through (mitcad#1093): a display state like `visible`,
    /// independent of it; the appearance and material stay as they are.
    pub transparent: bool,
    /// The folder of its component's Bodies folder the browser lists it in
    /// (mitcad#1802: kept from an imported design), by name; None: in the
    /// Bodies folder itself. Organisation only, like the name.
    pub folder: Option<String>,
    /// The way the body's wood grain runs (mitcad#4366, `body_grain.rs`):
    /// a unit vector in the body's own coordinates that its textures laid
    /// along the grain follow; None: each face's longest side (or its
    /// Build panel's Grain). As the body lay before the features that move
    /// it (mitcad#7673, `body_directions.rs`): [`Document::body_own_grain`]
    /// gives it as it is now.
    pub grain: Option<PrintDown>,
    /// The filament materials of single faces (mitcad#5758): material ids
    /// by the face's topological name as assigned (canonical text), each
    /// beside an appearance of the same face (`face_appearances` or
    /// `face_appearance_exprs`). A slicer's project prints such a face in
    /// that material in its appearance's colour; a face with an appearance
    /// and no material here prints in the body's material.
    pub face_materials: BTreeMap<String, String>,
    /// The relief of its appearances' height images in the 3D print
    /// (mitcad#6169, `print_appearance.rs`).
    pub print_appearance: Option<super::PrintAppearance>,
}

impl Default for BodyAttributes {
    fn default() -> Self {
        Self {
            visible: true,
            material: None,
            appearance: None,
            face_appearances: BTreeMap::new(),
            print_bed_face: None,
            print_down: None,
            appearance_expr: None,
            material_expr: None,
            visible_when: None,
            face_appearance_exprs: BTreeMap::new(),
            transparent: false,
            folder: None,
            grain: None,
            face_materials: BTreeMap::new(),
            print_appearance: None,
        }
    }
}

/// A direction of a body's print orientation (mitcad#2910): a unit vector
/// in the body's own coordinates, pointing down onto the print bed. Two are
/// equal when their numbers are the same bits, so that the attributes stay
/// comparable as a whole. A body's grain direction (mitcad#4366) is kept
/// the same way.
///
/// Both are kept as the body lay before the features that move it
/// (mitcad#7673, `body_directions.rs`, which gives them as they are on it
/// now), but for one of a design saved before that, which is as the body
/// lies ([`PrintDown::is_as_it_lies`], the second field).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PrintDown(pub [f64; 3], bool);

impl Eq for PrintDown {}

impl PrintDown {
    /// The unit vector of a direction (any length), with no negative
    /// zeros; None for one without a length or with a number that is not
    /// finite. A unit vector already (within 1e-12) keeps its numbers, so
    /// that a design file read and saved again is the same.
    pub fn of(direction: [f64; 3]) -> Option<Self> {
        if direction.iter().any(|c| !c.is_finite()) {
            return None;
        }
        let length = mitcad_vec3::norm(direction);
        let unit = if (length - 1.0).abs() <= 1e-12 {
            direction
        } else {
            mitcad_vec3::unit(direction)?
        };
        Some(Self(unit.map(|c| c + 0.0), false))
    }

    /// The same numbers as a direction on the body as it lies now, whatever
    /// moved it (mitcad#7673).
    #[must_use]
    pub(crate) fn as_it_lies(self) -> Self {
        Self(self.0, true)
    }

    /// Whether it is on the body as it lies now and no move turns it: read
    /// from a design saved before mitcad#7673, until the next edit.
    pub(crate) fn is_as_it_lies(self) -> bool {
        self.1
    }

    /// Its numbers as bits, for comparing what a result read.
    pub fn bits(self) -> [u64; 3] {
        self.0.map(f64::to_bits)
    }
}

/// A face appearance of a body and the faces it applies to now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaceAppearance {
    /// The face's name as assigned; empty for an appearance that follows a
    /// feature's faces (`feature`).
    pub face: String,
    pub appearance: String,
    /// A name of each face of the body at the marker the assigned name
    /// finds (its own, or that of the face renamed since); empty when the
    /// face is gone. For a feature's: the feature's faces on the body that
    /// show it (mitcad#5754).
    pub faces: Vec<String>,
    /// The feature whose faces the appearance follows (mitcad#5754,
    /// `feature_appearances.rs`); None for a face's own.
    pub feature: Option<FeatureUid>,
    /// The face's filament material (mitcad#5758), when it has one of its
    /// own; None: it prints in the body's (always for a feature's).
    pub material: Option<String>,
}

impl BodyAttributes {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Renames the faces in everything kept by a face's name: the faces'
    /// appearances, the expressions they follow (mitcad#6473), their
    /// filament materials, the print bed face and the faces of the print
    /// appearance (mitcad#6169). `rename` gives a name's new text, None
    /// where it stays.
    #[doc(hidden)]
    pub fn rename_faces(&mut self, rename: &dyn Fn(&str) -> Option<String>) {
        self.rename_face_looks(rename);
        if let Some(face) = self.print_bed_face.as_deref().and_then(rename) {
            self.print_bed_face = Some(face);
        }
        if let Some(print) = self.print_appearance.as_mut() {
            *print = print.renamed(|face| Some(rename(face).unwrap_or_else(|| face.to_owned())));
        }
    }

    /// [`Self::rename_faces`] of the faces' appearances, their expressions
    /// and their filament materials alone.
    pub(super) fn rename_face_looks(&mut self, rename: &dyn Fn(&str) -> Option<String>) {
        for faces in [
            &mut self.face_appearances,
            &mut self.face_appearance_exprs,
            &mut self.face_materials,
        ] {
            *faces = std::mem::take(faces)
                .into_iter()
                .map(|(face, value)| (rename(&face).unwrap_or(face), value))
                .collect();
        }
    }

    /// The faces in everything [`Self::rename_faces`] renames by new names,
    /// where a name may stand for several faces now or for none
    /// (mitcad#7676): `names` gives them, none for a face that is gone,
    /// which loses what it has. The print bed face is the first of them.
    pub(super) fn name_faces(&mut self, names: &dyn Fn(&str) -> Vec<String>) {
        self.name_painted_faces(names);
        self.print_bed_face = self
            .print_bed_face
            .take()
            .and_then(|face| names(&face).into_iter().next());
        if let Some(print) = self.print_appearance.as_mut() {
            print.faces = print.faces.iter().flat_map(|face| names(face)).collect();
            print.kinds = print
                .kinds
                .iter()
                .flat_map(|(face, kinds)| {
                    names(face)
                        .into_iter()
                        .map(move |name| (name, kinds.clone()))
                })
                .collect();
        }
    }

    /// [`Self::name_faces`] of the faces' appearances, the expressions they
    /// follow and their filament materials alone. A face that two of the
    /// old names stand for takes all it has from the last of them, whose
    /// appearance it shows ([`Document::face_appearances`]).
    pub(super) fn name_painted_faces(&mut self, names: &dyn Fn(&str) -> Vec<String>) {
        let painted: BTreeSet<&String> = self
            .face_appearances
            .keys()
            .chain(self.face_appearance_exprs.keys())
            .collect();
        let named: BTreeMap<String, String> = painted
            .into_iter()
            .flat_map(|old| names(old).into_iter().map(move |new| (new, old.clone())))
            .collect();
        for faces in [
            &mut self.face_appearances,
            &mut self.face_appearance_exprs,
            &mut self.face_materials,
        ] {
            *faces = named
                .iter()
                .filter_map(|(new, old)| Some((new.clone(), faces.get(old)?.clone())))
                .collect();
        }
    }

    /// Whether anything is kept by a face's name.
    pub(super) fn names_faces(&self) -> bool {
        !self.face_appearances.is_empty()
            || !self.face_appearance_exprs.is_empty()
            || self.print_bed_face.is_some()
            || self
                .print_appearance
                .as_ref()
                .is_some_and(|print| !print.faces.is_empty() || !print.kinds.is_empty())
    }

    /// Follows the faces in everything kept by a face's name, as
    /// [`Self::rename_faces`] does, where one name's faces may have several
    /// names now (mitcad#7708): `faces` gives them, None where the name
    /// stays. The print bed face is then the first of them when `one_plane`,
    /// which says that they are all in its plane, and stays otherwise.
    pub(super) fn follow_faces(
        &mut self,
        faces: &dyn Fn(&str) -> Option<Vec<String>>,
        one_plane: bool,
    ) {
        let each = |face: &str| faces(face).unwrap_or_else(|| vec![face.to_owned()]);
        // In the names' order, the later one being what a face shows. An
        // expression goes where another name's appearance took its face.
        let mut shown: BTreeMap<String, String> = BTreeMap::new();
        for (face, look) in std::mem::take(&mut self.face_appearances) {
            for new in each(&face) {
                self.face_appearances.insert(new.clone(), look.clone());
                shown.insert(new, face.clone());
            }
        }
        for (face, expr) in std::mem::take(&mut self.face_appearance_exprs) {
            for new in each(&face) {
                if shown.get(&new).is_none_or(|by| *by == face) {
                    self.face_appearance_exprs.insert(new, expr.clone());
                }
            }
        }
        for (face, material) in std::mem::take(&mut self.face_materials) {
            for new in each(&face) {
                self.face_materials.insert(new, material.clone());
            }
        }
        if let Some(names) = self.print_bed_face.as_deref().and_then(faces)
            && let [first, rest @ ..] = names.as_slice()
            && (one_plane || rest.is_empty())
        {
            self.print_bed_face = Some(first.clone());
        }
        if let Some(print) = self.print_appearance.as_mut() {
            for face in std::mem::take(&mut print.faces) {
                print.faces.extend(each(&face));
            }
            for (face, kinds) in std::mem::take(&mut print.kinds) {
                for new in each(&face) {
                    print.kinds.insert(new, kinds.clone());
                }
            }
        }
    }

    /// Drops the filament materials of faces that have no appearance of
    /// their own any more (mitcad#5758): a face's material goes with its
    /// appearance.
    pub(crate) fn retain_face_materials(&mut self) {
        let looks = &self.face_appearances;
        let exprs = &self.face_appearance_exprs;
        self.face_materials
            .retain(|face, _| looks.contains_key(face) || exprs.contains_key(face));
    }
}

/// What [`Document::set_face_appearance_with`] does with the faces'
/// filament materials (mitcad#5758).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaceMaterial<'a> {
    /// Each face keeps the material it has.
    Keep,
    /// The faces print in the body's material again.
    Clear,
    /// The faces print in this material (an id).
    Set(&'a str),
}

impl DocState {
    /// After a command, the state that follows `before`: a surface body
    /// that a Thicken starts to thicken (a Thicken added, or an edit that
    /// gives one a surface body it did not thicken before) is hidden in
    /// the command's own undo step, so that the solid made of it is what
    /// the view shows (mitcad#3730), as a sketch hides when a feature first
    /// uses it ([`DocState::follow_sketch_use`]). Only a shown body whose
    /// eye is set by hand changes (one that follows a condition,
    /// mitcad#800, keeps it); its eye shows it again, and as which Thicken
    /// thickens which body is compared, an edit that keeps them (another
    /// thickness), a recompute or a reopen leaves a body shown by hand
    /// shown. The bodies a Thicken joins to, cuts from or intersects with
    /// are not its sources and stay as they are. So does a body of which
    /// only some faces are thickened (mitcad#8192): the others are still to
    /// be used. `every_face` tells whether names are those of all faces of
    /// a body, of which nothing is left to show then.
    pub(crate) fn follow_thicken_use(
        &mut self,
        before: &DocState,
        every_face: &dyn Fn(BodyUid, &[FaceName]) -> bool,
    ) {
        let same = self.features.len() == before.features.len()
            && self
                .features
                .iter()
                .zip(&before.features)
                .all(|(a, b)| Arc::ptr_eq(a, b));
        if same {
            return;
        }
        let mut started: BTreeSet<BodyUid> = BTreeSet::new();
        for entry in &self.features {
            let FeatureDef::Thicken(def) = &entry.def else {
                continue;
            };
            let was = match before.entry(entry.uid).map(|entry| &entry.def) {
                Some(FeatureDef::Thicken(was)) if was == def => continue,
                Some(FeatureDef::Thicken(was)) => was.used_whole(every_face),
                _ => BTreeSet::new(),
            };
            started.extend(def.used_whole(every_face).difference(&was));
        }
        for body in started {
            let mut attributes = self.body_attributes.get(&body).cloned().unwrap_or_default();
            if attributes.visible && attributes.visible_when.is_none() {
                attributes.visible = false;
                self.body_attributes.insert(body, attributes);
            }
        }
    }
}

impl<K: Kernel> Document<K> {
    /// Whether the names are those of every face the body has at the marker
    /// (a Thicken of all of them leaves nothing of a sheet out, mitcad#8192).
    pub(super) fn names_every_face(&self, body: BodyUid, faces: &[FaceName]) -> bool {
        let Some(shape) = self.body_shape(body) else {
            return false;
        };
        self.kernel.faces(shape).is_ok_and(|all| {
            !all.is_empty()
                && all.iter().all(|face| {
                    face.names
                        .iter()
                        .filter_map(|name| name.parse::<FaceName>().ok())
                        .any(|name| faces.iter().any(|picked| name.matches(picked)))
                })
        })
    }

    /// The attributes of a body (the defaults when none were set).
    pub fn body_attributes(&self, uid: BodyUid) -> BodyAttributes {
        self.state
            .body_attributes
            .get(&uid)
            .cloned()
            .unwrap_or_default()
    }

    /// Shows or hides a body at the timeline marker; a condition it
    /// followed (mitcad#800) is removed in the same undo step.
    pub fn set_body_visible(&mut self, uid: BodyUid, visible: bool) -> Result<(), ModelError> {
        let verb = if visible { "Show" } else { "Hide" };
        self.change_body(uid, verb, |a| {
            a.visible = visible;
            a.visible_when = None;
            Ok(())
        })
    }

    /// Puts a body into a folder of its component's Bodies folder in the
    /// browser (mitcad#1802), or back into the Bodies folder itself with
    /// None: one undo step (`Move Body1 to Folder`) that recomputes
    /// nothing, none when nothing changes. The folder is a name: bodies
    /// with the same one share it; a folder no body names any more is
    /// gone.
    pub fn set_body_folder(
        &mut self,
        uid: BodyUid,
        folder: Option<&str>,
    ) -> Result<(), ModelError> {
        let folder = match folder.map(str::trim) {
            Some("") => return Err(invalid("the folder name is empty")),
            other => other.map(str::to_owned),
        };
        let mut attributes = self.body_attributes(uid);
        if self.body_shape(uid).is_none() {
            return Err(invalid(format!(
                "body {uid} does not exist at the timeline marker"
            )));
        }
        if attributes.folder == folder {
            return Ok(());
        }
        let label = match &folder {
            Some(name) => format!("Move {} to {name}", self.body_name(uid)),
            None => format!("Take {} out of its Folder", self.body_name(uid)),
        };
        // The last body at the marker out of a folder: the folder is gone, and
        // its place among the folders with it (mitcad#8211).
        let left = std::mem::replace(&mut attributes.folder, folder);
        let gone = left
            .zip(self.body_component(uid))
            .filter(|(left, component)| {
                !self.component_bodies(*component).iter().any(|other| {
                    *other != uid
                        && self
                            .state
                            .body_attributes
                            .get(other)
                            .is_some_and(|a| a.folder.as_ref() == Some(left))
                })
            });
        self.apply_with(|state| {
            if let Some((left, component)) = gone {
                state.drop_kept_folder(component, super::FolderListKind::Bodies, &left);
            }
            if attributes.is_default() {
                state.body_attributes.remove(&uid);
            } else {
                state.body_attributes.insert(uid, attributes);
            }
            Ok((label, (), false))
        })
    }

    /// Names bodies and puts them into folders of their components' Bodies
    /// folders at once (an import's names and folders, mitcad#1802): one
    /// undo step (`Name Bodies`) that recomputes nothing, none when nothing
    /// changes. Each entry is a body with the name it gets (None: it keeps
    /// its own) and the folder it goes into (None: it stays where it is).
    /// A name another body of its component has, or one given twice in a
    /// component, gets ` (2)`, ` (3)`, … (bodies of different components
    /// may share a name, as the file's do);
    /// bodies that are not at the marker are left out. Returns the names
    /// given, by body.
    pub fn name_bodies(
        &mut self,
        bodies: &[(BodyUid, Option<String>, Option<String>)],
    ) -> Result<Vec<(BodyUid, String)>, ModelError> {
        let names = super::display_names(&self.state, &self.result);
        let bodies: Vec<&(BodyUid, Option<String>, Option<String>)> = bodies
            .iter()
            .filter(|(uid, _, _)| self.body_shape(*uid).is_some())
            .collect();
        let renamed: std::collections::BTreeSet<BodyUid> = bodies
            .iter()
            .filter(|(_, name, _)| name.as_deref().is_some_and(|n| !n.trim().is_empty()))
            .map(|(uid, _, _)| *uid)
            .collect();
        // Unique within each component, as rename_body keeps them.
        let mut taken: std::collections::BTreeSet<(Option<ComponentUid>, String)> = names
            .iter()
            .filter(|(uid, _)| !renamed.contains(uid))
            .map(|(uid, name)| (self.body_component(*uid), name.clone()))
            .collect();
        let mut given = Vec::new();
        let mut attributes = Vec::new();
        for (uid, name, folder) in bodies {
            if let Some(name) = name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
                let component = self.body_component(*uid);
                let mut free = name.to_owned();
                let mut k = 2;
                while taken.contains(&(component, free.clone())) {
                    free = format!("{name} ({k})");
                    k += 1;
                }
                taken.insert((component, free.clone()));
                given.push((*uid, free));
            }
            if let Some(folder) = folder.as_deref().map(str::trim).filter(|f| !f.is_empty()) {
                let mut a = self.body_attributes(*uid);
                a.folder = Some(folder.to_owned());
                attributes.push((*uid, a));
            }
        }
        let changed = given.iter().any(|(uid, name)| {
            names.get(uid) != Some(name) || !self.state.body_names.contains_key(uid)
        }) || attributes
            .iter()
            .any(|(uid, a)| *a != self.body_attributes(*uid));
        if !changed {
            return Ok(given);
        }
        let named = given.clone();
        self.apply_with(|state| {
            for (uid, name) in named {
                state.body_names.insert(uid, name);
            }
            for (uid, a) in attributes {
                if a.is_default() {
                    state.body_attributes.remove(&uid);
                } else {
                    state.body_attributes.insert(uid, a);
                }
            }
            Ok(("Name Bodies".to_owned(), (), false))
        })?;
        Ok(given)
    }

    /// Makes a body transparent or opaque again at the timeline marker
    /// (mitcad#1093): one undo step (`Make Body1 Transparent`, `Make Body1
    /// Opaque`) that recomputes nothing, none when nothing changes. Its
    /// visibility, appearance and material stay as they are.
    pub fn set_body_transparent(
        &mut self,
        uid: BodyUid,
        transparent: bool,
    ) -> Result<(), ModelError> {
        if self.body_shape(uid).is_none() {
            return Err(invalid(format!(
                "body {uid} does not exist at the timeline marker"
            )));
        }
        let mut attributes = self.body_attributes(uid);
        if attributes.transparent == transparent {
            return Ok(());
        }
        attributes.transparent = transparent;
        let label = transparency_label(&self.body_name(uid), transparent);
        self.apply_with(|state| {
            if attributes.is_default() {
                state.body_attributes.remove(&uid);
            } else {
                state.body_attributes.insert(uid, attributes);
            }
            Ok((label, (), false))
        })
    }

    /// Sets a body's material by id (a built-in one or the document's), or
    /// back to its component's default with None; its appearance stays as
    /// it is (`set_body_material_with` can give it the material's,
    /// mitcad#640).
    pub fn set_body_material(
        &mut self,
        uid: BodyUid,
        material: Option<&str>,
    ) -> Result<(), ModelError> {
        self.set_body_material_with(uid, material, super::AppearanceChoice::Keep)
    }

    /// Sets a body's appearance by id, or back to its material's with None;
    /// an expression it followed (mitcad#800) is removed in the same undo
    /// step.
    pub fn set_body_appearance(
        &mut self,
        uid: BodyUid,
        appearance: Option<&str>,
    ) -> Result<(), ModelError> {
        self.change_body(uid, "Set Appearance of", |a| {
            if appearance.is_some_and(|id| id.trim().is_empty()) {
                return Err(invalid("the appearance id is empty"));
            }
            a.appearance = appearance.map(str::to_owned);
            a.appearance_expr = None;
            Ok(())
        })
    }

    /// Gives faces of a body an appearance by id, or with None takes their
    /// own away (they show the body's again): one undo step, which
    /// recomputes nothing, unless nothing changes. The faces are
    /// topological names of faces of the body at the marker, or those a look
    /// was assigned by (`face_look_entries.rs`).
    pub fn set_face_appearance(
        &mut self,
        uid: BodyUid,
        faces: &[String],
        appearance: Option<&str>,
    ) -> Result<(), ModelError> {
        self.set_face_appearance_with(uid, faces, appearance, FaceMaterial::Keep)
    }

    /// [`Document::set_face_appearance`] with the faces' filament material
    /// (mitcad#5758) in the same undo step: kept, cleared (the faces print
    /// in the body's material) or set to a material of the design or a
    /// built-in one. A material goes with an appearance of the face: taking
    /// the appearance away (`appearance` None) takes the material away
    /// too, and a material without an appearance is refused.
    pub fn set_face_appearance_with(
        &mut self,
        uid: BodyUid,
        faces: &[String],
        appearance: Option<&str>,
        material: FaceMaterial<'_>,
    ) -> Result<(), ModelError> {
        if faces.is_empty() {
            return Err(invalid("no faces are given"));
        }
        if appearance.is_some_and(|id| id.trim().is_empty()) {
            return Err(invalid("the appearance id is empty"));
        }
        if let FaceMaterial::Set(id) = material {
            if id.trim().is_empty() {
                return Err(invalid("the filament material id is empty"));
            }
            if appearance.is_none() {
                return Err(invalid(
                    "a face's filament material goes with an appearance of the face: give the \
                     appearance too",
                ));
            }
            if self.material(id).is_none() {
                return Err(invalid(format!("there is no material {id}")));
            }
        }
        let change = match appearance {
            Some(_) => FaceLookChange::Lay {
                plain: material == FaceMaterial::Clear,
            },
            None => FaceLookChange::Take,
        };
        let ClaimedFaces {
            mut attributes,
            names,
            given,
        } = self.claim_face_looks(uid, faces, change)?;
        for name in &names {
            match appearance {
                Some(id) => {
                    attributes
                        .face_appearances
                        .insert(name.clone(), id.to_owned());
                }
                None => {
                    attributes.face_appearances.remove(name);
                }
            }
            // A value set by hand ends the face's binding (mitcad#800).
            attributes.face_appearance_exprs.remove(name);
            match material {
                FaceMaterial::Keep => {}
                FaceMaterial::Clear => {
                    attributes.face_materials.remove(name);
                }
                FaceMaterial::Set(id) => {
                    attributes
                        .face_materials
                        .insert(name.clone(), id.to_owned());
                }
            }
        }
        attributes.retain_face_materials();
        let verb = if appearance.is_some() {
            format!("Set Appearance of {} of", faces_label(given))
        } else {
            format!("Clear Appearance of {} of", faces_label(given))
        };
        self.set_attributes(uid, &verb, attributes)
    }

    /// Takes the appearances of all faces of a body away, those that
    /// followed expressions too.
    pub fn clear_face_appearances(&mut self, uid: BodyUid) -> Result<(), ModelError> {
        if self.body_shape(uid).is_none() {
            return Err(invalid(format!(
                "body {uid} does not exist at the timeline marker"
            )));
        }
        let mut attributes = self.body_attributes(uid);
        attributes.face_appearances.clear();
        attributes.face_appearance_exprs.clear();
        // Their filament materials go with them (mitcad#5758).
        attributes.face_materials.clear();
        self.set_attributes(uid, "Clear Face Appearances of", attributes)
    }

    /// The face appearances of a body, each with the faces it applies to at
    /// the marker (by their names; see the module documentation for how a
    /// renamed face is found). A body that is not at the marker has its
    /// faces' appearances with no faces.
    ///
    /// The appearances that follow features' faces (mitcad#5754,
    /// `feature_appearances.rs`) come first, in the timeline's order, each
    /// with the faces of the body it paints (none listed that paints none):
    /// faces no face appearance of the body's own finds, each by the last
    /// such feature. The body's own follow, as assigned. One result for
    /// every reader, [`Document::face_appearance_indices`] too: where two
    /// would name a face, the later one is what it shows.
    pub fn face_appearances(&self, uid: BodyUid) -> Vec<FaceAppearance> {
        let Some(looks) = self.face_looks().body_face_looks(uid) else {
            return Vec::new();
        };
        // The faces' own filament materials (mitcad#5758).
        let materials = self
            .state
            .body_attributes
            .get(&uid)
            .map(|a| &a.face_materials);
        let linked = looks.linked.into_iter().map(|link| FaceAppearance {
            face: String::new(),
            appearance: link.appearance,
            faces: link.names,
            feature: Some(link.feature),
            material: None,
        });
        let own = looks.own.into_iter().map(|own| FaceAppearance {
            material: materials.and_then(|m| m.get(&own.face)).cloned(),
            face: own.face,
            appearance: own.appearance,
            faces: own.found.into_iter().map(|(_, name)| name).collect(),
            feature: None,
        });
        linked.chain(own).collect()
    }

    /// The faces of a body's shape that show an appearance other than the
    /// body's, by their index in [`Kernel::faces`]' order: (appearance id,
    /// face indices), a later entry being what a face shows. First, by
    /// appearance, the faces that show the appearance of a face they came
    /// from (Keep Appearances, mitcad#5759, [`Document::kept_face_looks`]),
    /// then those that have appearances of their own or of a feature they
    /// follow (`face_looks.rs`).
    pub(crate) fn face_appearance_indices(&self, uid: BodyUid) -> Vec<(String, Vec<usize>)> {
        self.face_looks().face_appearance_indices(uid)
    }

    /// The faces of a body's shape that have filament materials of their
    /// own (mitcad#5758), by their index in [`Kernel::faces`]' order:
    /// (material id, face indices) per face appearance of the body's own
    /// that has a material and finds faces, those faces as
    /// [`Document::face_appearance_indices`] finds them.
    pub(crate) fn face_material_indices(&self, uid: BodyUid) -> Vec<(String, Vec<usize>)> {
        let Some(materials) = self
            .state
            .body_attributes
            .get(&uid)
            .map(|a| &a.face_materials)
            .filter(|m| !m.is_empty())
        else {
            return Vec::new();
        };
        let Some(looks) = self.face_looks().body_face_looks(uid) else {
            return Vec::new();
        };
        looks
            .own
            .into_iter()
            .filter_map(|own| {
                let material = materials.get(&own.face)?;
                let found: Vec<usize> = own.found.into_iter().map(|(i, _)| i).collect();
                (!found.is_empty()).then(|| (material.clone(), found))
            })
            .collect()
    }

    /// Sets a body's attributes as one undo step that recomputes nothing
    /// (none when they do not change).
    pub(super) fn set_attributes(
        &mut self,
        uid: BodyUid,
        verb: &str,
        attributes: BodyAttributes,
    ) -> Result<(), ModelError> {
        self.set_attributes_with(uid, verb, attributes, false)
    }

    /// Like [`Document::set_attributes`]; with `recompute` the features
    /// that read the attributes are evaluated again (print-shaped holes read
    /// the print bed face, mitcad#1515).
    pub(super) fn set_attributes_with(
        &mut self,
        uid: BodyUid,
        verb: &str,
        attributes: BodyAttributes,
        recompute: bool,
    ) -> Result<(), ModelError> {
        if attributes == self.body_attributes(uid) {
            return Ok(());
        }
        let label = format!("{verb} {}", self.body_name(uid));
        self.apply_with(|state| {
            if attributes.is_default() {
                state.body_attributes.remove(&uid);
            } else {
                state.body_attributes.insert(uid, attributes);
            }
            Ok((label, (), recompute))
        })
    }

    /// Changes the attributes of a body that exists at the marker; an
    /// unchanged value adds no undo step.
    fn change_body(
        &mut self,
        uid: BodyUid,
        verb: &str,
        change: impl FnOnce(&mut BodyAttributes) -> Result<(), ModelError>,
    ) -> Result<(), ModelError> {
        if self.body_shape(uid).is_none() {
            return Err(invalid(format!(
                "body {uid} does not exist at the timeline marker"
            )));
        }
        let mut attributes = self.body_attributes(uid);
        change(&mut attributes)?;
        if attributes == self.body_attributes(uid) {
            return Ok(());
        }
        let label = format!("{verb} {}", self.body_name(uid));
        self.apply(|state| {
            if attributes.is_default() {
                state.body_attributes.remove(&uid);
            } else {
                state.body_attributes.insert(uid, attributes);
            }
            Ok((label, ()))
        })
    }
}

/// The undo label of a change of transparency (mitcad#1093): `Make Body1
/// Transparent`, `Make Bracket:1 Opaque`.
pub(super) fn transparency_label(name: &str, transparent: bool) -> String {
    let state = if transparent { "Transparent" } else { "Opaque" };
    format!("Make {name} {state}")
}

/// `Face` or `3 Faces`, for undo labels.
pub(super) fn faces_label(count: usize) -> String {
    if count == 1 {
        "Face".to_owned()
    } else {
        format!("{count} Faces")
    }
}

/// A name of each face that `reference` finds: those it names (all pieces
/// without `#k`), else those of the same feature and role whose key has most
/// in common with it.
pub(super) fn faces_named(finder: &FaceFinder<'_, '_>, reference: &FaceName) -> Vec<String> {
    finder
        .found(reference)
        .into_iter()
        .map(|(_, name)| name.to_string())
        .collect()
}
