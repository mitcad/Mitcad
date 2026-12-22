// SPDX-License-Identifier: MIT
//! The materials and appearances of a linked design's bodies (mitcad#1921).
//!
//! A component inserted linked, from a library or a file, holds the
//! design's shown bodies in a base feature. Each of those bodies is made
//! of the material its source design gives it (the body's own, else the
//! nearest component's default up its path there, else the source's
//! root's) and shows the appearance it has there (its own, else the
//! appearance of the component whose default material it takes):
//!
//! - a built-in material, or a library appearance, by its id;
//! - a material of the source design's own (one made there, or brought
//!   from a material library with its `reference`) is copied into the
//!   design once, and found again by its name and density (a numbered
//!   copy's name, `Oak (2)`, counts) or by its reference for every further
//!   body that names it, as a library part's material is (mitcad#1817);
//! - an appearance of the source design's own is copied likewise, its
//!   images read from where the source has them, and found again when an
//!   equal one is there.
//!
//! The base body records what its source gave it (`BaseBody::material`,
//! `BaseBody::appearance`). When the link is read again (`update_links`,
//! `update_link`, another version or row of a library part), a body whose
//! material is still the one its source gave takes the source's new one;
//! a material set on the inserted body by hand, or by a material binding,
//! stays. Appearances follow the same rule. A body whose source gives no
//! material gets none of its own: it is made of the design's default
//! material where the design names one (`MaterialSource::Component`), and
//! of no material otherwise (mitcad#1817: never a silent steel).
//!
//! A body the source design made from another one (mitcad#3103: a
//! pattern's or a mirror's copy, a copy of Move/Copy, a piece of a split)
//! and that has no material or appearance of its own shows the one of the
//! body it was made from there; linked, it is given that one too
//! (mitcad#3623), read from the evaluated source as the frozen base
//! feature no longer knows where its body came from. Its own, where it
//! has one, comes first, as in the source.
//!
//! A copy of a design (`"link": false`) brings the materials with its
//! bodies and components as every copy does (`copy.rs`).
//!
//! A component linked with options (mitcad#801) is made by a derived part
//! whose bodies the source design makes at evaluation time (mitcad#1923).
//! Its bodies take what the source in the part's row and values gives
//! them, by the same rules, when it is inserted, when its source is read
//! again (another version or row of a library part, a linked file that
//! changed) and when its row changes. To know which bodies the source
//! shows, its design is evaluated once more then, unless it gives no body
//! a material or an appearance at all. What it gave each body is recorded
//! on the component's link (`ExternalLink::given`), as a base feature's
//! bodies record it themselves.
//!
//! A design saved before mitcad#1921 has links whose bodies never took
//! their materials (`ExternalLink::looks` false): its next `update_links`
//! gives them once, from the file read again or the source the design
//! keeps, even when nothing changed.
//!
//! Faces painted in the source design (mitcad#2926: an appearance of
//! their own, `set_face_appearance`) show it in the linked base feature
//! too. The source's face names are found on the body's shape there, and
//! each face found takes the appearance by its place among the body's
//! faces: in the base feature it is the face `<feature>:import(<n>)`, `n`
//! the body's first face plus that place. The appearance is brought in as
//! a body's is, and the base body records it (`BaseBody::face_appearances`,
//! by `n`). When the link is read again, a face whose appearance is still
//! the one its source gave (or that has none, where the source gave none)
//! takes the source's new one, or loses it when the source's face shows
//! the body's look again; a face painted in the assembly by hand, or bound
//! to an expression, keeps its own.
//!
//! A linked design with options (a derived part) brings them by name
//! instead (mitcad#2940): the part renames each face of its source's
//! bodies `<part>:part(<name there>)`, so the name each painted face is
//! found by on the source's body becomes the part's face name, which
//! follows the face through the part's end cuts and joinery as every face
//! name does. The link records what was given (`LinkLook::faces`, by that
//! name), and the faces follow the source by the same rules.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::Arc;

use super::copy::CopySource;
use super::{BodyAttributes, DocState, Document, ModelError, PrintDown};
use crate::appearance::{self, Appearance, library_appearance};
use crate::assembly::{Instance, LinkLook};
use crate::build::LibrarySourceDef;
use crate::features::renamed::faces_found;
use crate::features::{BaseBody, FeatureDef};
use crate::ids::{BodyUid, ComponentUid, FeatureUid};
use crate::kernel::Kernel;
use crate::library::LibraryRequest;
use crate::material::{self, Material};
use crate::topo::{FaceName, RoleKey};

/// Densities this close (g/cm³) are the same.
const SAME_DENSITY: f64 = 1e-9;

/// What a linked design gives one of its shown bodies (mitcad#1921): the
/// material it is made of there, that material's own appearance when it
/// is the source design's, and the appearance the body shows there, as
/// definitions to bring into the design that links it.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct SourceLook {
    pub material: Option<Material>,
    /// The material's default appearance in the source design.
    pub material_look: Option<Appearance>,
    /// The body's own appearance, or that of the component whose default
    /// material it takes.
    pub appearance: Option<Appearance>,
    /// How the body lies on the print bed there (mitcad#2910): its print
    /// orientation as a direction in the linked body's coordinates (a
    /// print bed face by its outward normal), [`source_print_down`].
    pub print_down: Option<PrintDown>,
    /// How many faces the body has; counted only when the source design
    /// gives a face an appearance of its own (mitcad#2926), else 0.
    pub faces: u32,
    /// The appearances of the body's faces painted in the source design,
    /// by the face's place among the body's faces (mitcad#2926).
    pub face_looks: BTreeMap<u32, Appearance>,
    /// The same faces as a derived part made from the source names them
    /// (mitcad#2940).
    pub named_looks: Vec<(PartFace, Appearance)>,
}

/// A face of a derived part's body made from a face of its source
/// (mitcad#2940).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PartFace {
    /// Named after the source's face `<part>:part(<name>)`: the name the
    /// face is found by on the body's shape in the source.
    Named(FaceName),
    /// A square end's face of a part cut to length, `<part>:end_b` (true)
    /// or `<part>:end_a`.
    End(bool),
}

/// Whether `source` gives any face an appearance of its own (mitcad#2926).
fn paints_faces(source: &DocState) -> bool {
    source
        .body_attributes
        .values()
        .any(|a| !a.face_appearances.is_empty())
}

/// Adds to `look` (what `source` gives its body `body`) the appearances of
/// the body's faces painted there (mitcad#2926): `shape` is the body's
/// shape in the source, whose faces are in the order the linked body's
/// faces take. Every body counts its faces when any face of the source is
/// painted, so that the next bodies' faces are numbered right.
pub(super) fn add_face_looks<K: Kernel>(
    kernel: &K,
    source: &DocState,
    body: BodyUid,
    shape: &K::Shape,
    origin: &CopySource<'_>,
    look: &mut SourceLook,
) {
    if !paints_faces(source) {
        return;
    }
    let Ok(faces) = kernel.faces(shape) else {
        return;
    };
    look.faces = u32::try_from(faces.len()).unwrap_or(u32::MAX);
    let Some(painted) = source
        .body_attributes
        .get(&body)
        .map(|a| &a.face_appearances)
        .filter(|painted| !painted.is_empty())
    else {
        return;
    };
    let names: Vec<Vec<FaceName>> = faces
        .iter()
        .map(|face| {
            face.names
                .iter()
                .filter_map(|n| FaceName::from_str(n).ok())
                .collect()
        })
        .collect();
    for (reference, id) in painted {
        let Ok(reference) = FaceName::from_str(reference) else {
            continue;
        };
        let found = faces_found(&names, &reference);
        if found.is_empty() {
            continue;
        }
        // One the source does not know shows the body's look there too.
        let Some(appearance) = design_look(source, id, origin) else {
            continue;
        };
        for (i, name) in found {
            if let Ok(i) = u32::try_from(i) {
                look.face_looks.insert(i, appearance.clone());
            }
            let face = PartFace::Named(name.clone());
            if !look.named_looks.iter().any(|(f, _)| *f == face) {
                look.named_looks.push((face, appearance.clone()));
            }
        }
    }
}

/// The face of a linked base feature `feature` whose number is `face`
/// (`<feature>:import(<face>)`), as body attributes name it.
pub(super) fn linked_face(feature: FeatureUid, face: u32) -> String {
    FaceName::new(feature, "import", Some(RoleKey::Index(face))).to_string()
}

/// The face `face` of the derived part `part` (`<part>:part(<source's
/// name>)`, `<part>:end_a`, as the part names its faces), as body
/// attributes name it (mitcad#2940).
fn part_face(part: FeatureUid, face: &PartFace) -> String {
    match face {
        PartFace::Named(source) => {
            FaceName::new(part, "part", Some(RoleKey::Face(Box::new(source.clone()))))
        }
        PartFace::End(b) => FaceName::new(part, if *b { "end_b" } else { "end_a" }, None),
    }
    .to_string()
}

/// A face name recorded for a derived part, as the face of the part
/// `part` (its own feature id replaced; a text that is no face name stays).
fn of_part(part: FeatureUid, face: &str) -> String {
    match FaceName::from_str(face) {
        Ok(mut name) => {
            name.feature = part;
            name.to_string()
        }
        Err(_) => face.to_owned(),
    }
}

/// A body's attributes follow what its source gives its faces now (`now`,
/// appearance ids by the face's name there) instead of what it gave before
/// (`was`): a face whose appearance is still the one given before (none
/// where none was given) takes the new one, or loses it; one painted by
/// hand or bound to an expression keeps its own (mitcad#2926).
fn follow_face_looks(
    attributes: &mut super::BodyAttributes,
    was: &BTreeMap<String, String>,
    now: &BTreeMap<String, String>,
) {
    for name in was.keys().chain(now.keys()) {
        if attributes.face_appearance_exprs.contains_key(name)
            || attributes.face_appearances.get(name) != was.get(name)
        {
            continue;
        }
        match now.get(name) {
            Some(id) => {
                attributes.face_appearances.insert(name.clone(), id.clone());
            }
            None => {
                attributes.face_appearances.remove(name);
            }
        }
    }
}

/// Face appearances by face number of the linked base feature `feature`
/// as its body attributes name the faces.
fn linked_faces(feature: FeatureUid, looks: &BTreeMap<u32, String>) -> BTreeMap<String, String> {
    looks
        .iter()
        .map(|(face, id)| (linked_face(feature, *face), id.clone()))
        .collect()
}

/// The print orientation the source design gives the body `instance`
/// places (mitcad#2910), as a direction down onto the bed in the linked
/// body's coordinates (the source body moved by its placement there): its
/// direction, or its print bed face's outward normal on `shape` (the body
/// as the source made it). A direction is what the linked body keeps, as
/// its faces are named anew. None without one, or when the face is not
/// found as a plane.
pub(super) fn source_print_down<K: Kernel>(
    kernel: &K,
    source: &DocState,
    instance: &Instance,
    shape: &K::Shape,
) -> Option<PrintDown> {
    let attributes = source.body_attributes.get(&instance.body)?;
    let down = match super::PrintOrientation::of(attributes)? {
        super::PrintOrientation::Down(down) => down,
        super::PrintOrientation::Face(face) => {
            let name = face.parse::<FaceName>().ok()?;
            kernel.face_plane(shape, &name).ok()?.normal
        }
    };
    PrintDown::of(instance.transform.apply_vector(down))
}

/// A linked body takes the print orientation its source gives it
/// (mitcad#2910) when it has none of its own: one set on it in this design
/// stays.
fn take_print_down(attributes: &mut BodyAttributes, given: Option<PrintDown>) {
    if attributes.print_bed_face.is_none() && attributes.print_down.is_none() {
        attributes.print_down = given;
    }
}

/// What `source` gives the body `instance` places (see the module).
/// `origin` reads the images of the source design's own appearances.
/// `made`: the body each new body of the evaluated source was made from
/// ([`super::made_from::made_from_map`]): a copy without a material or an
/// appearance of its own takes the one of the body it was made from, as
/// it does in the source (mitcad#3103, mitcad#3623).
pub(super) fn source_look(
    source: &DocState,
    made: &BTreeMap<BodyUid, BodyUid>,
    instance: &Instance,
    origin: &CopySource<'_>,
) -> SourceLook {
    let chain = super::made_from::made_chain_in(made, instance.body);
    let attributes = |b: &BodyUid| source.body_attributes.get(b);
    // Its own, else that of the nearest body it was made from that names
    // one (`Document::material_holder`).
    let own_material = chain.iter().find_map(|b| {
        attributes(b)
            .and_then(|a| a.material.as_deref())
            .and_then(|id| source.material(id))
    });
    // Likewise its appearance (`Document::body_appearance`).
    let own_look = chain
        .iter()
        .find_map(|b| attributes(b).and_then(|a| a.appearance.as_deref()));
    // The nearest component's default up the body's path, then the root's.
    let inherited = || {
        instance
            .path
            .iter()
            .rev()
            .filter_map(|o| source.assembly.occurrence(*o).map(|o| o.component))
            .chain(std::iter::once(ComponentUid::ROOT))
            .find_map(|c| {
                let m = source
                    .component_materials
                    .get(&c)
                    .and_then(|id| source.material(id))?;
                Some((c, m))
            })
    };
    let (made_of, from) = match own_material {
        Some(m) => (Some(m), None),
        None => match inherited() {
            Some((c, m)) => (Some(m), Some(c)),
            None => (None, None),
        },
    };
    let look = own_look.or_else(|| {
        from.and_then(|c| source.component_appearances.get(&c))
            .map(String::as_str)
    });
    SourceLook {
        material: made_of.cloned(),
        material_look: made_of
            .and_then(|m| m.appearance.as_deref())
            .and_then(|id| design_look(source, id, origin)),
        appearance: look.and_then(|id| design_look(source, id, origin)),
        faces: 0,
        face_looks: BTreeMap::new(),
        named_looks: Vec::new(),
        // Filled where the body's shape is known (`source_print_down`).
        print_down: None,
    }
}

/// An appearance of the source design as a definition to bring along: a
/// library's as it is, the design's own with its images read from where
/// the source has them. None when the source does not know it or an image
/// of it cannot be read (the body then shows its material's look).
fn design_look(source: &DocState, id: &str, origin: &CopySource<'_>) -> Option<Appearance> {
    if let Some(found) = library_appearance(id) {
        return Some(found.clone());
    }
    let mut own = source.appearances.iter().find(|a| a.id == id)?.clone();
    if let Some(texture) = own.texture.as_mut() {
        origin.texture(texture).ok()?;
    }
    Some(own)
}

/// Whether `name` is `base`, or a numbered copy's name of it
/// (`Oak (2)`, as [`material::numbered_name`] and appearance copies make
/// them).
pub(super) fn numbered_from(name: &str, base: &str) -> bool {
    let base = base.trim();
    name == base
        || name
            .strip_prefix(base)
            .and_then(|rest| rest.strip_prefix(" ("))
            .and_then(|rest| rest.strip_suffix(')'))
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

impl DocState {
    /// The id of this design's appearance for one a linked design gives: a
    /// library's as it is, else one of the design's equal to it but for
    /// its id and a numbered name (brought before), else a copy with a
    /// free id and name.
    pub(super) fn take_look(&mut self, look: &Appearance) -> String {
        if library_appearance(&look.id) == Some(look) {
            return look.id.clone();
        }
        let same = |a: &Appearance| {
            let mut other = look.clone();
            other.id = a.id.clone();
            other.name = a.name.clone();
            *a == other && numbered_from(&a.name, &look.name)
        };
        if let Some(found) = self.appearances.iter().find(|a| same(a)) {
            return found.id.clone();
        }
        // An id no body names either: an undefined id stays undefined.
        let used = |id: &str| {
            self.look(id).is_some()
                || self.body_attributes.values().any(|a| {
                    a.appearance.as_deref() == Some(id)
                        || a.face_appearances.values().any(|f| f == id)
                })
                || self.feature_appearances.values().any(|f| f == id)
        };
        let base = if look.id.trim().is_empty() {
            "appearance".to_owned()
        } else {
            look.id.clone()
        };
        let id = std::iter::once(base.clone())
            .chain((2..).map(|n| format!("{base}_{n}")))
            .find(|id| !used(id))
            .expect("a free appearance id");
        let name = material::numbered_name(&look.name, |name| {
            appearance::library()
                .iter()
                .chain(&self.appearances)
                .any(|a| a.name == name)
        });
        let mut copy = look.clone();
        copy.id = id.clone();
        copy.name = name;
        self.appearances.push(copy);
        id
    }

    /// The id of this design's material for one a linked design gives:
    /// the same one by its id (a built-in, or one brought before), else
    /// one of its density and name (or of its material library's
    /// reference), the design's own or a built-in, else a copy with a
    /// free id and name. `look` is the id of its default appearance here
    /// when the source has one.
    fn take_material(&mut self, given: &Material, look: Option<String>) -> String {
        let mut wanted = given.clone();
        match look {
            Some(id) => wanted.appearance = Some(id),
            None => {
                if wanted
                    .appearance
                    .as_deref()
                    .is_some_and(|id| self.look(id).is_none())
                {
                    wanted.appearance = None;
                }
            }
        }
        self.known_appearances_only(&mut wanted);
        if self.material(&wanted.id) == Some(&wanted) {
            return wanted.id;
        }
        let same = |m: &Material| {
            (m.density - wanted.density).abs() <= SAME_DENSITY
                && (numbered_from(&m.name, &wanted.name)
                    || (wanted.reference.is_some() && m.reference == wanted.reference))
        };
        if let Some(found) = self.materials.iter().find(|m| same(m)) {
            return found.id.clone();
        }
        if let Some(found) = material::built_in()
            .iter()
            .filter_map(|m| self.material(&m.id))
            .find(|m| same(m))
        {
            return found.id.clone();
        }
        let base = if wanted.id.trim().is_empty() {
            "linked_material".to_owned()
        } else {
            wanted.id.clone()
        };
        wanted.id = std::iter::once(base.clone())
            .chain((2..).map(|n| format!("{base}_{n}")))
            .find(|id| self.material(id).is_none())
            .expect("a free material id");
        wanted.name = material::numbered_name(&wanted.name, |name| {
            self.material_name_taken(name, &wanted.id, None)
        });
        let id = wanted.id.clone();
        self.materials.push(wanted);
        id
    }

    /// The ids of this design's material and appearance for what a linked
    /// design gives a body, brought in as they are needed.
    pub(super) fn take_source_look(
        &mut self,
        given: &SourceLook,
    ) -> (Option<String>, Option<String>) {
        let material = given.material.as_ref().map(|m| {
            let look = given.material_look.as_ref().map(|a| self.take_look(a));
            self.take_material(m, look)
        });
        let appearance = given.appearance.as_ref().map(|a| self.take_look(a));
        (material, appearance)
    }

    /// The bodies `after` of the linked base feature `feature` (that are to
    /// replace `before`, empty for a new link) take what their source gives
    /// them, `looks`, one per body: each records it, and the body takes it
    /// unless what it has was set by hand (a material or appearance other
    /// than the one its source gave before, or a binding); its faces the
    /// appearances painted on them there likewise, face by face
    /// (mitcad#2926). Nothing changes when `looks` is not one per body (a
    /// link shown by its envelope).
    pub(super) fn give_linked_looks(
        &mut self,
        feature: FeatureUid,
        before: &[BaseBody],
        after: &mut [BaseBody],
        looks: &[SourceLook],
    ) {
        if looks.len() != after.len() {
            return;
        }
        // The first face of a body that keeps none follows the faces of
        // the bodies before it, as the base feature numbers them.
        let mut next_face = 0u32;
        for ((body, given), i) in after.iter_mut().zip(looks).zip(0u32..) {
            let (material, appearance) = self.take_source_look(given);
            let first_face = body.first_face.unwrap_or(next_face);
            next_face = first_face.saturating_add(given.faces);
            let face_looks: BTreeMap<u32, String> = given
                .face_looks
                .iter()
                .map(|(face, look)| (first_face.saturating_add(*face), self.take_look(look)))
                .collect();
            let number = body.number.unwrap_or(i);
            let (was_material, was_appearance, was_faces) = before
                .iter()
                .zip(0u32..)
                .find(|(b, j)| b.number.unwrap_or(*j) == number)
                .map(|(b, _)| {
                    (
                        b.material.clone(),
                        b.appearance.clone(),
                        b.face_appearances.clone(),
                    )
                })
                .unwrap_or_default();
            body.material = material.clone();
            body.appearance = appearance.clone();
            body.face_appearances = face_looks.clone();
            let uid = BodyUid::new(feature, number);
            let mut attributes = self.body_attributes.get(&uid).cloned().unwrap_or_default();
            if attributes.material_expr.is_none() && attributes.material == was_material {
                attributes.material = material;
            }
            if attributes.appearance_expr.is_none() && attributes.appearance == was_appearance {
                attributes.appearance = appearance;
            }
            follow_face_looks(
                &mut attributes,
                &linked_faces(feature, &was_faces),
                &linked_faces(feature, &face_looks),
            );
            take_print_down(&mut attributes, given.print_down);
            if attributes.is_default() {
                self.body_attributes.remove(&uid);
            } else {
                self.body_attributes.insert(uid, attributes);
            }
        }
    }

    /// The bodies of a new link's base feature `feature` take what their
    /// source gives them (see [`DocState::give_linked_looks`]).
    pub(super) fn give_new_link_looks(
        &mut self,
        feature: FeatureUid,
        looks: &[SourceLook],
    ) -> Result<(), ModelError> {
        if looks.is_empty() {
            return Ok(());
        }
        let position = self.require(feature)?;
        let mut entry = (*self.features[position]).clone();
        if let FeatureDef::Base(base) = &mut entry.def {
            let mut bodies = std::mem::take(&mut base.bodies);
            self.give_linked_looks(feature, &[], &mut bodies, looks);
            base.bodies = bodies;
        }
        self.features[position] = Arc::new(entry);
        Ok(())
    }
}

/// Whether `looks` give any body a material or an appearance, or any face
/// an appearance (mitcad#2926).
pub(super) fn gives_any(looks: &[SourceLook]) -> bool {
    looks.iter().any(|look| {
        look.material.is_some() || look.appearance.is_some() || !look.face_looks.is_empty()
    })
}

/// Where the images of a source design's own appearances are read from
/// (mitcad#1923).
pub(super) enum LookOrigin {
    /// A library's, at the version the source was read at.
    Library(LibraryRequest),
    /// The folder of a linked file; None when it is not known (an image at
    /// a relative path is then left out).
    Folder(Option<PathBuf>),
}

/// What a source design gives the bodies of a derived part (mitcad#1923),
/// one per body in the part's order; None when it gives no body a
/// material or an appearance, whichever bodies it shows.
pub(super) type PartLooks = Option<Vec<SourceLook>>;

/// What a linked design's body takes from its source (mitcad#3365): the
/// linked component whose design owns it and the material that design
/// gives it, by its id in this design (None: it gives none).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceMaterial {
    /// The linked component (read from a file, not a library part) whose
    /// design makes the body: its own component, or the linked component
    /// whose design that component is part of (mitcad#2209).
    pub link: ComponentUid,
    /// What the source gave it when the link was last read.
    pub given: Option<String>,
}

impl<K: Kernel> Document<K> {
    /// The linked component whose source design owns the geometry of
    /// `component` (mitcad#3365): the component itself when it is linked
    /// from a file, else the linked component whose design it is part of
    /// (mitcad#2209); None for a component of this design and a library
    /// part, which have no source design to edit.
    pub fn source_link(&self, component: ComponentUid) -> Option<ComponentUid> {
        let a = &self.state.assembly;
        let from_file = |uid: ComponentUid| {
            a.component(uid)
                .is_some_and(|c| c.link.is_some() && c.library.is_none())
        };
        if from_file(component) {
            return Some(component);
        }
        a.linked_in(component).filter(|uid| from_file(*uid))
    }

    /// What its source design gives the body `uid` of a linked component
    /// (mitcad#3365, [`SourceMaterial`]): a linked base feature's body
    /// records it itself, a derived part's body on its component's link
    /// (mitcad#1923). None for a body of this design or a library part.
    pub fn source_material(&self, uid: BodyUid) -> Option<SourceMaterial> {
        let component = self
            .body_component(uid)
            .or_else(|| self.state.entry(uid.feature).map(|f| f.component))?;
        let link = self.source_link(component)?;
        let given = match self.state.entry(uid.feature).map(|f| &f.def) {
            Some(FeatureDef::Base(base)) => base
                .bodies
                .iter()
                .zip(0u32..)
                .find(|(b, i)| b.number.unwrap_or(*i) == uid.index)
                .and_then(|(b, _)| b.material.clone()),
            _ => self
                .state
                .assembly
                .component(component)
                .and_then(|c| c.link.as_ref())
                .and_then(|l| l.given.get(uid.index as usize))
                .and_then(|look| look.material.clone()),
        };
        Some(SourceMaterial { link, given })
    }
}

/// Whether `source` gives none of its bodies a material or an appearance:
/// no component of it has a default material, no body a material or an
/// appearance of its own and no face an appearance (mitcad#2940). A copy
/// takes its look from a body that has one of its own (mitcad#3623), so a
/// source whose copies show one is never taken for one that gives nothing.
fn gives_nothing(source: &DocState) -> bool {
    !paints_faces(source)
        && source
            .component_materials
            .values()
            .all(|id| source.material(id).is_none())
        && source.body_attributes.values().all(|a| {
            a.material
                .as_deref()
                .and_then(|id| source.material(id))
                .is_none()
                && a.appearance.is_none()
                // Nor a print orientation (mitcad#2910).
                && a.print_bed_face.is_none()
                && a.print_down.is_none()
        })
}

impl<K: Kernel> Document<K> {
    /// What the source design `configured` (the design of the derived
    /// part's source `source` in the part's row and values) gives each body
    /// of the part (mitcad#1923), the images of its own appearances read
    /// from `origin`. The design is evaluated to know which bodies it
    /// shows, unless it gives no body anything. `only`: the part's bodies
    /// by name when it is one part of a library design of several parts
    /// (mitcad#2909, the derived part's `bodies`), else empty.
    pub(super) fn part_looks(
        &self,
        configured: &DocState,
        source: &LibrarySourceDef,
        origin: &LookOrigin,
        only: &[String],
    ) -> Result<PartLooks, ModelError> {
        let label = source.label();
        if gives_nothing(configured) {
            return Ok(None);
        }
        let resolver = match origin {
            LookOrigin::Library(_) => self.link_resolver(),
            LookOrigin::Folder(_) => None,
        };
        let from = match (origin, &resolver) {
            (LookOrigin::Library(request), Some(resolver)) => CopySource::Library {
                resolver: &**resolver,
                request,
            },
            (LookOrigin::Library(_), None) => CopySource::Document(None),
            (LookOrigin::Folder(folder), _) => CopySource::Document(folder.as_deref()),
        };
        let ((bodies, _), mut looks) =
            self.design_shapes_looked(configured, &label, Some(&from))?;
        // A part cut to length names its square ends' faces after its ends
        // (`DerivedPartDef`'s evaluation): so do their painted faces.
        if let Some(length) = part_length(configured, source) {
            for (body, look) in bodies.iter().zip(&mut looks) {
                if look.named_looks.is_empty() {
                    continue;
                }
                for end in [false, true] {
                    let z = if end { length } else { 0.0 };
                    let faces =
                        crate::features::derived_part::end_faces(&self.kernel, &body.shape, z, end);
                    for (face, _) in &mut look.named_looks {
                        if matches!(face, PartFace::Named(name) if faces.contains(name)) {
                            *face = PartFace::End(end);
                        }
                    }
                }
            }
        }
        if only.is_empty() {
            return Ok(Some(looks));
        }
        // As the derived part keeps them: the bodies of those names.
        Ok(Some(
            bodies
                .iter()
                .zip(looks)
                .filter(|(body, _)| body.name.as_ref().is_some_and(|n| only.contains(n)))
                .map(|(_, look)| look)
                .collect(),
        ))
    }
}

/// The length a derived part of `source` made from its design
/// `configured` is cut to, when its source is a part cut to length (its
/// `build` block names the length's parameter), as the part's evaluation
/// takes it.
fn part_length(configured: &DocState, source: &LibrarySourceDef) -> Option<f64> {
    let meta = crate::build::BuildMeta::read(source.build.as_ref()?).ok()?;
    let name = meta.length?.parameter;
    if name.is_empty() {
        return None;
    }
    let id = configured.parameters.find(&name)?;
    configured.parameters.value(id).filter(|v| v.is_finite())
}

impl DocState {
    /// The bodies of the derived part `part` that makes the component
    /// `component`, linked with options, take what their source gives them
    /// (`looks`, mitcad#1923): each body whose material is still the one
    /// the source gave it before (none for a link made before mitcad#1921)
    /// takes the new one, a material set on it by hand or by a binding
    /// stays; appearances alike, those of the faces painted in the source
    /// face by face (mitcad#2940: the part's face named after the source's,
    /// `<part>:part(<name>)`). The link records what was given.
    pub(super) fn give_part_looks(
        &mut self,
        component: ComponentUid,
        part: FeatureUid,
        looks: &PartLooks,
    ) {
        let before: Vec<LinkLook> = self
            .assembly
            .component(component)
            .and_then(|c| c.link.as_ref())
            .map(|l| l.given.clone())
            .unwrap_or_default();
        let mut given = Vec::new();
        // The print orientations given (mitcad#2910), one per body.
        let downs: Vec<Option<PrintDown>> = looks.iter().flatten().map(|l| l.print_down).collect();
        for look in looks.iter().flatten() {
            let (material, appearance) = self.take_source_look(look);
            let faces = look
                .named_looks
                .iter()
                .map(|(face, face_look)| (part_face(part, face), self.take_look(face_look)))
                .collect();
            given.push(LinkLook {
                material,
                appearance,
                faces,
            });
        }
        let count = before.len().max(given.len());
        for (i, number) in (0..count).zip(0u32..) {
            let was = before.get(i).cloned().unwrap_or_default();
            let now = given.get(i).cloned().unwrap_or_default();
            let uid = BodyUid::new(part, number);
            let mut attributes = self.body_attributes.get(&uid).cloned().unwrap_or_default();
            if attributes.material_expr.is_none() && attributes.material == was.material {
                attributes.material = now.material;
            }
            if attributes.appearance_expr.is_none() && attributes.appearance == was.appearance {
                attributes.appearance = now.appearance;
            }
            // Recorded under the part's uid of the time (a copy of the
            // component gives its part another one).
            let was_faces: BTreeMap<String, String> = was
                .faces
                .iter()
                .map(|(face, id)| (of_part(part, face), id.clone()))
                .collect();
            follow_face_looks(&mut attributes, &was_faces, &now.faces);
            take_print_down(&mut attributes, downs.get(i).copied().flatten());
            if attributes.is_default() {
                self.body_attributes.remove(&uid);
            } else {
                self.body_attributes.insert(uid, attributes);
            }
        }
        if let Some(link) = self
            .assembly
            .component_mut(component)
            .and_then(|c| c.link.as_mut())
        {
            link.given = given;
            link.looks = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbered_names_are_found_again() {
        assert!(numbered_from("Oak", "Oak"));
        assert!(numbered_from("Oak (2)", "Oak"));
        assert!(numbered_from("Oak (12)", " Oak "));
        assert!(!numbered_from("Oak ()", "Oak"));
        assert!(!numbered_from("Oak (x)", "Oak"));
        assert!(!numbered_from("Oaken", "Oak"));
        assert!(!numbered_from("Oak (2) (3)", "Oak (3)"));
    }

    #[test]
    fn a_material_is_taken_once_and_found_again() {
        let mut state = DocState::default();
        let mut wood = material::built_in_material("steel").unwrap().clone();
        wood.id = "test_wood".to_owned();
        wood.name = "Test wood".to_owned();
        wood.density = 0.613;
        wood.appearance = None;
        wood.appearances.clear();
        wood.reference = None;
        assert_eq!(state.take_material(&wood, None), "test_wood");
        assert_eq!(state.take_material(&wood, None), "test_wood");
        assert_eq!(state.materials.len(), 1);
        // Another design's of another density: a name and id of its own,
        // found again by them.
        let mut heavy = wood.clone();
        heavy.density = 0.917;
        assert_eq!(state.take_material(&heavy, None), "test_wood_2");
        assert_eq!(state.materials[1].name, "Test wood (2)");
        assert_eq!(state.take_material(&heavy, None), "test_wood_2");
        assert_eq!(state.materials.len(), 2);
        // A built-in by its id.
        let steel = material::built_in_material("steel").unwrap().clone();
        assert_eq!(state.take_material(&steel, None), "steel");
        assert_eq!(state.materials.len(), 2);
    }
}
