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
//!   design once, and found again for every further body that names it: a
//!   material of its name (a numbered copy's, `Oak (2)`, counts) or of its
//!   reference whose density and every property agree
//!   ([`Material::same_values`], mitcad#6283: a thick bar's steel has a
//!   lower yield strength than a thin one's of the same name). One whose
//!   values differ comes as a material of its own, `Oak (2)`. A filament
//!   (a material with print settings) is found by its name only: one made
//!   from another keeps that one's reference and prints otherwise
//!   (mitcad#7699);
//! - an appearance of the source design's own is copied likewise, its
//!   images read from where the source has them, and found again when an
//!   equal one is there.
//!
//! The base body records what its source gave it (`BaseBody::material`,
//! `BaseBody::appearance`). When the link is read again (`update_links`,
//! `update_link`, another version or row of a library part), a body whose
//! material is still the one its source gave takes the source's new one;
//! a material set on the inserted body by hand, or by a material binding,
//! stays. Appearances follow the same rule. The bodies of a component
//! replaced by a link to its saved design record what they have of their
//! own (`save_component.rs`, mitcad#7688) or from the default material of
//! a component inside it (mitcad#7694). A body whose source gives no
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
//! A rib or a spar without a material of its own is given the one that its
//! Wing Structure gives it there (mitcad#7196): the readers of an evaluated
//! source write it as the body's own (`wing_structures.rs#with_materials`)
//! before they ask what the source gives.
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
//! The part's evaluation says which body of the source each of its bodies
//! is (`Extras::source_bodies`), and the link records it by the body's
//! number (`LinkLook::body`, mitcad#6301). A body keeps that number while
//! the link lasts (`Assembly::part_numbers`, mitcad#6305), as the bodies of
//! a design linked without options do (`linked_numbers.rs`): a value that
//! takes a body away (a condition that suppresses it, a pattern's count)
//! leaves its number unused, and a body the design gains takes a number no
//! body had. So everything that names a body by its number, here and in
//! the design (its attributes, a name given to it by hand and its formula,
//! a mass override, a feature that uses it, a selection set), means that
//! body, waits for it while it is away and takes no other. After an edit
//! whose evaluation shows other bodies, whatever changed them (an option's
//! value, a parameter of this design that a value uses), the link records
//! the new ones and the bodies take what the source gives them then, in
//! the edit's undo step (`Document::follow_part_looks`). Other values that
//! show the same bodies read the source again only when it binds looks to
//! its parameters (mitcad#6003), paints faces, which other values can
//! give and take away, or joins a Wing Structure, whose one body has a
//! material only while its parts have the same one (mitcad#7693). A source
//! replaced by another design none of whose bodies the link records (a
//! library part made anew) numbers its bodies by their places again.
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
//!
//! A face shows here what it shows in the source, whatever gives it that
//! look (mitcad#7687): an appearance of its own, that of a feature whose
//! face it is, or the look it keeps of the body it came from. The one
//! reading of an open design's faces gives them ([`FaceLooks`]), and all are
//! brought, recorded and followed as the painted ones above. The filament
//! material of a painted face (mitcad#5758) comes with its appearance and is
//! recorded beside it (`BaseBody::face_materials`,
//! `LinkLook::face_materials`): it follows the source as long as the face's
//! appearance does and no other material was set on the face here, nor the
//! given one taken away.
//!
//! A body that is only a reference in the source design, the wing that a
//! Wing Structure stands in the place of (mitcad#7196), is one here too:
//! the base body records it (`BaseBody::reference`), and a derived part's
//! evaluation says which of its bodies are (`Extras::wing_bodies`).
//! Nothing sets it here, so it is the source's at each reading; a link
//! that keeps its bodies keeps it, and a design that links this one takes
//! it from here.
//!
//! A body's own grain direction (mitcad#7659, `body_grain.rs`) comes with
//! it, turned as the body is turned on its way into this design
//! ([`source_grain`], [`SourceLook::turn`]) and never moved, as it is a
//! direction. It follows its source by the rule of the appearances: the
//! base body, or the link of a component linked with options, records what
//! the source gave (`BaseBody::grain`, `LinkLook::grain`), and one set or
//! cleared on the linked body by hand stays. A body without one there gets
//! none here, and a BUILD part keeps its panel's Grain. A link made before
//! that (`ExternalLink::grain` false) takes them once from its unchanged
//! source when its links are next updated ([`wants_grain`]).

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::Arc;

use super::body_directions::body_turn;
use super::copy::CopySource;
use super::face_looks::FaceLooks;
use super::print_appearance::{add_print_appearance, take_print_appearance};
use super::print_bed::print_orientation_after;
use super::{
    BodyAttributes, DocState, Document, ModelError, PrintAppearance, PrintDown, PrintOrientation,
};
use crate::appearance::{self, Appearance, library_appearance};
use crate::assembly::{ExternalLink, Instance, LinkLook};
use crate::build::LibrarySourceDef;
use crate::features::cut_walls::CutWalls;
use crate::features::{BaseBody, FeatureDef};
use crate::ids::{BodyUid, ComponentUid, FeatureUid};
use crate::kernel::Kernel;
use crate::library::LibraryRequest;
use crate::material::{self, DEFAULT_MATERIAL, Material};
use crate::recompute::Recomputed;
use crate::topo::{FaceName, RoleKey};
use crate::transform::Transform;

/// What a linked design gives one of its shown bodies (mitcad#1921): the
/// material it is made of there, that material's own appearance when it
/// is the source design's, and the appearance the body shows there, as
/// definitions to bring into the design that links it.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct SourceLook {
    /// The body in the source design (`Instance::source_key`,
    /// mitcad#6301); None for a pasted body.
    pub body: Option<String>,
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
    /// The direction a link made before mitcad#7255 took for `print_down`,
    /// in the coordinates of the design's root, where the body comes in in
    /// those of its one component ([`SourceLook::turn`]).
    pub root_print_down: Option<PrintDown>,
    /// The body's own grain direction there (mitcad#7659), in the linked
    /// body's coordinates ([`source_grain`]).
    pub grain: Option<PrintDown>,
    /// The body's print appearance there (mitcad#6169), its faces by their
    /// place among the body's faces.
    pub print_appearance: Option<super::PlacedPrintAppearance>,
    /// How many faces the body has; counted only when a face of the source
    /// design may show another look than its body (mitcad#2926) or a body
    /// has a print appearance (mitcad#6169), else 0.
    pub faces: u32,
    /// The appearances of the body's faces that show another look than the
    /// body in the source design, by the face's place among the body's
    /// faces (mitcad#2926, mitcad#7687).
    pub face_looks: BTreeMap<u32, Appearance>,
    /// The filament materials of their own that those of them have
    /// (mitcad#7687).
    pub face_materials: BTreeMap<u32, FaceFilament>,
    /// The same faces as a derived part made from the source names them
    /// (mitcad#2940); without one that has no name there.
    pub part_faces: BTreeMap<u32, PartFace>,
    /// For a body with an accepted overlap there, from the coordinates it
    /// was made in to the linked body's (mitcad#7242); filled where the
    /// shapes are read ([`DocState::overlap_made_at`]).
    pub made_at: Option<Transform>,
}

/// The filament material a face has in the source design (mitcad#7687), with
/// that material's default appearance there.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FaceFilament {
    pub material: Material,
    pub look: Option<Appearance>,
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

/// Whether `source` gives any face an appearance: one of its own
/// (mitcad#2926), or that of a feature (mitcad#7687).
pub(super) fn paints_faces(source: &DocState) -> bool {
    !source.feature_appearances.is_empty()
        || source
            .body_attributes
            .values()
            .any(|a| !a.face_appearances.is_empty())
}

/// Whether other values of the source's parameters may give its faces other
/// looks: it paints faces, or has a feature that keeps the looks of the
/// bodies it takes (mitcad#7687).
pub(super) fn may_paint_faces(source: &DocState) -> bool {
    paints_faces(source)
        || source
            .features
            .iter()
            .any(|entry| super::kept_looks::keeps_looks(&entry.def))
}

/// Adds to `look` (what the source `faces` reads gives its body `body`) what
/// the body's faces show there other than the body's look (mitcad#2926,
/// mitcad#7687: [`FaceLooks::shown_faces`]), and the filament materials of
/// their own, by the face's place, which the linked body's faces take. Every
/// body counts its faces when any face of the source may show one, so that
/// the next bodies' faces are numbered right.
pub(super) fn add_face_looks<K: Kernel>(
    faces: &FaceLooks<'_, K>,
    body: BodyUid,
    origin: &CopySource<'_>,
    look: &mut SourceLook,
) {
    if !faces.any() {
        return;
    }
    let Some(count) = faces
        .shape(body)
        .and_then(|shape| faces.kernel.face_count(shape).ok())
    else {
        return;
    };
    look.faces = u32::try_from(count).unwrap_or(u32::MAX);
    let source = faces.state;
    // Each read once: a feature's faces all show the same.
    let mut looks: BTreeMap<String, Option<Appearance>> = BTreeMap::new();
    let mut materials: BTreeMap<String, Option<FaceFilament>> = BTreeMap::new();
    for (place, shown) in faces.shown_faces(body) {
        let Ok(place) = u32::try_from(place) else {
            continue;
        };
        // One the source does not know shows the body's look there too.
        let Some(appearance) = looks
            .entry(shown.appearance)
            .or_insert_with_key(|id| design_look(source, id, origin))
            .clone()
        else {
            continue;
        };
        look.face_looks.insert(place, appearance);
        if let Some(id) = shown.material
            && let Some(material) = materials
                .entry(id)
                .or_insert_with_key(|id| {
                    let material = source.material(id)?.clone();
                    let look = material
                        .appearance
                        .as_deref()
                        .and_then(|look| design_look(source, look, origin));
                    Some(FaceFilament { material, look })
                })
                .clone()
        {
            look.face_materials.insert(place, material);
        }
        if let Ok(name) = FaceName::from_str(&shown.name) {
            look.part_faces.insert(place, PartFace::Named(name));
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

/// What a source gives the faces of a body, by the faces' names: ids of
/// appearances, and of the filament materials that some of them have.
#[derive(Default)]
struct GivenFaces {
    looks: BTreeMap<String, String>,
    materials: BTreeMap<String, String>,
}

/// A body's attributes follow what its source gives its faces now (`now`)
/// instead of what it gave before (`was`): a face whose appearance is still
/// the one given before (none where none was given) takes the new one, or
/// loses it; one painted by hand or bound to an expression keeps its own
/// (mitcad#2926). The filament material of a face that follows does so too,
/// unless another one was set or it was taken away here; that of a face
/// painted by hand stays with that appearance (mitcad#7687).
fn follow_face_looks(attributes: &mut BodyAttributes, was: &GivenFaces, now: &GivenFaces) {
    fn put(ids: &mut BTreeMap<String, String>, face: &str, id: Option<&String>) {
        match id {
            Some(id) => ids.insert(face.to_owned(), id.clone()),
            None => ids.remove(face),
        };
    }
    let faces: BTreeSet<&String> = was.looks.keys().chain(now.looks.keys()).collect();
    for face in faces {
        if attributes.face_appearance_exprs.contains_key(face)
            || attributes.face_appearances.get(face) != was.looks.get(face)
        {
            continue;
        }
        put(&mut attributes.face_appearances, face, now.looks.get(face));
        if attributes.face_materials.get(face) == was.materials.get(face) {
            put(
                &mut attributes.face_materials,
                face,
                now.materials.get(face),
            );
        }
    }
    attributes.retain_face_materials();
}

/// A body's own grain direction follows the one its source gives it now
/// instead of the one it gave before (mitcad#7659): one set here by hand
/// stays, and so does none where it was cleared here.
fn follow_grain(attributes: &mut BodyAttributes, was: Option<[f64; 3]>, now: Option<[f64; 3]>) {
    if attributes.grain.map(|grain| grain.0) == was {
        attributes.grain = now.and_then(PrintDown::of);
    }
}

/// The attributes of a body of the derived part `part` follow what its
/// source gives it now (`now`) instead of what it gave before (`was`,
/// mitcad#1923): a material or appearance that is still the one given
/// before takes the new one, one set by hand or bound to an expression
/// stays; its faces' appearances alike ([`follow_face_looks`]).
fn follow_link_look(
    attributes: &mut BodyAttributes,
    part: FeatureUid,
    was: &LinkLook,
    now: &LinkLook,
) {
    if attributes.material_expr.is_none() && attributes.material == was.material {
        attributes.material.clone_from(&now.material);
    }
    if attributes.appearance_expr.is_none() && attributes.appearance == was.appearance {
        attributes.appearance.clone_from(&now.appearance);
    }
    follow_grain(attributes, was.grain, now.grain);
    follow_face_looks(
        attributes,
        &faces_of_part(part, was),
        &faces_of_part(part, now),
    );
}

/// What the faces of a body of the derived part `part` were given: recorded
/// under the part's uid of the time (a copy of the component gives its part
/// another one).
fn faces_of_part(part: FeatureUid, look: &LinkLook) -> GivenFaces {
    let here = |ids: &BTreeMap<String, String>| {
        ids.iter()
            .map(|(face, id)| (of_part(part, face), id.clone()))
            .collect()
    };
    GivenFaces {
        looks: here(&look.faces),
        materials: here(&look.face_materials),
    }
}

/// What the faces of a body of the linked base feature `feature` were given,
/// as the body records it.
fn faces_of_base(feature: FeatureUid, body: &BaseBody) -> GivenFaces {
    GivenFaces {
        looks: linked_faces(feature, &body.face_appearances),
        materials: linked_faces(feature, &body.face_materials),
    }
}

/// The bodies of its source that each derived part's bodies are in
/// `result`, by body number, empty for a number no body has (mitcad#6301,
/// `Extras::source_bodies`); none for a part that failed or was not
/// evaluated.
pub(super) fn part_sources<S>(result: &Recomputed<S>) -> PartSources {
    result
        .results
        .iter()
        .filter(|r| r.status.is_ok())
        .filter_map(|r| {
            let bodies = &r.output.as_ref()?.extras.source_bodies;
            (!bodies.is_empty()).then(|| (r.uid, bodies.clone()))
        })
        .collect()
}

/// The bodies of a source by the derived parts made of them
/// ([`part_sources`]).
pub(super) type PartSources = BTreeMap<FeatureUid, Vec<String>>;

/// What recording the bodies of a derived part on its component's link
/// changed (mitcad#6305, [`DocState::record_part_bodies`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Recorded {
    /// Nothing: the link knew them all, or there is no link.
    Known,
    /// It records bodies it did not.
    New,
    /// It recorded looks for another number of bodies without saying which
    /// is which: a design saved after a value took a body away, whose
    /// bodies show the looks of others.
    Stale,
}

/// Face appearances (or filament materials) by face number of the linked
/// base feature `feature` as its body attributes name the faces.
pub(super) fn linked_faces(
    feature: FeatureUid,
    ids: &BTreeMap<u32, String>,
) -> BTreeMap<String, String> {
    ids.iter()
        .map(|(face, id)| (linked_face(feature, *face), id.clone()))
        .collect()
}

/// The print orientation a linked body takes from the body it is made of
/// (mitcad#2910), whose `attributes` and `shape` in its own coordinates
/// these are, as a direction down onto the bed in the linked body's
/// coordinates (the body moved by `placed`): its direction, which the caller
/// gives as the body's moves turned it (mitcad#7673), a piece's of a Split
/// for the print bed from the split body (mitcad#7674), or its print bed
/// face's outward normal, the face found as the design itself finds it
/// (also renamed since it was assigned, mitcad#7672; a cut's wall in a sheet
/// by either of its names, as `walls` tell them for the body, mitcad#7450,
/// mitcad#7884). A direction is what
/// the linked body keeps, as its faces are named anew. None without one, or
/// when the face is not found as a plane. An inserted link and a component
/// replaced by a link (`save_component.rs`) both take it from here.
pub(super) fn source_print_down<K: Kernel>(
    kernel: &K,
    attributes: &BodyAttributes,
    placed: &Transform,
    shape: &K::Shape,
    walls: CutWalls<'_>,
) -> Option<PrintDown> {
    let down = match super::PrintOrientation::of(attributes)? {
        super::PrintOrientation::Down(down) => down,
        super::PrintOrientation::Face(face) => {
            crate::features::split_for_bed::face_down(kernel, shape, walls, &face)?
        }
    };
    PrintDown::of(placed.apply_vector(down))
}

/// The body's own grain direction in the source design (mitcad#7659), in
/// the linked body's coordinates: turned as `instance` places the body
/// there, not moved. None without one.
fn source_grain(source: &DocState, instance: &Instance) -> Option<PrintDown> {
    let grain = source.body_attributes.get(&instance.body)?.grain?;
    PrintDown::of(instance.transform.apply_vector(grain.0))
}

/// A linked body takes the print orientation its source gives it
/// (mitcad#2910) when it has none of its own: one set on it in this design
/// stays.
fn take_print_down(attributes: &mut BodyAttributes, given: Option<PrintDown>) {
    if attributes.print_bed_face.is_none() && attributes.print_down.is_none() {
        attributes.print_down = given;
    }
}

/// The material a body of `source` is made of and the component whose
/// default it is, None for a material of the body's own (or for none):
/// `chain` is the body and those it was made from, `components` its own and
/// the ones above it, the nearest first.
fn made_of<'a>(
    source: &'a DocState,
    chain: &[BodyUid],
    components: impl Iterator<Item = ComponentUid>,
) -> (Option<&'a Material>, Option<ComponentUid>) {
    // Its own, else that of the nearest body it was made from that names
    // one (`Document::material_holder`).
    let own = chain.iter().find_map(|b| {
        source
            .body_attributes
            .get(b)
            .and_then(|a| a.material.as_deref())
            .and_then(|id| source.material(id))
    });
    if own.is_some() {
        return (own, None);
    }
    // The nearest component's default, then the root's.
    components
        .chain(std::iter::once(ComponentUid::ROOT))
        .find_map(|c| {
            let id = source.component_materials.get(&c)?;
            Some((Some(source.material(id)?), Some(c)))
        })
        .unwrap_or_default()
}

/// The appearance a body of `source` has besides its material's: its own,
/// else that of the nearest body it was made from that has one
/// (`Document::body_appearance`), else that of the component `from`, whose
/// default material it takes.
fn appearance_of<'a>(
    source: &'a DocState,
    chain: &[BodyUid],
    from: Option<ComponentUid>,
) -> Option<&'a str> {
    chain
        .iter()
        .find_map(|b| source.body_attributes.get(b)?.appearance.as_deref())
        .or_else(|| source.component_appearances.get(&from?).map(String::as_str))
}

/// The appearance the body `body` shows in `source` (evaluated: `result`),
/// as [`Document::body_look`] tells it of an open design's (mitcad#7687): of
/// a body that a feature took, too, whose faces another body kept.
fn source_body_look<S>(
    source: &DocState,
    result: &Recomputed<S>,
    made: &BTreeMap<BodyUid, BodyUid>,
    body: BodyUid,
) -> Option<String> {
    let chain = super::made_from::made_chain_in(made, body);
    let component = result
        .component_of(body)
        .or_else(|| source.entry(body.feature).map(|f| f.component));
    let (material, from) = made_of(source, &chain, component.into_iter());
    if let Some(look) = appearance_of(source, &chain, from) {
        return Some(look.to_owned());
    }
    material
        .or_else(|| source.material(DEFAULT_MATERIAL))?
        .appearance
        .clone()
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
    // The components up the body's path, the nearest first.
    let components = instance
        .path
        .iter()
        .rev()
        .filter_map(|o| source.assembly.occurrence(*o).map(|o| o.component));
    let (material, from) = made_of(source, &chain, components);
    SourceLook {
        body: Some(instance.source_key()),
        material: material.cloned(),
        material_look: material
            .and_then(|m| m.appearance.as_deref())
            .and_then(|id| design_look(source, id, origin)),
        appearance: appearance_of(source, &chain, from)
            .and_then(|id| design_look(source, id, origin)),
        // `print_appearance::add_print_appearance` gives it.
        print_appearance: None,
        faces: 0,
        face_looks: BTreeMap::new(),
        face_materials: BTreeMap::new(),
        part_faces: BTreeMap::new(),
        // Filled where the body's shape is known (`whole_look`).
        print_down: None,
        root_print_down: None,
        grain: source_grain(source, instance),
        made_at: None,
    }
}

impl SourceLook {
    /// Turns the print direction and the grain direction (mitcad#7659) by
    /// `transform`, as the body they are given to is moved from where the
    /// design's root places it (mitcad#7255).
    pub(super) fn turn(&mut self, transform: &Transform) {
        self.root_print_down = self.print_down;
        self.print_down = self
            .print_down
            .and_then(|down| PrintDown::of(transform.apply_vector(down.0)));
        self.grain = self
            .grain
            .and_then(|grain| PrintDown::of(transform.apply_vector(grain.0)));
    }
}

/// Two unit vectors no further apart are one direction, as a link made on
/// another machine gives it.
const SAME_DIRECTION: f64 = 1e-9;

/// The direction a linked body took from a link made before mitcad#7255 (its
/// record there, `was`, is older), which left it as the design's root has
/// it, is `given`'s now. Another one was set on the body in this design and
/// stays.
fn mend_print_down(attributes: &mut BodyAttributes, was: &BaseBody, given: &SourceLook) {
    let older = was.source.as_ref().is_some_and(|source| {
        source
            .threads
            .as_ref()
            .is_none_or(|threads| !threads.is_in_the_bodys_place())
    });
    let (true, Some(has), Some(took)) = (older, attributes.print_down, given.root_print_down)
    else {
        return;
    };
    if mitcad_vec3::distance(has.0, took.0) <= SAME_DIRECTION {
        attributes.print_down = given.print_down;
    }
}

/// Everything `source` (evaluated: `result`) gives the body `instance`
/// places, whose shape there is `shape`: its material, appearance and
/// grain direction ([`source_look`]), what its faces show, in the order a move keeps
/// (mitcad#2926, [`add_face_looks`]), its print orientation (mitcad#2910,
/// [`source_print_down`]) and its print appearance (mitcad#6169,
/// [`add_print_appearance`]). The one reading of both links, the plain one
/// and the one with the design's components (mitcad#6473): what a link is to
/// bring next goes here.
pub(super) fn whole_look<K: Kernel>(
    kernel: &K,
    source: &DocState,
    result: &Recomputed<K::Shape>,
    made: &BTreeMap<BodyUid, BodyUid>,
    instance: &Instance,
    shape: &K::Shape,
    origin: &CopySource<'_>,
) -> SourceLook {
    let mut look = source_look(source, made, instance, origin);
    let walls = CutWalls::of(Some(&result.sheets)).on(instance.body);
    let faces = FaceLooks {
        kernel,
        state: source,
        result,
        body_look: Box::new(|body| source_body_look(source, result, made, body)),
    };
    add_face_looks(&faces, instance.body, origin, &mut look);
    let body = instance.body;
    let mut own = source
        .body_attributes
        .get(&body)
        .cloned()
        .unwrap_or_default();
    // Its directions as the source's features turned it (mitcad#7673); a
    // piece of a Split for the print bed, which may have no attributes, has
    // the direction it takes from the split body (mitcad#7674).
    let count = result.results.len();
    own.print_down = match print_orientation_after(kernel, source, result, count, body) {
        Some((PrintOrientation::Down(down), _)) => PrintDown::of(down),
        Some((PrintOrientation::Face(_), _)) | None => None,
    };
    look.print_down = source_print_down(kernel, &own, &instance.transform, shape, walls);
    let turn = body_turn(&result.results, body);
    look.grain = own
        .grain
        .and_then(|grain| PrintDown::of(instance.transform.apply_vector(grain.shown(&turn))));
    let chain = super::made_from::made_chain_in(made, instance.body);
    add_print_appearance(kernel, source, result, &chain, shape, &mut look);
    look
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

pub(super) use crate::material::numbered_from;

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
    /// one of its name (or of its material library's reference) with its
    /// density and every property's value (mitcad#6283), the design's own
    /// or a built-in, else a copy with a free id and name. The reference
    /// does not count for a material with print settings (mitcad#7699): a
    /// filament made from the built-in PLA keeps its reference and values,
    /// but has a name and print settings of its own. `look` is the
    /// id of its default appearance here when the source has one.
    pub(crate) fn take_material(&mut self, given: &Material, look: Option<String>) -> String {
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
        let by_reference = wanted.reference.is_some() && !wanted.has_print_settings();
        let same = |m: &Material| {
            m.same_values(&wanted)
                && (numbered_from(&m.name, &wanted.name)
                    || (by_reference && m.reference == wanted.reference))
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

    /// The ids of this design's appearances for what a linked design gives
    /// a body's faces, and of its materials for the filament materials that
    /// some of them have (mitcad#7687), by the faces' places, brought in as
    /// they are needed.
    pub(super) fn take_face_looks(
        &mut self,
        given: &SourceLook,
    ) -> (BTreeMap<u32, String>, BTreeMap<u32, String>) {
        // Many faces show one: each is looked for once. All are of one
        // design, where an id is of one definition.
        let mut taken: BTreeMap<&str, String> = BTreeMap::new();
        let mut looks = BTreeMap::new();
        for (face, look) in &given.face_looks {
            let id = taken
                .entry(&look.id)
                .or_insert_with(|| self.take_look(look));
            looks.insert(*face, id.clone());
        }
        let mut taken: BTreeMap<&str, String> = BTreeMap::new();
        let mut materials = BTreeMap::new();
        for (face, given) in &given.face_materials {
            let id = taken.entry(&given.material.id).or_insert_with(|| {
                let look = given.look.as_ref().map(|a| self.take_look(a));
                self.take_material(&given.material, look)
            });
            materials.insert(*face, id.clone());
        }
        (looks, materials)
    }

    /// [`Self::take_face_looks`] of a body of the derived part `part`, by
    /// the part's names of the faces (mitcad#2940).
    fn take_part_faces(&mut self, part: FeatureUid, given: &SourceLook) -> GivenFaces {
        let (looks, materials) = self.take_face_looks(given);
        // Faces of one name (those of a square end) show one of them.
        let named: BTreeMap<String, u32> = given
            .part_faces
            .iter()
            .map(|(place, face)| (part_face(part, face), *place))
            .collect();
        let of = |ids: &BTreeMap<u32, String>| {
            named
                .iter()
                .filter_map(|(name, place)| Some((name.clone(), ids.get(place)?.clone())))
                .collect()
        };
        GivenFaces {
            looks: of(&looks),
            materials: of(&materials),
        }
    }

    /// The bodies `after` of the linked base feature `feature` (that are to
    /// replace `before`, empty for a new link) take what their source gives
    /// them, `looks`, one per body: each records it, and the body takes it
    /// unless what it has was set by hand (a material, an appearance or a
    /// grain direction other than the one its source gave before, or a
    /// binding); its faces the appearances they show there and their
    /// filament materials likewise, face by face (mitcad#2926, mitcad#7687).
    /// Nothing changes when `looks` is not one per body (a link shown by its
    /// envelope).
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
            let (face_looks, face_materials) = self.take_face_looks(given);
            let numbered = |ids: BTreeMap<u32, String>| -> BTreeMap<u32, String> {
                ids.into_iter()
                    .map(|(face, id)| (first_face.saturating_add(face), id))
                    .collect()
            };
            let number = body.number.unwrap_or(i);
            let was = before
                .iter()
                .zip(0u32..)
                .find(|(b, j)| b.number.unwrap_or(*j) == number)
                .map(|(b, _)| b);
            let (was_material, was_appearance) = was
                .map(|b| (b.material.clone(), b.appearance.clone()))
                .unwrap_or_default();
            body.material = material.clone();
            body.appearance = appearance.clone();
            body.face_appearances = numbered(face_looks);
            body.face_materials = numbered(face_materials);
            body.grain = given.grain.map(|grain| grain.0);
            let uid = BodyUid::new(feature, number);
            let mut attributes = self.body_attributes.get(&uid).cloned().unwrap_or_default();
            if attributes.material_expr.is_none() && attributes.material == was_material {
                attributes.material = material;
            }
            if attributes.appearance_expr.is_none() && attributes.appearance == was_appearance {
                attributes.appearance = appearance;
            }
            follow_grain(&mut attributes, was.and_then(|b| b.grain), body.grain);
            follow_face_looks(
                &mut attributes,
                &was.map(|b| faces_of_base(feature, b)).unwrap_or_default(),
                &faces_of_base(feature, body),
            );
            if let Some(was) = was {
                mend_print_down(&mut attributes, was, given);
            }
            take_print_down(&mut attributes, given.print_down);
            take_print_appearance(
                &mut attributes,
                given.print_appearance.as_ref().map(|print| {
                    print.named(|face| Some(linked_face(feature, first_face.saturating_add(face))))
                }),
            );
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
fn gives_any(looks: &[SourceLook]) -> bool {
    looks.iter().any(|look| {
        look.material.is_some()
            || look.appearance.is_some()
            || !look.face_looks.is_empty()
            || look.print_appearance.is_some()
    })
}

/// Whether `looks` give any body a grain direction (mitcad#7659).
pub(super) fn gives_grain(looks: &[SourceLook]) -> bool {
    looks.iter().any(|look| look.grain.is_some())
}

/// Whether the design file `text` gives a body a grain direction
/// (`"grain": [x, y, z]`; a Build panel's Grain is a word). A design read
/// from it says which: this only spares reading one that gives none.
fn names_grain(text: &str) -> bool {
    let key = "\"grain\"";
    text.match_indices(key).any(|(at, _)| {
        text[at + key.len()..]
            .trim_start()
            .strip_prefix(':')
            .is_some_and(|value| value.trim_start().starts_with('['))
    })
}

/// Whether `link`, whose source `text` is unchanged, was made before its
/// bodies took their grain directions (mitcad#7659, `ExternalLink::grain`
/// false) and has any to take: it is read again, once. One shown by its
/// envelope is not, nor a board, which has none.
pub(super) fn wants_grain(link: &ExternalLink, text: &str) -> bool {
    !link.grain && link.envelope.is_none() && link.board.is_none() && names_grain(text)
}

/// The line for the component `name`, whose bodies take the grain directions
/// that its unchanged source `from` gives them (mitcad#7659).
pub(super) fn grain_line(name: &str, from: &str) -> String {
    format!("{name} takes the grain directions of {from}")
}

/// The line for the component `name`, whose `link` was read again from its
/// unchanged source `from` and which takes what it did not take before: its
/// bodies' materials (mitcad#1923) or grain directions (mitcad#7659). None
/// when `looks` give it neither.
pub(super) fn taken_line(
    name: &str,
    link: &ExternalLink,
    looks: &[SourceLook],
    from: &str,
) -> Option<String> {
    if !link.looks && gives_any(looks) {
        Some(format!("{name} takes the materials of {from}"))
    } else if !link.grain && gives_grain(looks) {
        Some(grain_line(name, from))
    } else {
        None
    }
}

/// Whether other values of the options of the design `source` can turn a
/// body's grain direction in the design that links it (mitcad#7659): a body
/// has one, and the design places components, whose placements may follow
/// the values.
pub(super) fn places_grain(source: &DocState) -> bool {
    super::link_tree::has_components(source)
        && source.body_attributes.values().any(|a| a.grain.is_some())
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
/// no component of it has a default material, no body a material, an
/// appearance or a grain direction (mitcad#7659) of its own, no Wing
/// Structure a material for its ribs and spars (mitcad#7693) and no face an
/// appearance (mitcad#2940). A copy
/// takes its look from a body that has one of its own (mitcad#3623), so a
/// source whose copies show one is never taken for one that gives nothing.
/// Nor is one with accepted overlaps (mitcad#7242): the part records which
/// of its bodies is which there.
fn gives_nothing(source: &DocState) -> bool {
    !paints_faces(source)
        && source.overlap_bodies().is_empty()
        // Nor one with mass overrides (mitcad#8185), for the same reason.
        && !source.has_masses()
        && !source.structures_name_materials()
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
                // Nor a print appearance (mitcad#6169).
                && a.print_appearance.is_none()
                // Nor a grain direction (mitcad#7659).
                && a.grain.is_none()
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
                if look.part_faces.is_empty() && look.print_appearance.is_none() {
                    continue;
                }
                for end in [false, true] {
                    let z = if end { length } else { 0.0 };
                    let faces =
                        crate::features::derived_part::end_faces(&self.kernel, &body.shape, z, end);
                    let printed = look
                        .print_appearance
                        .iter_mut()
                        .flat_map(|print| print.part_faces_mut());
                    for face in look.part_faces.values_mut().chain(printed) {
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
    /// `<part>:part(<name>)`). The link records what was given, by the
    /// number each body has (`Assembly::part_numbers`, mitcad#6305); what it
    /// records of a body the source does not show now stays for its return.
    pub(super) fn give_part_looks(
        &mut self,
        component: ComponentUid,
        part: FeatureUid,
        looks: &PartLooks,
    ) {
        let before = self.part_given(component).to_vec();
        let shown: Option<Vec<String>> = looks
            .as_ref()
            .and_then(|looks| looks.iter().map(|look| look.body.clone()).collect());
        let numbers: Vec<u32> = match shown {
            Some(shown) => self.assembly.part_numbers(component, part, &shown),
            None => (0u32..)
                .zip(looks.iter().flatten())
                .map(|(i, _)| i)
                .collect(),
        };
        // A body the source does not show now keeps what it was given. A
        // source that gives its bodies nothing takes it from all of them.
        let mut given = before.clone();
        for look in &mut given {
            if looks.is_none() || look.body.is_none() {
                look.material = None;
                look.appearance = None;
                look.faces.clear();
                look.grain = None;
                look.face_materials.clear();
            }
        }
        // The print orientations given (mitcad#2910), by body number.
        let mut downs: BTreeMap<u32, PrintDown> = BTreeMap::new();
        // What each body the source shows now gets as its print appearance
        // (mitcad#6169), by body number; none for one without.
        let mut prints: BTreeMap<u32, Option<PrintAppearance>> = BTreeMap::new();
        for (look, number) in looks.iter().flatten().zip(numbers) {
            let (material, appearance) = self.take_source_look(look);
            let faces = self.take_part_faces(part, look);
            let at = number as usize;
            if given.len() <= at {
                given.resize_with(at + 1, LinkLook::default);
            }
            // The name recorded stays: it follows the evaluated part
            // (`DocState::follow_part_names`, mitcad#6286).
            let now = &mut given[at];
            now.body.clone_from(&look.body);
            now.made_at = look.made_at;
            now.material = material;
            now.appearance = appearance;
            now.faces = faces.looks;
            now.face_materials = faces.materials;
            now.grain = look.grain.map(|grain| grain.0);
            if let Some(down) = look.print_down {
                downs.insert(number, down);
            }
            let print = look.print_appearance.as_ref().map(|print| {
                print.named(|face| print.part_face(face).map(|name| part_face(part, name)))
            });
            prints.insert(number, print);
        }
        for (now, number) in given.iter().zip(0u32..) {
            let was = before.get(number as usize).cloned().unwrap_or_default();
            let uid = BodyUid::new(part, number);
            let mut attributes = self.body_attributes.get(&uid).cloned().unwrap_or_default();
            follow_link_look(&mut attributes, part, &was, now);
            take_print_down(&mut attributes, downs.get(&number).copied());
            // A body the source does not show now keeps its relief too.
            if let Some(print) = prints.remove(&number) {
                take_print_appearance(&mut attributes, print);
            } else if looks.is_none() || now.body.is_none() {
                take_print_appearance(&mut attributes, None);
            }
            if attributes.is_default() {
                self.body_attributes.remove(&uid);
            } else {
                self.body_attributes.insert(uid, attributes);
            }
        }
        while given.last() == Some(&LinkLook::default()) {
            given.pop();
        }
        if let Some(link) = self
            .assembly
            .component_mut(component)
            .and_then(|c| c.link.as_mut())
        {
            link.given = given;
            link.looks = true;
            link.grain = true;
        }
    }

    /// The ids of this design's materials and appearances for what a
    /// source gives the bodies of the BUILD part `part` (mitcad#6280),
    /// brought in as they are needed: one entry per body, by its number (a
    /// BUILD part has no link, so its bodies are numbered by their places,
    /// `Assembly::part_numbers`); none when the source gives nothing. A
    /// grain direction is not among it: a BUILD part has its panel's Grain.
    pub(super) fn take_build_part_looks(
        &mut self,
        part: FeatureUid,
        looks: &PartLooks,
    ) -> Vec<LinkLook> {
        let mut given = Vec::new();
        for look in looks.iter().flatten() {
            let (material, appearance) = self.take_source_look(look);
            let faces = self.take_part_faces(part, look);
            given.push(LinkLook {
                body: look.body.clone(),
                material,
                appearance,
                faces: faces.looks,
                face_materials: faces.materials,
                ..LinkLook::default()
            });
        }
        given
    }

    /// The bodies of the BUILD part `part` take what their source gives
    /// them now (`given`) where they still have what it gave them before
    /// (`before`), by the rules of a linked part's ([`follow_link_look`],
    /// mitcad#6280).
    pub(super) fn follow_build_part_looks(
        &mut self,
        part: FeatureUid,
        before: &[LinkLook],
        given: &[LinkLook],
    ) {
        let none = LinkLook::default();
        for (i, number) in (0..before.len().max(given.len())).zip(0u32..) {
            let uid = BodyUid::new(part, number);
            let mut attributes = self.body_attributes.get(&uid).cloned().unwrap_or_default();
            follow_link_look(
                &mut attributes,
                part,
                before.get(i).unwrap_or(&none),
                given.get(i).unwrap_or(&none),
            );
            if attributes.is_default() {
                self.body_attributes.remove(&uid);
            } else {
                self.body_attributes.insert(uid, attributes);
            }
        }
    }

    /// What the link of `component`, made by a derived part, records of the
    /// part's bodies (`ExternalLink::given`); none for a component without
    /// a link (a BUILD part).
    fn part_given(&self, component: ComponentUid) -> &[LinkLook] {
        self.assembly
            .component(component)
            .and_then(|c| c.link.as_ref())
            .map(|link| link.given.as_slice())
            .unwrap_or_default()
    }

    /// The components linked with options, each with the derived part that
    /// makes it. A BUILD part is not linked.
    pub(super) fn linked_option_parts(&self) -> Vec<(ComponentUid, FeatureUid)> {
        self.assembly
            .components
            .iter()
            .filter(|c| c.build.is_none() && c.link.is_some())
            .filter_map(|c| Some((c.uid, self.options_part(c.uid)?)))
            .collect()
    }

    /// Whether the link of `component` records each of `bodies`, the bodies
    /// of its source its part has (empty for a number no body has).
    pub(super) fn knows_part_bodies(&self, component: ComponentUid, bodies: &[String]) -> bool {
        let given = self.part_given(component);
        bodies
            .iter()
            .filter(|body| !body.is_empty())
            .all(|body| given.iter().any(|look| look.body.as_ref() == Some(body)))
    }

    /// The link of `component` records the bodies of its source that the
    /// bodies of its derived part are, `bodies` by number as the part was
    /// evaluated (empty for a number no body has), those it does not record
    /// yet under the numbers they have (mitcad#6305): from then on each has
    /// that number, whichever others the source shows.
    pub(super) fn record_part_bodies(
        &mut self,
        component: ComponentUid,
        bodies: &[String],
    ) -> Recorded {
        if self.knows_part_bodies(component, bodies) {
            return Recorded::Known;
        }
        let Some(link) = self
            .assembly
            .component_mut(component)
            .and_then(|c| c.link.as_mut())
        else {
            return Recorded::Known;
        };
        let given = &mut link.given;
        let looks = given.len();
        let unnamed = given.iter().all(|look| look.body.is_none());
        let mut recorded = Recorded::Known;
        for (i, body) in bodies.iter().enumerate() {
            if body.is_empty() || given.iter().any(|look| look.body.as_ref() == Some(body)) {
                continue;
            }
            if given.len() <= i {
                given.resize_with(i + 1, LinkLook::default);
            }
            if given[i].body.is_none() {
                given[i].body = Some(body.clone());
                recorded = Recorded::New;
            }
        }
        if recorded == Recorded::New && unnamed && looks != 0 && looks != bodies.len() {
            recorded = Recorded::Stale;
        }
        recorded
    }

    /// The links of the components linked with options record the bodies
    /// their parts have in `result`, the evaluation before an edit
    /// ([`DocState::record_part_bodies`]), so that the edit's own evaluation
    /// gives each its number: a design saved before mitcad#6305 records
    /// none. The components whose bodies show the looks of others
    /// ([`Recorded::Stale`]).
    pub(super) fn record_evaluated_bodies<S>(
        &mut self,
        result: &Recomputed<S>,
    ) -> BTreeSet<ComponentUid> {
        let linked = self.linked_option_parts();
        if linked.is_empty() {
            return BTreeSet::new();
        }
        let shown = part_sources(result);
        linked
            .into_iter()
            .filter(|(component, part)| {
                shown.get(part).is_some_and(|bodies| {
                    self.record_part_bodies(*component, bodies) == Recorded::Stale
                })
            })
            .map(|(component, _)| component)
            .collect()
    }

    /// The source of the derived part of `component` was replaced by
    /// another design, which shows the bodies `shown` (empty texts are
    /// none): when the link records none of them, the design has nothing
    /// the numbers are of, and its bodies are numbered by their places from
    /// now on (a library part made anew), as before mitcad#6305. Whether
    /// they are.
    pub(super) fn forget_part_bodies(&mut self, component: ComponentUid, shown: &[String]) -> bool {
        let given = self.part_given(component);
        let mut shown = shown.iter().filter(|body| !body.is_empty()).peekable();
        if shown.peek().is_none()
            || given.iter().all(|look| look.body.is_none())
            || shown.any(|body| given.iter().any(|look| look.body.as_ref() == Some(body)))
        {
            return false;
        }
        if let Some(link) = self
            .assembly
            .component_mut(component)
            .and_then(|c| c.link.as_mut())
        {
            for look in &mut link.given {
                look.body = None;
            }
        }
        true
    }

    /// The print orientations of the bodies of the feature `feature`, which
    /// evaluation reads (print-shaped holes, a Split for the print bed).
    pub(super) fn print_orientations(
        &self,
        feature: FeatureUid,
    ) -> Vec<(BodyUid, super::PrintOrientation)> {
        self.body_attributes
            .iter()
            .filter(|(body, _)| body.feature == feature)
            .filter_map(|(body, attributes)| {
                Some((*body, super::PrintOrientation::of(attributes)?))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// mitcad#7699: a filament made from a built-in one keeps its reference
    /// and values, and is a material of its own all the same; a material
    /// without print settings is found by its reference under another name.
    #[test]
    fn a_filament_made_from_another_is_not_taken_for_it() {
        let made_from = |id: &str| {
            let mut own = material::built_in_material(id).unwrap().clone();
            assert!(own.reference.is_some(), "{id}");
            own.id = "own".to_owned();
            own.name = "Own".to_owned();
            own.based_on = Some(id.to_owned());
            own
        };
        let mut state = DocState::default();
        let filament = made_from("pla");
        assert!(filament.has_print_settings());
        assert_eq!(state.take_material(&filament, None), "own");
        assert_eq!(state.materials[0].name, "Own");
        assert_eq!(state.materials[0].filament, filament.filament);
        // Found again, and the built-in stays itself.
        assert_eq!(state.take_material(&filament, None), "own");
        let pla = material::built_in_material("pla").unwrap().clone();
        assert_eq!(state.take_material(&pla, None), "pla");
        assert_eq!(state.materials.len(), 1);

        let mut state = DocState::default();
        assert_eq!(state.take_material(&made_from("steel"), None), "steel");
        assert!(state.materials.is_empty());
    }

    /// mitcad#6283: every value that calculates something is compared, a
    /// value not given agrees only with one not given, and a material
    /// library's reference alone does not make two the same.
    #[test]
    fn a_material_of_another_value_is_one_of_its_own() {
        let mut steel = material::built_in_material("steel").unwrap().clone();
        steel.id = "s355j2".to_owned();
        steel.name = "S355J2".to_owned();
        steel.properties.stress_strain_curve = vec![[0.002, 355.0], [0.05, 470.0]];
        steel.properties.sn_curve = vec![[1e3, 420.0], [1e6, 235.0]];
        assert!(steel.reference.is_some());
        let mut others = Vec::new();
        for def in &material::PROPERTY_DEFS {
            let value = steel.properties.get(def.key);
            let mut other = steel.clone();
            other
                .properties
                .set(def.key, Some(value.unwrap_or(1.0) * 0.9));
            others.push((def.key, other));
            if value.is_some() {
                let mut none = steel.clone();
                none.properties.set(def.key, None);
                others.push((def.key, none));
            }
        }
        let mut curve = steel.clone();
        curve.properties.stress_strain_curve[1][1] = 450.0;
        others.push(("stress_strain_curve", curve));
        // mitcad#6646: the S-N curve counts as well: another stress, other
        // cycles, or none.
        for sn_curve in [
            vec![[1e3, 420.0], [1e6, 190.0]],
            vec![[1e3, 420.0], [2e6, 235.0]],
            Vec::new(),
        ] {
            let mut other = steel.clone();
            other.properties.sn_curve = sn_curve;
            others.push(("sn_curve", other));
        }
        for (key, other) in others {
            for (first, second) in [(&steel, &other), (&other, &steel)] {
                let mut state = DocState::default();
                assert_eq!(state.take_material(first, None), "s355j2", "{key}");
                assert_eq!(state.take_material(second, None), "s355j2_2", "{key}");
                assert_eq!(state.materials[1].name, "S355J2 (2)", "{key}");
                assert_eq!(state.materials[1].properties, second.properties, "{key}");
                // Both are found again.
                assert_eq!(state.take_material(second, None), "s355j2_2", "{key}");
                assert_eq!(state.take_material(first, None), "s355j2", "{key}");
                assert_eq!(state.materials.len(), 2, "{key}");
            }
        }
    }
}
