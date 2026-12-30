// SPDX-License-Identifier: MIT
//! The walls an ordinary cut leaves in a sheet, by the cut's own names and
//! by the sheet's (mitcad#7447).
//!
//! A hole an Extrude cuts into a sheet has the cut's own wall,
//! `F5:side(c1)`. A later sheet feature builds the sheet again from its
//! regions and names the same wall by the region's curve there,
//! `F3:sheet_side0(F5:sheet_curve(0))`. The sheet's state keeps which wall
//! each such curve was read from
//! ([`crate::sheet::SheetState::cut_walls`]), so a name that finds nothing is
//! compared with the body's names after both are written by the cut's own
//! ones ([`OwnNames::own`]): a reference by either name finds the wall under
//! the other, also as a name in a key (a rounding of the hole's rim).
//!
//! What is kept by a face's name on a body (its colour, its filament
//! material, its print settings) finds the wall the same way
//! ([`FaceFinder`], mitcad#7450), and is kept by the cut's own name
//! ([`FaceFinder::kept_name`]): the curves are numbered anew when a hole of
//! the cut goes, so by the sheet's name a colour could end on another hole.
//!
//! A cut across a bend leaves one wall that the rebuilt sheet has in pieces,
//! one in each panel and bend it runs through (mitcad#7766). The cut's name
//! of the wall is then any of them (an edge or a vertex takes the one that
//! meets its other faces); a piece's name is never another piece, and finds
//! the cut's whole wall with the warning that its pieces were joined.
//!
//! **Copies** (mitcad#7797). The copy of a sheet that a mirror or a pattern
//! made has the copier's names, `F6:inst1(F5:side(c1))` and
//! `F6:inst1(F3:sheet_back(0))`, until a sheet feature builds it again: then
//! it has the names of the original's sheet, `F3:sheet_side0(
//! F5:sheet_curve(0))` and `F3:sheet_back(0)`. So what a name of a sheet
//! means depends on the body it is on, and names are read for that body
//! ([`CutWalls::on`], [`OwnNames::on`]): on a copy the one name of a wall is
//! the copier's ([`CutWall::copy`]), and a surface of the sheet is the
//! copiers' ([`SheetState::copiers`]) of it. Where a join makes one sheet of
//! a sheet and its copy, each wall keeps the name of its own. The original's
//! name of a wall, by which a design made before kept what is on the copy's,
//! still means the copy's on the copy itself ([`OwnNames::meant`]).
//!
//! Read for no body, a sheet and its copy tell walls of the same names. Of
//! those in one sheet the names mean the target's ([`named_walls`]); the
//! other's are known with the body they were on ([`CutWall::of`],
//! mitcad#7790).
//!
//! Only what the state tells is taken. A curve whose sheets tell different
//! walls of it (one cut through several sheets numbers its curves in each),
//! and one without a record, stays unknown and its reference lost.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use super::renamed::{faces_found, named_faces};
use crate::body_history::{Copier, copy_of};
use crate::copied_faces::copied;
use crate::ids::{BodyUid, FeatureUid};
use crate::recompute::{FeatureResult, Recomputed};
use crate::sheet::{
    BendId, CutWall, PanelId, SheetChange, SheetCurveId, SheetDomainRef, SheetState, SheetStates,
};
use crate::topo::{EdgeName, FaceName, RoleKey, VertexName};

/// The records that tell the walls of cuts; none where a caller has no
/// sheets at hand.
#[derive(Clone, Copy, Default)]
pub(crate) struct CutWalls<'a> {
    records: Records<'a>,
    /// The body whose names are read ([`CutWalls::on`]).
    on: Option<BodyUid>,
}

#[derive(Clone, Copy, Default)]
enum Records<'a> {
    #[default]
    None,
    /// Of the sheets at a place on the timeline.
    Sheets(&'a SheetStates),
    /// Read before, also of sheets that are gone since
    /// ([`OwnNames::of_results`]).
    Read(&'a OwnNames),
}

impl<'a> CutWalls<'a> {
    pub(crate) const NONE: CutWalls<'static> = CutWalls {
        records: Records::None,
        on: None,
    };

    pub(crate) fn of(sheets: Option<&'a SheetStates>) -> Self {
        Self {
            records: sheets.map_or(Records::None, Records::Sheets),
            on: None,
        }
    }

    pub(crate) fn read(own: &'a OwnNames) -> Self {
        Self {
            records: Records::Read(own),
            on: own.on,
        }
    }

    /// For the names on `body`, which mean its own walls where it is a copy of
    /// a sheet or has one in it (mitcad#7797).
    pub(crate) fn on(self, body: BodyUid) -> Self {
        Self {
            on: Some(body),
            ..self
        }
    }
}

/// How deep names in keys are followed; a name nested deeper stays as it is
/// and finds nothing.
const DEPTH: usize = 32;

/// The domain, the feature and the number of the generated curve a wall of
/// a rebuilt sheet is named by (`F3:sheet_side0(F5:sheet_curve(0))`); None
/// for any other name.
pub(crate) fn sheet_wall(name: &FaceName) -> Option<(SheetDomainRef, (FeatureUid, u32))> {
    let feature = name.feature;
    let domain = if let Some(slot) = name.role.strip_prefix("sheet_bend_side") {
        SheetDomainRef::Bend(BendId {
            feature,
            slot: slot.parse().ok()?,
        })
    } else {
        SheetDomainRef::Panel(PanelId {
            feature,
            slot: name.role.strip_prefix("sheet_side")?.parse().ok()?,
        })
    };
    let Some(RoleKey::Face(curve)) = &name.key else {
        return None;
    };
    match curve.key {
        Some(RoleKey::Index(slot)) if curve.role == "sheet_curve" => {
            Some((domain, (curve.feature, slot)))
        }
        _ => None,
    }
}

/// Whether a face has a name that building a sheet gives it: a front or back
/// surface of a panel or a bend, or a wall along a boundary curve.
fn is_sheet_name(name: &FaceName) -> bool {
    match &name.key {
        Some(RoleKey::Index(_)) => matches!(
            name.role.as_str(),
            "sheet_front" | "sheet_back" | "sheet_bend_front" | "sheet_bend_back"
        ),
        Some(RoleKey::Face(curve)) => {
            curve.role == "sheet_curve"
                && (name.role.starts_with("sheet_side") || name.role.starts_with("sheet_bend_side"))
        }
        _ => false,
    }
}

/// The one name all of `walls` are; None for none or different ones.
fn one<'a>(mut walls: impl Iterator<Item = &'a FaceName>) -> Option<&'a FaceName> {
    let first = walls.next()?;
    walls.all(|wall| wall == first).then_some(first)
}

/// Those of a sheet's records that the cuts' names mean, read for no body: of
/// walls with one name, which a join brought from several bodies or copies,
/// the first one's. A join lists the target's own first.
pub(crate) fn named_walls(walls: &[CutWall]) -> impl Iterator<Item = &CutWall> {
    let joined = walls
        .iter()
        .any(|wall| wall.of.is_some() || wall.copy.is_some());
    let mut first: HashMap<&FaceName, (Option<BodyUid>, Option<&FaceName>)> = HashMap::new();
    walls.iter().filter(move |&wall| {
        let whose = (wall.of, wall.copy.as_ref());
        !joined || *first.entry(&wall.face).or_insert(whose) == whose
    })
}

/// The one of a sheet's records `walls` that tells the wall `name` of the
/// rebuilt sheet, as [`OwnNames::own`] reads them; None where none or
/// different ones do.
pub(crate) fn record<'w>(
    walls: impl Iterator<Item = &'w CutWall>,
    name: &FaceName,
) -> Option<&'w CutWall> {
    let (domain, (feature, slot)) = sheet_wall(name)?;
    let curve = SheetCurveId::Generated { feature, slot };
    let known: Vec<&CutWall> = walls.filter(|wall| wall.curve == curve).collect();
    let here = known.iter().any(|wall| wall.domain == domain);
    let mut told = known
        .into_iter()
        .filter(|wall| !here || wall.domain == domain);
    let first = told.next()?;
    told.all(|wall| wall.name() == first.name() && wall.of == first.of)
        .then_some(first)
}

/// A generated curve: the feature it is of and its number.
type Curve = (FeatureUid, u32);

/// Walls by the generated curves the sheets name them by, each with the domain
/// it is on.
type Curves = BTreeMap<Curve, Vec<(SheetDomainRef, FaceName)>>;

fn add(curves: &mut Curves, wall: &CutWall, name: &FaceName) {
    if let SheetCurveId::Generated { feature, slot } = wall.curve {
        let known = curves.entry((feature, slot)).or_default();
        if !known
            .iter()
            .any(|(domain, face)| *domain == wall.domain && face == name)
        {
            known.push((wall.domain, name.clone()));
        }
    }
}

/// The cut's wall a wall of a rebuilt sheet is: the one recorded for its curve
/// in its domain, else, where a later feature divided the panel and gave the
/// wall to a new one, the one every record of the curve tells.
fn wall_of<'c>(curves: &'c Curves, name: &FaceName) -> Option<&'c FaceName> {
    let (domain, curve) = sheet_wall(name)?;
    let known = curves.get(&curve)?;
    if known.iter().any(|(d, _)| *d == domain) {
        one(known
            .iter()
            .filter(|(d, _)| *d == domain)
            .map(|(_, face)| face))
    } else {
        one(known.iter().map(|(_, face)| face))
    }
}

/// What the sheets' records tell.
#[derive(Debug, Default)]
struct Told {
    /// Of all sheets, by the cuts' own names.
    walls: Curves,
    /// Of each sheet that is a copy, or has one in it.
    copies: BTreeMap<BodyUid, OnCopy>,
    /// The sheets' walls that are pieces of one wall of a cut.
    pieces: BTreeSet<(SheetDomainRef, Curve)>,
}

/// What the sheet of a copy tells of the names on it (mitcad#7797).
#[derive(Debug, Default)]
struct OnCopy {
    /// The features that copied the sheet, outermost first; none for a sheet
    /// that a copy was joined into.
    copiers: Vec<Copier>,
    /// Its walls, each by the one name it has there.
    walls: Curves,
    /// Those the copiers copied, by the originals' names.
    originals: Vec<(FaceName, FaceName)>,
}

impl Told {
    fn add(&mut self, body: BodyUid, state: &SheetState, copies: bool) {
        for wall in named_walls(&state.cut_walls) {
            add(&mut self.walls, wall, &wall.face);
        }
        // Walls of one face of a cut are its pieces (mitcad#7766): of one
        // body or copy, by the name the face has there.
        let mut sheet = BTreeMap::<_, BTreeSet<_>>::new();
        for wall in &state.cut_walls {
            if let SheetCurveId::Generated { feature, slot } = wall.curve {
                sheet
                    .entry((wall.name(), wall.of))
                    .or_default()
                    .insert((wall.domain, (feature, slot)));
            }
        }
        for pieces in sheet.into_values().filter(|pieces| pieces.len() > 1) {
            self.pieces.extend(pieces);
        }
        let is_copy = !state.copiers.is_empty();
        if !copies || !(is_copy || state.cut_walls.iter().any(|wall| wall.copy.is_some())) {
            return;
        }
        let on = self.copies.entry(body).or_default();
        if is_copy {
            on.copiers.clone_from(&state.copiers);
        }
        for wall in &state.cut_walls {
            add(&mut on.walls, wall, wall.name());
            if let Some(copy) = &wall.copy
                && wall.of.is_none()
                && copied_by(copy, &wall.face, &state.copiers)
            {
                let known = (wall.face.clone(), copy.clone());
                if !on.originals.contains(&known) {
                    on.originals.push(known);
                }
            }
        }
    }
}

/// Whether `copy` is the copy of `face` that the first of `copiers`, outermost
/// first, made.
fn copied_by(copy: &FaceName, face: &FaceName, copiers: &[Copier]) -> bool {
    let mut inner = copy;
    for (copier, role) in copiers {
        let Some(within) = copied(inner) else {
            break;
        };
        if inner.feature != *copier || inner.role != *role {
            return false;
        }
        inner = within;
        if inner == face {
            return true;
        }
    }
    false
}

/// `name` without the copies `under`, outermost first, which it is named
/// after; None where it is not.
fn without(name: &FaceName, under: &[&FaceName]) -> Option<FaceName> {
    let mut inner = name;
    for copy in under {
        if inner.feature != copy.feature || inner.role != copy.role {
            return None;
        }
        inner = copied(inner)?;
    }
    Some(inner.clone())
}

/// The cuts' own names of the walls the sheets name by generated curves. Read
/// once, and kept by whoever asks for the names on several bodies
/// ([`OwnNames::on`]).
#[derive(Debug, Clone, Default)]
pub(crate) struct OwnNames {
    told: Arc<Told>,
    on: Option<BodyUid>,
}

/// How a name in a name is read ([`OwnNames::own`]).
#[derive(Clone, Copy)]
struct Reading<'r> {
    depth: usize,
    /// The copies the name is in, outermost first.
    under: &'r [&'r FaceName],
    /// It is a reference, not the name of a face that is there.
    reference: bool,
}

impl OwnNames {
    pub(crate) fn of(walls: CutWalls<'_>) -> Self {
        let on = walls.on;
        let mut told = Told::default();
        match walls.records {
            Records::None => {}
            Records::Read(own) => {
                let told = Arc::clone(&own.told);
                return Self { told, on };
            }
            Records::Sheets(sheets) => {
                for (body, state) in sheets {
                    let copies = on.is_none_or(|on| on == *body);
                    told.add(*body, &state.value, copies);
                }
            }
        }
        Self {
            told: Arc::new(told),
            on,
        }
    }

    /// What any feature's result up to the marker recorded, also of a sheet
    /// that is gone since: a tool a Combine used up, whose colours its faces
    /// keep.
    pub(crate) fn of_history<S>(result: &Recomputed<S>) -> Self {
        Self::of_results(&result.results)
    }

    /// [`Self::of_history`] of the features' results themselves.
    pub(crate) fn of_results<S>(results: &[FeatureResult<S>]) -> Self {
        let mut told = Told::default();
        for (body, change) in results
            .iter()
            .filter_map(|r| r.output.as_ref())
            .flat_map(|output| &output.sheets)
        {
            if let SheetChange::Set(state) = change {
                told.add(*body, state, true);
            }
        }
        Self {
            told: Arc::new(told),
            on: None,
        }
    }

    /// For the names on `body` ([`CutWalls::on`]).
    pub(crate) fn on(&self, body: BodyUid) -> Self {
        Self {
            told: Arc::clone(&self.told),
            on: Some(body),
        }
    }

    fn on_copy(&self) -> Option<&OnCopy> {
        self.told.copies.get(&self.on?)
    }

    /// Whether the body whose names are read is a copy of a sheet, or has one
    /// in it, so that its walls are told from the original's.
    pub(crate) fn is_of_copy(&self) -> bool {
        self.on_copy().is_some()
    }

    /// Whether there is any sheet of which [`Self::is_of_copy`] is true.
    pub(crate) fn any_copies(&self) -> bool {
        !self.told.copies.is_empty()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.told.walls.is_empty() && !self.is_of_copy()
    }

    /// `name` with every wall of a rebuilt sheet in it, itself or in its
    /// keys, by the cut's own name; as it is where there is none. The piece
    /// numbers of later splits follow the wall's own. On a copy of a sheet the
    /// name is the copy's, that of a surface too (mitcad#7797).
    pub(crate) fn own(&self, name: &FaceName) -> FaceName {
        self.read(name, false)
    }

    /// [`Self::own`] of a reference to a face: on a copy of a sheet the
    /// original's name of a wall means the copy's, as in designs made before
    /// the two were told apart.
    pub(crate) fn meant(&self, reference: &FaceName) -> FaceName {
        self.read(reference, true)
    }

    fn read(&self, name: &FaceName, reference: bool) -> FaceName {
        self.own_within(
            name,
            Reading {
                depth: DEPTH,
                under: &[],
                reference,
            },
        )
    }

    fn own_within(&self, name: &FaceName, reading: Reading<'_>) -> FaceName {
        let Some(depth) = reading.depth.checked_sub(1) else {
            return name.clone();
        };
        let reading = Reading { depth, ..reading };
        if let Some(wall) = self.wall(name, reading) {
            return wall;
        }
        let key = match &name.key {
            Some(RoleKey::Face(face)) => {
                let mut under = reading.under.to_vec();
                if copied(name).is_some() {
                    under.push(name);
                }
                let within = Reading {
                    under: &under,
                    ..reading
                };
                RoleKey::Face(Box::new(self.own_within(face, within)))
            }
            Some(RoleKey::Edge(edge)) => {
                let [a, b] = edge.faces();
                let mut own =
                    EdgeName::new(self.own_within(a, reading), self.own_within(b, reading));
                own.index = edge.index;
                RoleKey::Edge(Box::new(own))
            }
            Some(RoleKey::Vertex(vertex)) => {
                let faces = vertex.faces().iter().map(|f| self.own_within(f, reading));
                let Some(mut own) = VertexName::new(faces) else {
                    return name.clone();
                };
                own.index = vertex.index;
                RoleKey::Vertex(Box::new(own))
            }
            Some(
                RoleKey::Segment(_) | RoleKey::Region(_) | RoleKey::Index(_) | RoleKey::Panel(_),
            )
            | None => return name.clone(),
        };
        let mut own = name.clone();
        own.key = Some(key);
        own
    }

    /// What `name` itself, not a name in its key, is by another name: a wall
    /// or, on a copy, a surface of a rebuilt sheet.
    fn wall(&self, name: &FaceName, reading: Reading<'_>) -> Option<FaceName> {
        // With the piece numbers `name` has beyond those of `known`.
        let pieces = |mut own: FaceName, known: usize| {
            own.split.extend_from_slice(&name.split[known..]);
            own
        };
        let on = self.on_copy();
        if let Some(on) = on {
            // The whole name on this body, less the copies `name` is in.
            let here = |own: FaceName| without(&own, reading.under).unwrap_or(own);
            if let Some(wall) = wall_of(&on.walls, name) {
                let whole = Reading {
                    under: &[],
                    reference: false,
                    ..reading
                };
                return Some(pieces(here(self.own_within(wall, whole)), 0));
            }
            if reading.reference && reading.under.is_empty() {
                let mut originals = on.originals.iter();
                if let Some((face, copy)) = originals.find(|(face, _)| name.matches(face)) {
                    return Some(pieces(copy.clone(), face.split.len()));
                }
            }
        }
        if let Some(wall) = wall_of(&self.told.walls, name) {
            let wall = self.own_within(
                wall,
                Reading {
                    reference: false,
                    ..reading
                },
            );
            return Some(pieces(wall, 0));
        }
        let copiers = &on?.copiers;
        if copiers.is_empty() || !is_sheet_name(name) {
            return None;
        }
        let mut whole = name.clone();
        whole.split.clear();
        without(&copy_of(&whole, copiers), reading.under).map(|own| pieces(own, 0))
    }

    /// Whether the sheet's names `a` and `b`, of one wall of a cut, are of
    /// different pieces of it, themselves or in the faces they were made of.
    fn apart(&self, a: &FaceName, b: &FaceName) -> bool {
        match (sheet_wall(a), sheet_wall(b)) {
            (Some(a), Some(b)) => {
                let pieces = &self.told.pieces;
                a.1 != b.1 || (a.0 != b.0 && pieces.contains(&a) && pieces.contains(&b))
            }
            _ => match (&a.key, &b.key) {
                (Some(RoleKey::Face(a)), Some(RoleKey::Face(b))) => self.apart(a, b),
                _ => false,
            },
        }
    }

    /// Whether `reference` is a piece the sheet had of a cut's wall and
    /// `found` the whole wall, as the cut left it.
    pub(super) fn joined(&self, reference: &FaceName, found: &FaceName) -> bool {
        sheet_wall(found).is_none()
            && sheet_wall(reference).is_some_and(|piece| self.told.pieces.contains(&piece))
    }

    /// The names of the faces (each face's names together) that are the
    /// wall `reference` means, by the cuts' own names: in text order, each
    /// without the piece numbers it has beyond the reference's, so that the
    /// pieces of one wall count once.
    pub(crate) fn found(&self, faces: &[Vec<FaceName>], reference: &FaceName) -> Vec<FaceName> {
        let meant = self.meant(reference);
        let mut found: Vec<FaceName> = faces
            .iter()
            .filter_map(|names| {
                names.iter().find_map(|name| {
                    let own = self.own(name);
                    (own.matches(&meant) && !self.apart(name, reference)).then(|| {
                        let later = own.split.len() - meant.split.len();
                        let mut base = name.clone();
                        base.split.truncate(name.split.len().saturating_sub(later));
                        base
                    })
                })
            })
            .collect();
        found.sort();
        found.dedup();
        found
    }

    /// Every name of the faces by the cuts' own names, each in its place.
    pub(crate) fn listed(&self, faces: &[Vec<FaceName>]) -> Vec<Vec<FaceName>> {
        faces.iter().map(|names| self.own_names(names)).collect()
    }

    /// The names of one face by the cuts' own names, each in its place.
    pub(crate) fn own_names(&self, names: &[FaceName]) -> Vec<FaceName> {
        names.iter().map(|name| self.own(name)).collect()
    }

    /// [`Self::listed`] of names as text; one that is no face name stays.
    pub(crate) fn texts(&self, faces: &[Vec<String>]) -> Vec<Vec<String>> {
        let own = |name: &String| {
            name.parse::<FaceName>()
                .map_or_else(|_| name.clone(), |face| self.own(&face).to_string())
        };
        faces
            .iter()
            .map(|names| names.iter().map(own).collect())
            .collect()
    }
}

/// Finds the faces that names kept with a body mean among the faces of its
/// shape (each face's names together), with the sheets' records of cuts'
/// walls (mitcad#7450), read for the body the shape is of ([`OwnNames::on`]).
/// Reads the records once for all the names it is asked.
pub(crate) struct FaceFinder<'a, 'o> {
    faces: &'a [Vec<FaceName>],
    own: &'o OwnNames,
    /// `faces` by the cuts' own names, once a name needs them.
    listed: OnceCell<Vec<Vec<FaceName>>>,
}

impl<'a, 'o> FaceFinder<'a, 'o> {
    pub(crate) fn new(faces: &'a [Vec<FaceName>], own: &'o OwnNames) -> Self {
        Self {
            faces,
            own,
            listed: OnceCell::new(),
        }
    }

    /// The faces it finds among.
    pub(crate) fn faces(&self) -> &'a [Vec<FaceName>] {
        self.faces
    }

    fn listed(&self) -> &[Vec<FaceName>] {
        self.listed.get_or_init(|| self.own.listed(self.faces))
    }

    /// The faces with the name, else those that are the cut's wall it means
    /// under its other name; none that is only like it.
    pub(crate) fn named(&self, reference: &FaceName) -> Vec<(usize, &'a FaceName)> {
        match named_faces(self.faces, reference) {
            Ok(found) => found,
            Err(_) => self.other_named(reference),
        }
    }

    fn other_named(&self, reference: &FaceName) -> Vec<(usize, &'a FaceName)> {
        if self.own.is_empty() {
            return Vec::new();
        }
        let meant = self.own.meant(reference);
        self.faces
            .iter()
            .zip(self.listed())
            .enumerate()
            .filter_map(|(i, (names, own))| {
                let at = own.iter().position(|name| name.matches(&meant))?;
                Some((i, &names[at]))
            })
            .collect()
    }

    /// The faces a name finds (each face's index and the name of it that it
    /// finds): those [`Self::named`], else those most like it, as
    /// [`faces_found`] takes them.
    pub(crate) fn found(&self, reference: &FaceName) -> Vec<(usize, &'a FaceName)> {
        let named = self.named(reference);
        if !named.is_empty() {
            return named;
        }
        let alike = faces_found(self.faces, reference);
        if !alike.is_empty() || self.own.is_empty() {
            return alike;
        }
        // A sketch change renamed the cut's wall too: the walls most like it
        // by the cuts' own names.
        let listed = self.listed();
        faces_found(listed, &self.own.meant(reference))
            .into_iter()
            .filter_map(|(i, name)| {
                let at = listed[i].iter().position(|own| own == name)?;
                Some((i, &self.faces[i][at]))
            })
            .collect()
    }

    /// The name to keep something on the face `name` by, None where it names
    /// no face; `there`: whether the kernel finds one by it. The cut's own
    /// name of a cut's wall, which another hole never gets, where that names
    /// the same faces; else `name`.
    pub(crate) fn kept_name(&self, name: &FaceName, there: bool) -> Option<FaceName> {
        let as_given = || there.then(|| name.clone());
        if self.own.is_empty() {
            return as_given();
        }
        let own = self.own.meant(name);
        if there && own == *name {
            return Some(own);
        }
        let places = |name: &FaceName| -> Vec<usize> {
            self.named(name).into_iter().map(|(i, _)| i).collect()
        };
        let found = places(name);
        if found.is_empty() {
            return as_given();
        }
        Some(if places(&own) == found {
            own
        } else {
            name.clone()
        })
    }
}

#[cfg(test)]
#[path = "cut_walls_tests.rs"]
mod tests;
