// SPDX-License-Identifier: MIT
//! The format's own constraint objects in a drawing's file (mitcad#5117).
//!
//! A file keeps its parametric constraints in objects of the associative
//! framework: a network per space (`ACDBASSOCNETWORK`, under an
//! `ACAD_ASSOCNETWORK` dictionary), a constraint group per connected set
//! of entities (`ACDBASSOC2DCONSTRAINTGROUP`), its dependencies on the
//! entities (`ACDBASSOCGEOMDEPENDENCY`) and on the variables
//! (`ACDBASSOCVALUEDEPENDENCY`), the variables with their names and
//! expressions (`ACDBASSOCVARIABLE`) and the dimensions that show the
//! dimensional constraints (`ACDBASSOCDEPENDENCY` with an
//! `ASSOCDIMDEPENDENCYBODY`). What is known of them, from the files, is in
//! `core/drafting/README.md` ("The format's constraint objects").
//!
//! Their DXF layout is not known: a DXF file's are not read as MitCad
//! constraints, and MitCad's constraints are not written in the format's
//! form. The reader keeps them as raw objects with their dictionaries
//! ([`crate::raw::RawObject`]), the writer writes them back as they were
//! read, and this module counts them for the import's and the export's
//! notes. A `.dwg` drawing's come as proxy objects of their class
//! (`mitcad-dwg`'s DXF groups) that keep their stored bytes, counted by
//! their class's name; those of R2010 are read as MitCad's constraints
//! where MitCad has a form for all a group holds, and the groups kept are
//! left out of a write once the drawing changed what they hold
//! ([`super::native_constraints`]).
//!
//! MitCad's own constraints go in a form of MitCad's own: an `XRECORD`
//! per constraint in the dictionary [`DICTIONARY`] of the named object
//! dictionary, which other programs keep or leave alone and MitCad reads
//! back ([`record_groups`], [`restore`]). A record (after its
//! `AcDbXrecord` marker and cloning flag):
//!
//! - `1` [`MARK`], `70` the form's version (1), `2` the kind's id
//!   (`perpendicular`, `horizontal_distance`);
//! - each part it holds: `330` the entity's handle, `300` the part
//!   (`start`, `vertex 2`), `90` how many numbers follow, then a `40` for
//!   each number of the entity's geometry when written (a line's ends, a
//!   circle's center and radius, `constraint::build::numbers`), so that a
//!   read tells an entity another program changed;
//! - a dimensional one's `301` name, `302` expression, `140` value (the
//!   drawing's unit, radians), `71` form (0 dynamic, 1 annotational), its
//!   label's place (`10`, `20`, `30`) and its dimension style (`340`)
//!   when it has them.
//!
//! A record whose entity is gone or changed, or that does not read, is
//! left out on reading and counted in the import's warnings.

use std::collections::HashSet;

use super::write::{g, gh, gi, gr};
use crate::constraint::build::{has_part, numbers};
use crate::constraint::{Constraint, Dimensional, Form, Kind, Part, Ref};
use crate::handle::Handle;
use crate::raw::{RawGroup, RawObject};
use crate::space::{Drafting, SpaceId};

/// The named object dictionary's entry of MitCad's constraints.
pub const DICTIONARY: &str = "MITCAD_CONSTRAINTS";
/// The first group of each of MitCad's constraint records.
pub const MARK: &str = "MITCAD_CONSTRAINT";
/// The version of the records' form.
const FORM_VERSION: i64 = 1;

/// The DXF name of a constraint group's class.
pub const GROUP: &str = "ACDBASSOC2DCONSTRAINTGROUP";
/// The DXF name of a variable's class: a dimensional constraint's or a
/// user parameter's name and expression.
pub const VARIABLE: &str = "ACDBASSOCVARIABLE";

/// The format's constraint objects of a drawing, counted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FileConstraints {
    /// Constraint groups: each holds the geometric and dimensional
    /// constraints of the entities it joins.
    pub groups: usize,
    /// Variables: the names and expressions of dimensional constraints and
    /// user parameters.
    pub variables: usize,
}

/// The class of an object by its DXF name: a proxy object's
/// (`ACAD_PROXY_OBJECT`) by its class number (DXF 91: from 500 on, the
/// file's classes in their order), else its own type.
pub fn object_class<'a>(o: &'a RawObject, classes: &'a [Vec<RawGroup>]) -> &'a str {
    if o.kind.trim().eq_ignore_ascii_case("ACAD_PROXY_OBJECT")
        && let Some(number) = o.value(91).and_then(|v| v.trim().parse::<usize>().ok())
        && let Some(class) = number.checked_sub(500).and_then(|i| classes.get(i))
        && let Some(name) = class.iter().find(|g| g.0 == 1)
    {
        return name.1.trim();
    }
    o.kind.trim()
}

pub(super) fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

impl FileConstraints {
    /// Counts the drawing's raw objects of the format's constraint classes
    /// (once per read or write: the objects only, never the entities).
    pub fn of(d: &Drafting) -> FileConstraints {
        let classes = &d.tables.classes;
        let mut out = FileConstraints::default();
        for o in d.objects.iter() {
            let class = object_class(o, classes);
            if class.eq_ignore_ascii_case(GROUP) {
                out.groups += 1;
            } else if class.eq_ignore_ascii_case(VARIABLE) {
                out.variables += 1;
            }
        }
        out
    }

    /// Whether the drawing has none.
    pub fn is_empty(&self) -> bool {
        self.groups == 0 && self.variables == 0
    }

    /// The import's note: the file's constraints are kept, not read.
    pub fn read_note(&self) -> Option<String> {
        if self.groups > 0 {
            Some(format!(
                "{} of the file kept as they are and written back unchanged: they are not \
                 read as constraints, as their layout in the file is not known",
                plural(self.groups, "constraint group", "constraint groups")
            ))
        } else if self.variables > 0 {
            Some(format!(
                "{} of the file kept as they are and written back unchanged: they are not \
                 read, as their layout in the file is not known",
                plural(self.variables, "parameter", "parameters")
            ))
        } else {
            None
        }
    }

    /// The export's note: the file's constraints go back as they came,
    /// without the drawing's edits.
    pub fn write_note(&self) -> Option<String> {
        if self.groups > 0 {
            Some(format!(
                "{} of the file written back as they were read: edits made since are not \
                 in them",
                plural(self.groups, "constraint group", "constraint groups")
            ))
        } else if self.variables > 0 {
            Some(format!(
                "{} of the file written back as they were read",
                plural(self.variables, "parameter", "parameters")
            ))
        } else {
            None
        }
    }
}

/// The export's note on the drawing's own constraints not written
/// (`count` of them, [`not_carried`]).
pub fn not_written_note(count: usize) -> Option<String> {
    (count > 0).then(|| {
        format!(
            "{} not written: an object they hold is no longer in the drawing",
            plural(count, "constraint", "constraints")
        )
    })
}

/// What an export leaves out or writes back unchanged, in words: the
/// drawing's own constraints not written, the file's groups left out as
/// the drawing changed what they hold (with their dynamic constraints'
/// dimensions), and the file's written back as they were read.
pub fn export_notes(d: &Drafting) -> Vec<String> {
    let mut out = Vec::new();
    out.extend(not_written_note(not_carried(d)));
    let stale = super::native_constraints::stale(d);
    out.extend(super::native_constraints::stale_note(stale.groups));
    out.extend(super::native_constraints::stale_dimensions_note(
        stale.dimensions.len(),
    ));
    let mut file = FileConstraints::of(d);
    file.groups = file.groups.saturating_sub(stale.groups);
    out.extend(file.write_note());
    out
}

/// The import's note on MitCad's constraints of the file left out
/// (`count` of them, [`restore`]).
pub fn left_out_note(count: usize) -> Option<String> {
    (count > 0).then(|| {
        format!(
            "{} of the drawing left out: an object they hold was erased or changed by \
             another program",
            plural(count, "constraint", "constraints")
        )
    })
}

// --- MitCad's own form -------------------------------------------------------

/// The drawing's constraints its records cannot carry: those holding an
/// entity no longer in their space (walks the constraints only).
pub fn not_carried(d: &Drafting) -> usize {
    d.constraints
        .iter()
        .filter(|c| {
            let space = d.space(&c.space());
            !c.refs
                .iter()
                .all(|r| space.is_some_and(|s| s.contains(r.entity)))
        })
        .count()
}

/// A constraint's record groups after the `AcDbXrecord` marker and its
/// cloning flag; None when it holds an entity no longer in its space.
pub(crate) fn record_groups(d: &Drafting, c: &Constraint) -> Option<Vec<RawGroup>> {
    let space = d.space(&c.space())?;
    let mut out = vec![g(1, MARK), gi(70, FORM_VERSION), g(2, c.kind.id())];
    for r in &c.refs {
        let e = space.get(r.entity)?;
        let values = numbers(&e.kind);
        out.push(gh(330, r.entity));
        out.push(g(300, r.part.text()));
        out.push(gi(90, values.len() as i64));
        out.extend(values.into_iter().map(|v| gr(40, v)));
    }
    if let Some(dim) = &c.dimensional {
        out.push(g(301, dim.name.clone()));
        out.push(g(302, dim.expression.clone()));
        out.push(gr(140, dim.value));
        let form = match dim.form {
            Form::Dynamic => 0,
            Form::Annotational => 1,
        };
        out.push(gi(71, form));
        if let Some(at) = dim.text_at {
            out.extend([gr(10, at[0]), gr(20, at[1]), gr(30, 0.0)]);
        }
        if let Some(style) = dim.style {
            out.push(gh(340, style));
        }
    }
    Some(out)
}

/// A record read: its kind, the parts with the numbers of their entities
/// when written, a dimensional one's name and the rest.
struct Record {
    kind: Kind,
    refs: Vec<(Ref, Vec<f64>)>,
    dimensional: Option<Dimensional>,
}

/// Reads a record's groups (an `XRECORD`'s, its owner and marker among
/// them); None for one that is not MitCad's or does not read.
fn parse(groups: &[RawGroup]) -> Option<Record> {
    let start = groups
        .iter()
        .position(|x| x.0 == 100 && x.1.trim().eq_ignore_ascii_case("AcDbXrecord"))?
        + 1;
    let mut data = groups[start..].iter().peekable();
    if data.peek().is_some_and(|x| x.0 == 280) {
        data.next();
    }
    let mut take = |code: i32| next_value(&mut data, code);
    if take(1)?.trim() != MARK {
        return None;
    }
    let version: i64 = take(70)?.trim().parse().ok()?;
    if !(1..=FORM_VERSION).contains(&version) {
        return None;
    }
    let kind = Kind::of_id(take(2)?.trim())?;
    let mut refs = Vec::new();
    while let Some(entity) = take(330) {
        let entity = Handle::parse_hex(entity)?;
        let part = Part::parse(take(300)?)?;
        let n: usize = take(90)?.trim().parse().ok()?;
        let mut values = Vec::with_capacity(n.min(64));
        for _ in 0..n {
            values.push(take(40)?.trim().parse::<f64>().ok()?);
        }
        refs.push((Ref::new(entity, part), values));
    }
    let dimensional = match take(301) {
        Some(name) => {
            let name = name.trim().to_owned();
            let expression = take(302)?.trim().to_owned();
            let value: f64 = take(140)?.trim().parse().ok()?;
            let form = match take(71).map(str::trim) {
                Some("1") => Form::Annotational,
                _ => Form::Dynamic,
            };
            let text_at = match take(10) {
                Some(x) => {
                    let x: f64 = x.trim().parse().ok()?;
                    let y: f64 = take(20)?.trim().parse().ok()?;
                    let _ = take(30);
                    Some([x, y])
                }
                None => None,
            };
            let style = take(340).and_then(Handle::parse_hex);
            Some(Dimensional {
                name,
                expression,
                value,
                form,
                text_at,
                style,
            })
        }
        None => None,
    };
    if kind.is_dimensional() != dimensional.is_some() {
        return None;
    }
    Some(Record {
        kind,
        refs,
        dimensional,
    })
}

/// The next group's value when it has the code; else None, the group
/// left for the next look.
fn next_value<'a>(
    data: &mut std::iter::Peekable<std::slice::Iter<'a, RawGroup>>,
    code: i32,
) -> Option<&'a str> {
    data.next_if(|x| x.0 == code).map(|x| x.1.as_str())
}

/// Whether an entity's geometry is as it was written: the same numbers,
/// but for rounding.
fn unchanged(written: &[f64], now: &[f64]) -> bool {
    if written.len() != now.len() {
        return false;
    }
    let size = written
        .iter()
        .chain(now)
        .fold(1.0f64, |m, v| m.max(v.abs()));
    written
        .iter()
        .zip(now)
        .all(|(a, b)| (a - b).abs() <= 1e-9 * size)
}

/// A dictionary's entries: DXF 3 a name, then 350 or 360 its object.
pub(crate) fn entries(groups: &[RawGroup]) -> Vec<(String, Handle)> {
    let mut out = Vec::new();
    let mut name: Option<&str> = None;
    for x in groups {
        match x.0 {
            3 => name = Some(x.1.as_str()),
            350 | 360 => {
                if let (Some(n), Some(h)) = (name.take(), Handle::parse_hex(&x.1)) {
                    out.push((n.trim().to_owned(), h));
                }
            }
            _ => {}
        }
    }
    out
}

fn is_dictionary(o: &RawObject) -> bool {
    o.kind.trim().eq_ignore_ascii_case("DICTIONARY")
}

/// The space an entity is in: the model space, else the paper space that
/// has it.
pub(super) fn space_of(d: &Drafting, entity: Handle) -> Option<SpaceId> {
    if d.model.contains(entity) {
        return Some(SpaceId::Model);
    }
    d.papers
        .iter()
        .find(|(_, s)| s.contains(entity))
        .map(|(key, _)| SpaceId::Paper(key.clone()))
}

/// A record as a constraint of the drawing: None when an entity it holds
/// is gone, has not the part, or was changed since it was written, or
/// when its handle or name is taken.
fn constraint_of(
    d: &Drafting,
    handle: Handle,
    record: Record,
    names: &HashSet<String>,
) -> Option<Constraint> {
    let (least, most) = record.kind.arity();
    if record.refs.len() < least || record.refs.len() > most {
        return None;
    }
    let space = space_of(d, record.refs.first()?.0.entity)?;
    let store = d.space(&space)?;
    for (r, written) in &record.refs {
        let e = store.get(r.entity)?;
        if !has_part(&e.kind, r.part) || !unchanged(written, &numbers(&e.kind)) {
            return None;
        }
    }
    if d.constraints.contains(handle) || space_of(d, handle).is_some() {
        return None;
    }
    let mut dimensional = record.dimensional;
    if let Some(dim) = dimensional.as_mut() {
        if !mitcad_expr::is_valid_name(&dim.name) || names.contains(&dim.name) {
            return None;
        }
        if !dim.value.is_finite() {
            return None;
        }
        if dim.style.is_some_and(|s| !d.tables.dim_styles.contains(s)) {
            dim.style = None;
        }
    }
    Some(Constraint {
        handle,
        paper: match &space {
            SpaceId::Model => None,
            SpaceId::Paper(key) => Some(key.clone()),
        },
        kind: record.kind,
        refs: record.refs.into_iter().map(|(r, _)| r).collect(),
        dimensional,
    })
}

/// Reads MitCad's constraint records back into the drawing's
/// constraints, linked to the entities they hold, and takes the records,
/// their dictionary and its entry out of the drawing's raw objects (the
/// writer writes them anew). How many were left out ([`left_out_note`]).
/// Walks the named object dictionary's entries and the records only.
pub(crate) fn restore(d: &mut Drafting) -> usize {
    let Some(root) = d
        .objects
        .iter()
        .find(|o| is_dictionary(o) && o.value(330).is_some_and(|v| v.trim() == "0"))
        .map(|o| o.handle)
    else {
        return 0;
    };
    let dicts: Vec<Handle> = d
        .objects
        .get(root)
        .map(|o| entries(&o.groups))
        .unwrap_or_default()
        .into_iter()
        .filter(|(n, _)| n.eq_ignore_ascii_case(DICTIONARY))
        .map(|(_, h)| h)
        .collect();
    if dicts.is_empty() {
        return 0;
    }
    // The root's entry goes: the writer names its dictionary anew.
    d.objects.modify(root, |o| {
        let mut kept = Vec::with_capacity(o.groups.len());
        let mut skip_owner = false;
        for x in std::mem::take(&mut o.groups) {
            if skip_owner && matches!(x.0, 350 | 360) {
                skip_owner = false;
                continue;
            }
            skip_owner = false;
            if x.0 == 3 && x.1.trim().eq_ignore_ascii_case(DICTIONARY) {
                skip_owner = true;
                continue;
            }
            kept.push(x);
        }
        o.groups = kept;
    });
    let mut records: Vec<Handle> = Vec::new();
    for dict in &dicts {
        if let Some(o) = d.objects.get(*dict).filter(|o| is_dictionary(o)) {
            records.extend(entries(&o.groups).into_iter().map(|(_, h)| h));
        }
    }
    let mut taken = dicts;
    taken.extend(records.iter().copied());
    let objects: Vec<_> = d.objects.remove_many(&taken);
    let mut names: HashSet<String> = d
        .constraints
        .iter()
        .filter_map(|c| c.name().map(str::to_owned))
        .collect();
    let mut left_out = 0;
    for h in records {
        let Some(o) = objects.iter().find(|o| o.handle == h) else {
            left_out += 1;
            continue;
        };
        let made = parse(&o.groups).and_then(|r| constraint_of(d, h, r, &names));
        let Some(c) = made else {
            left_out += 1;
            continue;
        };
        if let Some(name) = c.name() {
            names.insert(name.to_owned());
        }
        let entities = c.entities();
        if let Some(store) = d.space_mut(&c.space()) {
            store.modify_many(&entities, |e| {
                if !e.constrained_by.contains(&h) {
                    e.constrained_by.push(h);
                }
            });
        }
        d.constraints.push(c);
    }
    left_out
}
