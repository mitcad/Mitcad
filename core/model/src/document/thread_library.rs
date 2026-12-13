// SPDX-License-Identifier: MIT
//! Thread libraries in a design (mitcad#4520, `thread_library.rs`): the
//! sizes a design's threads and tapped holes were chosen from, their
//! updates and conflicts, and the Thread Library window's operations on the
//! list files, each one undo step that writes the files back.
//!
//! - **Choosing** a library size makes the feature a named custom thread
//!   (part A, mitcad#4503) with the size's values and its origin
//!   ([`ThreadOrigin`]: place, id, version); the feature never reads the
//!   library to rebuild.
//! - **Detaching**: an edit that changes the basis, the major diameter, the
//!   pitch or the designation takes the origin away ([`settle_origin`]);
//!   the same values in other units, the class, the hand, the starts and
//!   the other options do not, and an edit that does not name the origin
//!   keeps it.
//! - **Updates**: a newer version at the origin's place and id is offered
//!   ([`Document::thread_updates`]) and taken only on request, for chosen
//!   uses or all, as one undo step; if one chosen use would fail, none
//!   changes. "Keep these" is remembered per version.
//! - **Conflicts**: a library size whose version a design's copy has with
//!   other values cannot be chosen or taken.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::library_items::{FileWrite, write_atomic};
use super::{DocState, Document, ModelError, invalid};
use crate::features::thread::{ThreadOrigin, custom_size_mut, custom_size_of};
use crate::features::thread_table::{ThreadBasis, ThreadStandard};
use crate::features::{FeatureDef, ValueInput};
use crate::ids::FeatureUid;
use crate::kernel::Kernel;
use crate::notice::said;
use crate::parameters::{ParamId, Parameters};
use crate::thread_library::{
    ClashChoice, ImportPlan, LibrarySize, Major, OfferedSize, Pitch, PlaceLibrary, SizeChoice,
    SizeContent, ThreadFolders, ThreadLibrary, ThreadList, ThreadPlace, built_in_content,
    check_list_name, list_text, load_place, new_id, new_list_file, parse_list, plan_import,
    seen_versions, valid_id,
};

/// A design's copy of a library size: a thread or a tapped hole with an
/// origin.
#[derive(Debug, Clone, PartialEq)]
pub struct ThreadCopy {
    pub uid: FeatureUid,
    pub name: String,
    pub origin: ThreadOrigin,
    /// Its values now; none when its values cannot be read.
    pub content: Option<SizeContent>,
}

/// A newer version of a use's library size.
#[derive(Debug, Clone, PartialEq)]
pub struct ThreadUpdate {
    pub copy: ThreadCopy,
    pub offered: OfferedSize,
}

/// What a command of the Thread Library window wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadLibraryWrite {
    pub place: ThreadPlace,
    /// The list's name and file.
    pub list: String,
    pub file: PathBuf,
    /// The size written, with its version.
    pub size: Option<(String, u32)>,
}

/// The fields of a size a command gives (new or changed).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SizeFields {
    /// A new size's own id (else a new one), or an edited size's new id.
    #[serde(default)]
    pub id: Option<String>,
    /// A version given by hand (correcting a conflict).
    #[serde(default)]
    pub version: Option<u32>,
    #[serde(default)]
    pub basis: Option<ThreadBasis>,
    #[serde(default)]
    pub designation: Option<String>,
    #[serde(default)]
    pub major: Option<Major>,
    #[serde(default)]
    pub pitch: Option<Pitch>,
}

/// What Duplicate copies: a library size or a built-in one.
#[derive(Debug, Clone, PartialEq)]
pub enum DuplicateSource {
    Library {
        place: ThreadPlace,
        id: String,
    },
    BuiltIn {
        standard: ThreadStandard,
        designation: String,
    },
}

/// A custom size's content and origin in a definition, its values read
/// from the parameters.
pub(crate) fn custom_content(
    def: &FeatureDef,
    params: &Parameters,
) -> Option<(Option<ThreadOrigin>, SizeContent)> {
    let custom = custom_size_of(def)?;
    let major = params.value(custom.major)?;
    let pitch = params.value(custom.pitch)?;
    Some((
        custom.origin.clone(),
        SizeContent::new(custom.basis, &custom.designation, major, pitch),
    ))
}

/// Settles a thread's origin after an edit (mitcad#4520, item 6): `old` is
/// the size and origin before. A change of the basis, the resolved major
/// diameter or pitch or the designation detaches it from its library size
/// (the origin goes); an edit that does not name the origin and changes
/// none of these keeps it; a new origin (another size chosen) stays.
pub(crate) fn settle_origin(
    old: Option<&(Option<ThreadOrigin>, SizeContent)>,
    resolved: &mut FeatureDef,
    params: &Parameters,
) {
    let Some(old) = old else {
        return;
    };
    let Some((_, content)) = custom_content(resolved, params) else {
        return;
    };
    let Some(custom) = custom_size_mut(resolved) else {
        return;
    };
    let same = old.1.same(&content);
    match (&old.0, &custom.origin) {
        (Some(before), None) if same => custom.origin = Some(before.clone()),
        (Some(before), Some(now)) if before.same_size(now) && !same => custom.origin = None,
        _ => {}
    }
}

/// The text of a design copy's values, for messages.
fn values_text(content: &SizeContent) -> String {
    format!(
        "{} (major diameter {} mm, pitch {} mm)",
        content.designation, content.major, content.pitch
    )
}

/// Checks that a list the window showed is still the file's content.
fn check_stamp(list: &ThreadList, stamp: Option<&str>) -> Result<(), ModelError> {
    match stamp {
        Some(stamp) if stamp != list.stamp => Err(invalid(
            "the thread list was changed outside MitCad since it was shown: refresh the Thread \
             Library and try again",
        )),
        _ => Ok(()),
    }
}

/// A place's list by name.
fn list_of<'a>(library: &'a PlaceLibrary, name: &str) -> Result<&'a ThreadList, ModelError> {
    library.list(name).ok_or_else(|| {
        invalid(said(
            format!("{} has no such thread list", library.place.title()),
            format!(
                "{} has no thread list “{}”",
                library.place.title(),
                name.trim()
            ),
        ))
    })
}

/// A place's size by id, with its list.
fn size_of<'a>(
    library: &'a PlaceLibrary,
    id: &str,
) -> Result<(&'a ThreadList, &'a LibrarySize), ModelError> {
    library.find(id).ok_or_else(|| {
        invalid(said(
            format!("{} has no such thread size", library.place.title()),
            format!("{} has no thread size {id}", library.place.title()),
        ))
    })
}

/// `designation`, else `designation (2)`, ... the first the list does not
/// have.
fn free_designation(sizes: &[LibrarySize], designation: &str) -> String {
    let taken = |d: &str| sizes.iter().any(|s| s.designation == d);
    if !taken(designation) {
        return designation.to_owned();
    }
    (2..)
        .map(|n| format!("{designation} ({n})"))
        .find(|d| !taken(d))
        .expect("a free designation")
}

/// Refuses a designation another size of the list has.
fn check_unique_designation(
    sizes: &[LibrarySize],
    size: &LibrarySize,
    except: Option<&str>,
) -> Result<(), ModelError> {
    if sizes
        .iter()
        .any(|s| Some(s.id.as_str()) != except && s.designation == size.designation)
    {
        return Err(invalid(said(
            "another size of the list has this designation: a designation is unique within its \
             list",
            format!(
                "the list has a size designated {} already",
                size.designation
            ),
        )));
    }
    Ok(())
}

impl<K: Kernel> Document<K> {
    /// The design's copies of library sizes: its threads and tapped holes
    /// with an origin, in timeline order.
    pub fn thread_copies(&self) -> Vec<ThreadCopy> {
        let params = self.parameters();
        self.features()
            .filter_map(|entry| {
                let custom = custom_size_of(&entry.def)?;
                let origin = custom.origin.clone()?;
                let content = custom_content(&entry.def, params).map(|(_, c)| c);
                Some(ThreadCopy {
                    uid: entry.uid,
                    name: entry.name.clone(),
                    origin,
                    content,
                })
            })
            .collect()
    }

    /// A custom thread's or a custom tapped hole's size as it is evaluated
    /// (Save as Size…, item 9): its basis, designation, major diameter and
    /// pitch in mm.
    pub fn custom_thread_content(&self, uid: FeatureUid) -> Result<SizeContent, ModelError> {
        let entry = self.feature(uid).ok_or(ModelError::NoSuchFeature(uid))?;
        custom_content(&entry.def, self.parameters())
            .map(|(_, content)| content)
            .ok_or_else(|| invalid("only a custom thread can be saved as a library size"))
    }

    /// The thread libraries of these folders, with the sizes whose version
    /// the design has with other values marked conflicting.
    pub fn thread_library(&self, folders: &ThreadFolders) -> ThreadLibrary {
        let mut library = ThreadLibrary::load(folders);
        for copy in self.thread_copies() {
            let (Ok(place), Some(content)) =
                (ThreadPlace::parse(&copy.origin.library), &copy.content)
            else {
                continue;
            };
            let found = library
                .place(place)
                .find(&copy.origin.id)
                .filter(|(_, s)| s.version == copy.origin.version)
                .map(|(_, s)| s.content());
            if let Some(there) = found
                && !there.same(content)
            {
                library.mark_conflict(
                    place,
                    &copy.origin.id,
                    format!(
                        "the design's copy of the same id and version has other values ({}): \
                         correct the size's id or version",
                        values_text(content)
                    ),
                );
            }
        }
        library
    }

    /// The custom size a command's choice of a library size gives
    /// (mitcad#4520, item 5): the size's values, its basis and designation,
    /// and its origin.
    pub fn library_thread_size(
        &self,
        folders: &ThreadFolders,
        choice: &SizeChoice,
    ) -> Result<(OfferedSize, ThreadOrigin), ModelError> {
        let library = self.thread_library(folders);
        let found = library.choose(choice).map_err(invalid)?;
        let origin = ThreadOrigin {
            library: found.place.id().to_owned(),
            id: found.size.id.clone(),
            version: found.size.version,
            declined: None,
        };
        Ok((found, origin))
    }

    /// The uses whose library size has a newer version at their origin's
    /// place and id (mitcad#4520, item 7), except a version the design
    /// kept its own values over, and conflicting sizes.
    pub fn thread_updates(&self, library: &ThreadLibrary) -> Vec<ThreadUpdate> {
        self.thread_copies()
            .into_iter()
            .filter_map(|copy| {
                let place = ThreadPlace::parse(&copy.origin.library).ok()?;
                let offered = library.offered(place, &copy.origin.id)?;
                (offered.size.version > copy.origin.version
                    && copy.origin.declined != Some(offered.size.version)
                    && offered.conflict.is_none())
                .then_some(ThreadUpdate { copy, offered })
            })
            .collect()
    }

    /// The updates of `uses` (all offered when none): each named use must
    /// have one.
    fn chosen_updates(
        &self,
        library: &ThreadLibrary,
        uses: Option<&[FeatureUid]>,
    ) -> Result<Vec<ThreadUpdate>, ModelError> {
        let updates = self.thread_updates(library);
        let Some(uses) = uses else {
            if updates.is_empty() {
                return Err(invalid("no thread of the design has a newer library size"));
            }
            return Ok(updates);
        };
        uses.iter()
            .map(|uid| {
                updates
                    .iter()
                    .find(|u| u.copy.uid == *uid)
                    .cloned()
                    .ok_or_else(|| {
                        invalid(said(
                            "a chosen thread has no newer library size to take",
                            format!("{uid} has no newer library size to take"),
                        ))
                    })
            })
            .collect()
    }

    /// Takes the newer library sizes of `uses` (all offered when none;
    /// mitcad#4520, item 7) as one undo step: only the size's own fields
    /// change (basis, designation, major diameter, pitch, the origin's
    /// version). Every chosen use is checked first; if one would fail,
    /// none changes. Returns the uses updated.
    pub fn update_thread_uses(
        &mut self,
        library: &ThreadLibrary,
        uses: Option<&[FeatureUid]>,
    ) -> Result<Vec<FeatureUid>, ModelError> {
        let updates = self.chosen_updates(library, uses)?;
        let mut defs = Vec::new();
        for update in &updates {
            let size = &update.offered.size;
            size.data().map_err(|e| {
                invalid(said(
                    format!("the newer library size cannot be taken: {e}"),
                    format!(
                        "{}: the newer library size cannot be taken: {e}",
                        update.copy.name
                    ),
                ))
            })?;
            let def = self.update_def(update.copy.uid, Some(size), |origin| {
                origin.version = size.version;
                origin.declined = None;
            })?;
            defs.push((update.copy.uid, def));
        }
        let uids: Vec<FeatureUid> = updates.iter().map(|u| u.copy.uid).collect();
        let failed_before: Vec<FeatureUid> = uids
            .iter()
            .copied()
            .filter(|uid| self.status(*uid).is_some_and(|s| s.error().is_some()))
            .collect();
        let label = if uids.len() == 1 {
            "Update Thread Size from Library".to_owned()
        } else {
            "Update Thread Sizes from Library".to_owned()
        };
        let checked = uids.clone();
        self.apply_checked(
            move |state: &mut DocState| {
                for (uid, def) in &defs {
                    state.edit_feature(*uid, def)?;
                }
                Ok((label, ()))
            },
            move |state, result| {
                for r in &result.results {
                    if checked.contains(&r.uid)
                        && !failed_before.contains(&r.uid)
                        && let Some(error) = r.status.error()
                    {
                        let name = state
                            .features
                            .iter()
                            .find(|f| f.uid == r.uid)
                            .map(|f| f.name.clone())
                            .unwrap_or_default();
                        return Err(invalid(said(
                            format!(
                                "a thread would fail with the newer library size, so none was \
                                 updated: {error}"
                            ),
                            format!(
                                "{name} would fail with the newer library size, so none was \
                                 updated: {error}"
                            ),
                        )));
                    }
                }
                Ok(())
            },
        )?;
        Ok(uids)
    }

    /// Keeps the design's own values over the newer library sizes of
    /// `uses` ("Keep these", all offered when none): each remembers the
    /// version it declined, which is not offered again. One undo step.
    pub fn keep_thread_uses(
        &mut self,
        library: &ThreadLibrary,
        uses: Option<&[FeatureUid]>,
    ) -> Result<Vec<FeatureUid>, ModelError> {
        let updates = self.chosen_updates(library, uses)?;
        let mut defs = Vec::new();
        for update in &updates {
            let version = update.offered.size.version;
            let def = self.update_def(update.copy.uid, None, |origin| {
                origin.declined = Some(version);
            })?;
            defs.push((update.copy.uid, def));
        }
        let uids: Vec<FeatureUid> = updates.iter().map(|u| u.copy.uid).collect();
        self.apply(move |state: &mut DocState| {
            for (uid, def) in &defs {
                state.edit_feature(*uid, def)?;
            }
            Ok(("Keep Thread Sizes".to_owned(), ()))
        })?;
        Ok(uids)
    }

    /// A use's definition as a command gives it, with the size's fields of
    /// `size` (none: its own values kept) and its origin changed by
    /// `origin`.
    fn update_def(
        &self,
        uid: FeatureUid,
        size: Option<&LibrarySize>,
        origin: impl FnOnce(&mut ThreadOrigin),
    ) -> Result<FeatureDef<ValueInput>, ModelError> {
        let entry = self.feature(uid).ok_or(ModelError::NoSuchFeature(uid))?;
        let params = self.parameters();
        let mut def = entry
            .def
            .map_params(&mut |_, id: &ParamId| Ok::<_, ()>(ValueInput::Name(params.name(*id))))
            .map_err(|_| invalid("the thread's values could not be read"))?;
        let custom = custom_size_mut(&mut def)
            .ok_or_else(|| invalid("the feature is not a custom thread"))?;
        if let Some(size) = size {
            custom.major = ValueInput::Number(size.major_mm());
            custom.pitch = ValueInput::Number(size.pitch_mm());
            custom.basis = size.basis;
            custom.designation = size.designation.clone();
        }
        let mut changed = custom
            .origin
            .clone()
            .ok_or_else(|| invalid("the thread came from no thread library"))?;
        origin(&mut changed);
        custom.origin = Some(changed);
        Ok(def)
    }

    // The Thread Library window's operations (mitcad#4520, item 10).

    /// Writes list files (None: removes the file) as one undo step named
    /// `label` that writes them back; the design does not change.
    fn write_thread_lists(
        &mut self,
        label: String,
        writes: Vec<(PathBuf, Option<String>)>,
    ) -> Result<(), ModelError> {
        let files = writes
            .into_iter()
            .map(|(path, text)| FileWrite::new(path, text.map(String::into_bytes)))
            .collect();
        self.with_files(label, files, |_| Ok(()))
    }

    /// The place's library as its folder holds it now, and the folder.
    fn thread_place(
        &self,
        folders: &ThreadFolders,
        place: ThreadPlace,
    ) -> Result<(PlaceLibrary, PathBuf), ModelError> {
        let folder = folders.folder(place).map_err(invalid)?.to_path_buf();
        Ok((load_place(place, Some(&folder)), folder))
    }

    /// New List: an empty list named `name` in a place.
    pub fn new_thread_list(
        &mut self,
        folders: &ThreadFolders,
        place: ThreadPlace,
        name: &str,
    ) -> Result<ThreadLibraryWrite, ModelError> {
        check_list_name(name).map_err(invalid)?;
        let (library, folder) = self.thread_place(folders, place)?;
        if library.list(name).is_some() {
            return Err(invalid(format!(
                "{} has a thread list of that name already",
                place.title()
            )));
        }
        let file = new_list_file(&folder, name);
        let text = list_text(name, &[]);
        self.write_thread_lists(
            format!("New Thread List {}", name.trim()),
            vec![(file.clone(), Some(text))],
        )?;
        Ok(ThreadLibraryWrite {
            place,
            list: name.trim().to_owned(),
            file,
            size: None,
        })
    }

    /// Renames a list: its file stays and no version changes.
    pub fn rename_thread_list(
        &mut self,
        folders: &ThreadFolders,
        place: ThreadPlace,
        list: &str,
        name: &str,
        stamp: Option<&str>,
    ) -> Result<ThreadLibraryWrite, ModelError> {
        check_list_name(name).map_err(invalid)?;
        let (library, _) = self.thread_place(folders, place)?;
        let found = list_of(&library, list)?;
        check_stamp(found, stamp)?;
        if found.name != name.trim() && library.list(name).is_some() {
            return Err(invalid(format!(
                "{} has a thread list of that name already",
                place.title()
            )));
        }
        let text = list_text(name, &found.sizes);
        let file = found.file.clone();
        self.write_thread_lists(
            format!("Rename Thread List {}", name.trim()),
            vec![(file.clone(), Some(text))],
        )?;
        Ok(ThreadLibraryWrite {
            place,
            list: name.trim().to_owned(),
            file,
            size: None,
        })
    }

    /// Deletes a list and its file; designs keep their copies of its sizes.
    pub fn delete_thread_list(
        &mut self,
        folders: &ThreadFolders,
        place: ThreadPlace,
        list: &str,
        stamp: Option<&str>,
    ) -> Result<ThreadLibraryWrite, ModelError> {
        let (library, _) = self.thread_place(folders, place)?;
        let found = list_of(&library, list)?;
        check_stamp(found, stamp)?;
        let file = found.file.clone();
        let name = found.name.clone();
        self.write_thread_lists(
            format!("Delete Thread List {name}"),
            vec![(file.clone(), None)],
        )?;
        Ok(ThreadLibraryWrite {
            place,
            list: name,
            file,
            size: None,
        })
    }

    /// Writes `size` into the list `list` of `place` (made when the place
    /// has none of that name), after the place's other sizes are checked
    /// for its id.
    fn put_thread_size(
        &mut self,
        folders: &ThreadFolders,
        place: ThreadPlace,
        list: &str,
        size: LibrarySize,
        stamp: Option<&str>,
        label: String,
    ) -> Result<ThreadLibraryWrite, ModelError> {
        size.check().map_err(invalid)?;
        let (library, folder) = self.thread_place(folders, place)?;
        if library.find(&size.id).is_some() {
            return Err(invalid(said(
                format!(
                    "{} has a thread size of that id already: an id is unique within its place",
                    place.title()
                ),
                format!("{} has a thread size {} already", place.title(), size.id),
            )));
        }
        let (name, file, mut sizes) = match library.list(list) {
            Some(found) => {
                check_stamp(found, stamp)?;
                (found.name.clone(), found.file.clone(), found.sizes.clone())
            }
            None => {
                check_list_name(list).map_err(invalid)?;
                (
                    list.trim().to_owned(),
                    new_list_file(&folder, list),
                    Vec::new(),
                )
            }
        };
        check_unique_designation(&sizes, &size, None)?;
        let written = (size.id.clone(), size.version);
        sizes.push(size);
        let text = list_text(&name, &sizes);
        self.write_thread_lists(label, vec![(file.clone(), Some(text))])?;
        Ok(ThreadLibraryWrite {
            place,
            list: name,
            file,
            size: Some(written),
        })
    }

    /// New Size (and Save as Size…, item 9): a size of the given fields in
    /// a list (made when the place has none of that name); its id the given
    /// one or a new one, version 1 unless given.
    pub fn new_thread_size(
        &mut self,
        folders: &ThreadFolders,
        place: ThreadPlace,
        list: &str,
        fields: &SizeFields,
        stamp: Option<&str>,
    ) -> Result<ThreadLibraryWrite, ModelError> {
        let (Some(designation), Some(major), Some(pitch)) =
            (&fields.designation, fields.major, fields.pitch)
        else {
            return Err(invalid(
                "a thread size needs its designation, major diameter and pitch",
            ));
        };
        let (library, _) = self.thread_place(folders, place)?;
        let id = match &fields.id {
            Some(id) => id.trim().to_owned(),
            None => new_id(|id| library.find(id).is_some()),
        };
        let size = LibrarySize {
            id,
            version: fields.version.unwrap_or(1),
            basis: fields.basis.unwrap_or_default(),
            designation: designation.trim().to_owned(),
            major,
            pitch,
        };
        let label = format!("New Thread Size {}", size.designation);
        self.put_thread_size(folders, place, list, size, stamp, label)
    }

    /// Edit: changes the fields given of the size `id`. A change of its
    /// content raises its version once (past versions seen with other
    /// values); a version given replaces it; an unchanged size writes
    /// nothing.
    pub fn edit_thread_size(
        &mut self,
        folders: &ThreadFolders,
        place: ThreadPlace,
        id: &str,
        fields: &SizeFields,
        stamp: Option<&str>,
    ) -> Result<ThreadLibraryWrite, ModelError> {
        let (library, folder) = self.thread_place(folders, place)?;
        let (list, old) = size_of(&library, id)?;
        check_stamp(list, stamp)?;
        let mut size = old.clone();
        if let Some(new) = &fields.id {
            let new = new.trim();
            if new != old.id {
                if !valid_id(new) {
                    return Err(invalid("that is no valid thread size id"));
                }
                if library.find(new).is_some() {
                    return Err(invalid(format!(
                        "{} has a thread size of that id already",
                        place.title()
                    )));
                }
                size.id = new.to_owned();
            }
        }
        if let Some(basis) = fields.basis {
            size.basis = basis;
        }
        if let Some(designation) = &fields.designation {
            size.designation = designation.trim().to_owned();
        }
        if let Some(major) = fields.major {
            size.major = major;
        }
        if let Some(pitch) = fields.pitch {
            size.pitch = pitch;
        }
        let content_changed = !size.content().same(&old.content())
            || size.major != old.major
            || size.pitch != old.pitch;
        match fields.version {
            Some(version) => size.version = version,
            None if content_changed && size.id == old.id => {
                let mut version = old.version + 1;
                let content = size.content();
                let seen = seen_versions(&folder, &size.id);
                while seen.iter().any(|(v, c)| *v == version && !c.same(&content)) {
                    version += 1;
                }
                size.version = version;
            }
            None => {}
        }
        size.check().map_err(invalid)?;
        let mut sizes = list.sizes.clone();
        check_unique_designation(&sizes, &size, Some(&old.id))?;
        let file = list.file.clone();
        let name = list.name.clone();
        if size == *old {
            return Ok(ThreadLibraryWrite {
                place,
                list: name,
                file,
                size: Some((size.id, size.version)),
            });
        }
        if let Some(slot) = sizes.iter_mut().find(|s| s.id == old.id) {
            *slot = size.clone();
        }
        let text = list_text(&name, &sizes);
        self.write_thread_lists(
            format!("Edit Thread Size {}", size.designation),
            vec![(file.clone(), Some(text))],
        )?;
        Ok(ThreadLibraryWrite {
            place,
            list: name,
            file,
            size: Some((size.id, size.version)),
        })
    }

    /// Deletes the size `id`; designs keep their copies.
    pub fn delete_thread_size(
        &mut self,
        folders: &ThreadFolders,
        place: ThreadPlace,
        id: &str,
        stamp: Option<&str>,
    ) -> Result<ThreadLibraryWrite, ModelError> {
        let (library, _) = self.thread_place(folders, place)?;
        let (list, old) = size_of(&library, id)?;
        check_stamp(list, stamp)?;
        let sizes: Vec<LibrarySize> = list
            .sizes
            .iter()
            .filter(|s| s.id != old.id)
            .cloned()
            .collect();
        let text = list_text(&list.name, &sizes);
        let file = list.file.clone();
        let name = list.name.clone();
        let written = (old.id.clone(), old.version);
        self.write_thread_lists(
            format!("Delete Thread Size {}", old.designation),
            vec![(file.clone(), Some(text))],
        )?;
        Ok(ThreadLibraryWrite {
            place,
            list: name,
            file,
            size: Some(written),
        })
    }

    /// Duplicate: a copy of a library size or of a built-in size (straight,
    /// single-start, of one of the four bases) under a new id, version 1,
    /// into `list` of `place`.
    pub fn duplicate_thread_size(
        &mut self,
        folders: &ThreadFolders,
        source: &DuplicateSource,
        place: ThreadPlace,
        list: &str,
    ) -> Result<ThreadLibraryWrite, ModelError> {
        let (basis, designation, major, pitch) = match source {
            DuplicateSource::Library { place, id } => {
                let (library, _) = self.thread_place(folders, *place)?;
                let (_, size) = size_of(&library, id)?;
                (size.basis, size.designation.clone(), size.major, size.pitch)
            }
            DuplicateSource::BuiltIn {
                standard,
                designation,
            } => built_in_content(*standard, designation).map_err(invalid)?,
        };
        let (target, _) = self.thread_place(folders, place)?;
        let sizes = target
            .list(list)
            .map(|l| l.sizes.clone())
            .unwrap_or_default();
        let size = LibrarySize {
            id: new_id(|id| target.find(id).is_some()),
            version: 1,
            basis,
            designation: free_designation(&sizes, &designation),
            major,
            pitch,
        };
        let label = format!("Duplicate Thread Size {designation}");
        self.put_thread_size(folders, place, list, size, None, label)
    }

    /// Copy to another place: the size with its id, version and values
    /// into `list` of `to` (made when it has none of that name). The place
    /// must not have the id.
    pub fn copy_thread_size(
        &mut self,
        folders: &ThreadFolders,
        from: ThreadPlace,
        id: &str,
        to: ThreadPlace,
        list: &str,
    ) -> Result<ThreadLibraryWrite, ModelError> {
        if from == to {
            return Err(invalid("copy the size to the other place"));
        }
        let (library, _) = self.thread_place(folders, from)?;
        let (_, size) = size_of(&library, id)?;
        let label = format!("Copy Thread Size {}", size.designation);
        let size = size.clone();
        self.put_thread_size(folders, to, list, size, None, label)
    }

    /// Import List… (mitcad#4520, item 11): the list file at `path` read
    /// into `place`, checked whole first; clashing ids by `choice`. All or
    /// nothing, one undo step. The source file is not changed.
    pub fn import_thread_list(
        &mut self,
        folders: &ThreadFolders,
        place: ThreadPlace,
        path: &Path,
        choice: Option<ClashChoice>,
    ) -> Result<ImportPlan, ModelError> {
        let plan = self.plan_thread_import(folders, place, path, choice)?;
        if plan.writes.is_empty() {
            return Ok(plan);
        }
        let name = plan
            .new_list
            .clone()
            .unwrap_or_else(|| "Thread Sizes".to_owned());
        let writes = plan
            .writes
            .iter()
            .map(|(p, t)| (p.clone(), Some(t.clone())))
            .collect();
        self.write_thread_lists(format!("Import Thread List {name}"), writes)?;
        Ok(plan)
    }

    /// What [`Document::import_thread_list`] would do, writing nothing.
    pub fn plan_thread_import(
        &self,
        folders: &ThreadFolders,
        place: ThreadPlace,
        path: &Path,
        choice: Option<ClashChoice>,
    ) -> Result<ImportPlan, ModelError> {
        let (library, folder) = self.thread_place(folders, place)?;
        let data =
            std::fs::read(path).map_err(|e| invalid(format!("the file could not be read: {e}")))?;
        let copies = self.thread_copies();
        let known = |id: &str| -> Vec<(u32, SizeContent)> {
            copies
                .iter()
                .filter(|c| c.origin.library == place.id() && c.origin.id == id)
                .filter_map(|c| Some((c.origin.version, c.content.clone()?)))
                .collect()
        };
        plan_import(&library, &folder, path, &data, choice, &known).map_err(invalid)
    }
}

/// Export List… (mitcad#4520, item 11): the list's file as stored, written
/// to `path` (whole or not at all).
pub fn export_thread_list(
    folders: &ThreadFolders,
    place: ThreadPlace,
    list: &str,
    path: &Path,
) -> Result<PathBuf, ModelError> {
    let folder = folders.folder(place).map_err(invalid)?;
    let library = load_place(place, Some(folder));
    let found = list_of(&library, list)?;
    let data = std::fs::read(&found.file)
        .map_err(|e| invalid(format!("the list could not be read: {e}")))?;
    parse_list(&found.file, &data).map_err(|p| invalid(p.text()))?;
    write_atomic(path, &data)
        .map_err(|e| invalid(format!("the file could not be written: {e}")))?;
    Ok(path.to_path_buf())
}
