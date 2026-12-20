// SPDX-License-Identifier: MIT
//! The format's own constraint objects (mitcad#5117): kept as raw objects
//! with their dictionaries, counted in the import's note, written back
//! unchanged (also after an edit of what they hold), counted by class
//! when they come as proxy objects (a `.dwg` drawing's). MitCad's own
//! constraints written as records of its own and read back (AC1015 and
//! AC1027), those on an entity another program erased or changed left
//! out with a note.
//!
//! The fixture has the objects' structure as the format's files have it
//! (`core/drafting/README.md`, "The format's constraint objects"): two
//! `ACAD_ASSOCNETWORK` dictionaries, each with its network (the drawing's,
//! named by the named object dictionary, which lists the space's; the
//! space's dictionary is its block record's extension dictionary in a
//! file, owned by the named object dictionary here), the space's network
//! owning a constraint group and a variable, the group owning a
//! dependency on a line. Their subclass groups are the test's own: the
//! format's DXF layout of them is not known.

use std::collections::BTreeMap;

use mitcad_expr::Quantity;

use super::constraints::{
    DICTIONARY, FileConstraints, GROUP, VARIABLE, export_notes, left_out_note, not_carried,
    not_written_note, object_class,
};
use super::tests::dxf;
use super::{WriteOptions, read, write, write_bytes};
use crate::constraint::{Constraint, Form, Kind, NewConstraint, Part, Ref, add};
use crate::handle::Handle;
use crate::modify::erase;
use crate::raw::RawObject;
use crate::space::{Drafting, SpaceId};

const FILE: &str = "
0|SECTION|2|HEADER|9|$ACADVER|1|AC1027|9|$HANDSEED|5|100|0|ENDSEC
0|SECTION|2|CLASSES
0|CLASS|1|ACDBASSOCNETWORK|2|AcDbAssocNetwork|3|ObjectDBX Classes|90|1025|91|2|280|0|281|0
0|CLASS|1|ACDBASSOC2DCONSTRAINTGROUP|2|AcDbAssoc2dConstraintGroup|3|ObjectDBX Classes
90|1025|91|1|280|0|281|0
0|CLASS|1|ACDBASSOCVARIABLE|2|AcDbAssocVariable|3|ObjectDBX Classes|90|1025|91|1|280|0|281|0
0|CLASS|1|ACDBASSOCGEOMDEPENDENCY|2|AcDbAssocGeomDependency|3|ObjectDBX Classes
90|1025|91|1|280|0|281|0
0|ENDSEC
0|SECTION|2|ENTITIES
0|LINE|5|26|8|0|10|0|20|0|11|10|21|0
0|LINE|5|27|8|0|10|10|20|0|11|10|21|10
0|ENDSEC
0|SECTION|2|OBJECTS
0|DICTIONARY|5|C|330|0|100|AcDbDictionary|281|1|3|ACAD_ASSOCNETWORK|350|60
0|DICTIONARY|5|60|330|C|100|AcDbDictionary|280|1|281|1|3|ACAD_ASSOCNETWORK|360|61
0|ACDBASSOCNETWORK|5|61|330|60|100|AcDbAssocNetwork|90|1|360|0|330|63
0|DICTIONARY|5|62|330|C|100|AcDbDictionary|280|1|281|1|3|ACAD_ASSOCNETWORK|360|63
0|ACDBASSOCNETWORK|5|63|330|62|100|AcDbAssocNetwork|90|2|360|64|360|65
0|ACDBASSOC2DCONSTRAINTGROUP|5|64|330|63|100|AcDbAssoc2dConstraintGroup|90|1|360|66
0|ACDBASSOCVARIABLE|5|65|330|63|100|AcDbAssocVariable|1|width|1|10
0|ACDBASSOCGEOMDEPENDENCY|5|66|330|64|100|AcDbAssocGeomDependency|330|26
0|ENDSEC
0|EOF";

/// The constraint objects and their dictionaries, by handle.
const KEPT: [Handle; 7] = [
    Handle(0x60),
    Handle(0x61),
    Handle(0x62),
    Handle(0x63),
    Handle(0x64),
    Handle(0x65),
    Handle(0x66),
];

const LINE: Handle = Handle(0x26);

fn object(d: &Drafting, h: Handle) -> RawObject {
    d.objects
        .get(h)
        .map(|o| (**o).clone())
        .unwrap_or_else(|| panic!("no object {}", h.hex()))
}

fn note_of(warnings: &[String]) -> Option<&String> {
    warnings.iter().find(|w| w.contains("constraint group"))
}

#[test]
fn the_file_s_constraints_are_kept_counted_and_written_back() {
    let first = read(&dxf(FILE)).unwrap();
    let d = &first.drafting;
    assert_eq!(
        FileConstraints::of(d),
        FileConstraints {
            groups: 1,
            variables: 1
        }
    );
    assert_eq!(
        note_of(&first.warnings).map(String::as_str),
        Some(
            "1 constraint group of the file kept as they are and written back unchanged: they \
             are not read as constraints, as their layout in the file is not known"
        ),
        "{:?}",
        first.warnings
    );
    // Not read as MitCad's: the drawing has no constraints of its own,
    // and the lines name none.
    assert!(d.constraints.is_empty());
    assert!(d.model.iter().all(|e| e.constrained_by.is_empty()));

    // Written and read again: the same objects with the same groups, the
    // dictionaries' entries kept, and counted again.
    let again = read(&write_bytes(d, &WriteOptions::default())).unwrap();
    for h in KEPT {
        assert_eq!(object(&again.drafting, h), object(d, h), "{}", h.hex());
    }
    let root = again
        .drafting
        .objects
        .iter()
        .find(|o| o.kind == "DICTIONARY" && o.value(330).is_some_and(|v| v.trim() == "0"))
        .expect("a root dictionary");
    assert!(
        root.groups
            .windows(2)
            .any(|w| w[0].1 == "ACAD_ASSOCNETWORK" && w[1].1 == "60"),
        "{root:?}"
    );
    assert_eq!(FileConstraints::of(&again.drafting), FileConstraints::of(d));
    assert!(note_of(&again.warnings).is_some());
}

/// An edit of what the file's constraints hold writes them back as they
/// were read: their layout is not known, so nothing of them is changed or
/// left out, and the export says so.
#[test]
fn an_edit_writes_the_file_s_constraints_back_unchanged() {
    let mut d = read(&dxf(FILE)).unwrap().drafting;
    assert_eq!(erase(&mut d, &SpaceId::Model, &[LINE]), 1);
    let again = read(&write_bytes(&d, &WriteOptions::default())).unwrap();
    for h in KEPT {
        assert_eq!(object(&again.drafting, h), object(&d, h), "{}", h.hex());
    }
    assert_eq!(
        export_notes(&d),
        vec![
            "1 constraint group of the file written back as they were read: edits made since \
             are not in them"
                .to_string()
        ]
    );
}

/// A `.dwg` drawing's constraint objects come as proxy objects
/// (`mitcad-dwg`): counted by their class, its number (DXF 91) the place
/// among the file's classes from 500 on.
#[test]
fn proxy_objects_are_counted_by_their_class() {
    let file = "
0|SECTION|2|CLASSES
0|CLASS|1|ACDBASSOCNETWORK|2|AcDbAssocNetwork|3|ObjectDBX Classes|90|0|91|0|280|0|281|0
0|CLASS|1|ACDBASSOC2DCONSTRAINTGROUP|2|AcDbAssoc2dConstraintGroup|3|ObjectDBX Classes
90|0|91|0|280|0|281|0
0|CLASS|1|ACDBASSOCVARIABLE|2|AcDbAssocVariable|3|ObjectDBX Classes|90|0|91|0|280|0|281|0
0|ENDSEC
0|SECTION|2|OBJECTS
0|DICTIONARY|5|C|330|0|100|AcDbDictionary|281|1|3|ACAD_ASSOCNETWORK|350|60
0|DICTIONARY|5|60|330|C|100|AcDbDictionary|281|1|3|ACAD_ASSOCNETWORK|350|61
0|ACAD_PROXY_OBJECT|5|61|330|60|100|AcDbProxyObject|90|499|91|500|93|8|310|00|94|0|95|0|70|0
0|ACAD_PROXY_OBJECT|5|62|330|61|100|AcDbProxyObject|90|499|91|501|93|8|310|00|94|0|95|0|70|0
0|ACAD_PROXY_OBJECT|5|63|330|61|100|AcDbProxyObject|90|499|91|502|93|8|310|00|94|0|95|0|70|0
0|ACAD_PROXY_OBJECT|5|64|330|61|100|AcDbProxyObject|90|499|91|502|93|8|310|00|94|0|95|0|70|0
0|ACAD_PROXY_OBJECT|5|65|330|61|100|AcDbProxyObject|90|499|91|599|93|8|310|00|94|0|95|0|70|0
0|ENDSEC
0|EOF";
    let r = read(&dxf(file)).unwrap();
    let d = &r.drafting;
    let classes = &d.tables.classes;
    assert_eq!(object_class(&object(d, Handle(0x62)), classes), GROUP);
    assert_eq!(object_class(&object(d, Handle(0x63)), classes), VARIABLE);
    // A number no class has: the proxy's own type.
    assert_eq!(
        object_class(&object(d, Handle(0x65)), classes),
        "ACAD_PROXY_OBJECT"
    );
    assert_eq!(
        FileConstraints::of(d),
        FileConstraints {
            groups: 1,
            variables: 2
        }
    );
    assert!(note_of(&r.warnings).is_some(), "{:?}", r.warnings);
}

/// A file with parameters but no constraint group says so; one with none
/// says nothing.
#[test]
fn the_notes_count_what_there_is() {
    let parameters = FileConstraints {
        groups: 0,
        variables: 3,
    };
    assert_eq!(
        parameters.read_note().as_deref(),
        Some(
            "3 parameters of the file kept as they are and written back unchanged: they are \
             not read, as their layout in the file is not known"
        )
    );
    assert_eq!(
        parameters.write_note().as_deref(),
        Some("3 parameters of the file written back as they were read")
    );
    let groups = FileConstraints {
        groups: 2,
        variables: 5,
    };
    assert!(
        groups
            .read_note()
            .unwrap()
            .starts_with("2 constraint groups of the file")
    );
    assert!(FileConstraints::default().is_empty());
    assert_eq!(FileConstraints::default().read_note(), None);
    assert_eq!(FileConstraints::default().write_note(), None);
    assert_eq!(not_written_note(0), None);
    assert_eq!(
        not_written_note(1).as_deref(),
        Some("1 constraint not written: an object they hold is no longer in the drawing")
    );
    assert_eq!(
        not_written_note(4).as_deref(),
        Some("4 constraints not written: an object they hold is no longer in the drawing")
    );
    assert_eq!(left_out_note(0), None);
    assert_eq!(
        left_out_note(2).as_deref(),
        Some(
            "2 constraints of the drawing left out: an object they hold was erased or \
             changed by another program"
        )
    );
    // A new drawing has neither.
    assert!(export_notes(&Drafting::new()).is_empty());
}

// --- MitCad's own records ----------------------------------------------------

/// Two lines meeting at (10, 1) and a circle, in a file of the version.
fn plain(version: &str) -> Drafting {
    read(&dxf(&format!(
        "0|SECTION|2|HEADER|9|$ACADVER|1|{version}|0|ENDSEC
0|SECTION|2|ENTITIES
0|LINE|5|26|8|0|10|0|20|0|11|10|21|1
0|LINE|5|27|8|0|10|10|20|1|11|10|21|10
0|CIRCLE|5|28|8|0|10|30|20|0|40|5
0|ENDSEC|0|EOF"
    )))
    .unwrap()
    .drafting
}

const A: Handle = Handle(0x26);
const B: Handle = Handle(0x27);
const CIRCLE: Handle = Handle(0x28);

/// The drawing with geometric and dimensional constraints: `a`
/// horizontal, its end on `b`'s start, `b` perpendicular to it, `a`'s
/// length `len` = 12 (annotational, its label placed), the circle's radius
/// `len/2`.
pub(crate) fn constrained(version: &str) -> Drafting {
    let mut d = plain(version);
    let none: BTreeMap<String, Quantity> = BTreeMap::new();
    let model = SpaceId::Model;
    let put = |d: &mut Drafting, new: NewConstraint| {
        add(d, &model, new, &none).unwrap_or_else(|e| panic!("{e}"));
    };
    put(
        &mut d,
        NewConstraint::new(Kind::Horizontal, vec![Ref::whole(A)]),
    );
    put(
        &mut d,
        NewConstraint::new(
            Kind::Coincident,
            vec![Ref::new(A, Part::End), Ref::new(B, Part::Start)],
        ),
    );
    put(
        &mut d,
        NewConstraint::new(Kind::Perpendicular, vec![Ref::whole(A), Ref::whole(B)]),
    );
    let mut length = NewConstraint::new(Kind::Aligned, vec![Ref::whole(A)]);
    length.name = Some("len".to_owned());
    length.expression = Some("12".to_owned());
    length.form = Form::Annotational;
    length.text_at = Some([5.0, 4.0]);
    put(&mut d, length);
    let mut radius = NewConstraint::new(Kind::Radius, vec![Ref::whole(CIRCLE)]);
    radius.expression = Some("len/2".to_owned());
    put(&mut d, radius);
    assert_eq!(d.constraints.len(), 5);
    d
}

/// The drawing's constraints by handle.
pub(crate) fn constraints_of(d: &Drafting) -> BTreeMap<Handle, Constraint> {
    d.constraints
        .iter()
        .map(|c| (c.handle, (**c).clone()))
        .collect()
}

/// The constraints an entity names, sorted.
fn links(d: &Drafting, h: Handle) -> Vec<Handle> {
    let mut out = d.model.get(h).unwrap().constrained_by.clone();
    out.sort();
    out
}

/// A DXF text's records as (code, value) pairs.
fn pairs(text: &str) -> Vec<(String, String)> {
    let lines: Vec<&str> = text.lines().collect();
    lines
        .chunks(2)
        .filter(|p| p.len() == 2)
        .map(|p| (p[0].trim().to_owned(), p[1].to_owned()))
        .collect()
}

fn text_of(pairs: &[(String, String)]) -> String {
    let mut out = String::new();
    for (code, value) in pairs {
        out.push_str(code);
        out.push('\n');
        out.push_str(value);
        out.push('\n');
    }
    out
}

/// The range of the record of a kind with a handle among the pairs.
fn record(pairs: &[(String, String)], kind: &str, handle: Handle) -> std::ops::Range<usize> {
    let hex = handle.hex();
    let mut i = 0;
    while i < pairs.len() {
        if pairs[i].0 == "0" && pairs[i].1 == kind {
            let end = (i + 1..pairs.len())
                .find(|j| pairs[*j].0 == "0")
                .unwrap_or(pairs.len());
            if pairs[i + 1..end]
                .iter()
                .any(|(c, v)| c == "5" && v.trim() == hex)
            {
                return i..end;
            }
            i = end;
        } else {
            i += 1;
        }
    }
    panic!("no {kind} {hex}")
}

#[test]
fn mitcad_s_constraints_go_round_in_its_own_records() {
    for version in ["AC1015", "AC1027"] {
        let d = constrained(version);
        assert_eq!(not_carried(&d), 0);
        assert!(export_notes(&d).is_empty(), "{version}");
        let text = write(&d, &WriteOptions::default());
        assert!(text.contains(&format!("  1\n{version}\n")), "{version}");
        assert_eq!(text.matches(DICTIONARY).count(), 1, "{version}");
        assert_eq!(text.matches("  0\nXRECORD\n").count(), 5, "{version}");
        let first = read(&write_bytes(&d, &WriteOptions::default())).unwrap();
        assert!(
            !first.warnings.iter().any(|w| w.contains("constraint")),
            "{version}: {:?}",
            first.warnings
        );
        // Every constraint as it was: kind, parts, name, expression, value,
        // form, label, by its own handle; the entities linked to them.
        assert_eq!(
            constraints_of(&first.drafting),
            constraints_of(&d),
            "{version}"
        );
        for h in [A, B, CIRCLE] {
            assert_eq!(links(&first.drafting, h), links(&d, h), "{version}");
        }
        // The records are read, not kept: no second copy on the next
        // write, and the named object dictionary names the dictionary once.
        assert!(
            !first
                .drafting
                .objects
                .iter()
                .any(|o| o.kind == "XRECORD" || o.groups.iter().any(|x| x.1 == DICTIONARY)),
            "{version}"
        );
        let again = write(&first.drafting, &WriteOptions::default());
        assert_eq!(again.matches(DICTIONARY).count(), 1, "{version}");
        assert_eq!(again.matches("  0\nXRECORD\n").count(), 5, "{version}");
        let second = read(again.as_bytes()).unwrap();
        assert_eq!(
            constraints_of(&second.drafting),
            constraints_of(&d),
            "{version}"
        );
    }
}

/// Another program erased the circle and moved `b`'s end: the constraints
/// on them are left out with a note, those on `a` alone read.
#[test]
fn constraints_on_what_another_program_erased_or_changed_are_left_out() {
    for version in ["AC1015", "AC1027"] {
        let d = constrained(version);
        let mut file = pairs(&write(&d, &WriteOptions::default()));
        let circle = record(&file, "CIRCLE", CIRCLE);
        file.drain(circle).for_each(drop);
        let end_y = record(&file, "LINE", B)
            .find(|i| file[*i].0 == "21")
            .unwrap();
        file[end_y].1 = "25.0".to_owned();
        let r = read(text_of(&file).as_bytes()).unwrap();
        assert!(
            r.warnings.contains(
                &"3 constraints of the drawing left out: an object they hold was erased or \
                  changed by another program"
                    .to_owned()
            ),
            "{version}: {:?}",
            r.warnings
        );
        let kinds: Vec<Kind> = r.drafting.constraints.iter().map(|c| c.kind).collect();
        assert_eq!(kinds, [Kind::Horizontal, Kind::Aligned], "{version}");
        assert_eq!(links(&r.drafting, A).len(), 2, "{version}");
        assert!(links(&r.drafting, B).is_empty(), "{version}");
        // Written again, only those two.
        let again = write(&r.drafting, &WriteOptions::default());
        assert_eq!(again.matches("  0\nXRECORD\n").count(), 2, "{version}");
    }
}

/// A drawing without constraints gets no dictionary of them.
#[test]
fn a_drawing_without_constraints_writes_no_records() {
    let text = write(&plain("AC1027"), &WriteOptions::default());
    assert!(!text.contains(DICTIONARY));
    assert!(!text.contains("  0\nXRECORD\n"));
}
