// SPDX-License-Identifier: MIT
//! The file's assembly relationships as MitCad's constraint sets
//! (mitcad#155; what the decoder gives: SCHEMA.md §5.3
//! `GeometricRelationship`, `TangentRelationship`).
//!
//! A relationship item becomes one `constraint_set` of its component, a
//! row per constraint the decoder reads. Like joints (`joints.rs`), a set
//! comes in only where it holds where the file places the occurrences:
//! after it is added every occurrence must be where it was, where the
//! file places it after the item or where it ends, within [`held`]
//! (the import's geometric tolerance);
//! else the rows are added one by one and those that would move an
//! occurrence (or that the solver cannot hold with the others) are left
//! out with the reason.
//!
//! - **Sides.** The file's frames are in the components the sides' paths
//!   end in. A side goes on geometry of that component at the item's point
//!   of the timeline that gives the frame's plane, axis, circle or point
//!   (planar faces through the frame's origin across its z axis,
//!   cylindrical and conical faces about it, circular edges centred on it
//!   along it, spheres centred on it), the one nearest the point the file
//!   records on the picked face or edge first; else a fixed plane, axis or
//!   point with the frame (counted, the item `partial`). A side on a
//!   component of another document (an empty component here) is fixed
//!   geometry of that component with the file's frame (counted). A side
//!   inside a component of another document whose occurrences are not
//!   here (its document not linked) goes on the occurrence of that
//!   component in this design (mitcad#3923): the placement the file keeps
//!   with the side's faces and edges (`_f3d.context`, where the occurrence
//!   they were picked in is before the item) tells where the side's own
//!   occurrence is in it, and its frame and point are taken there; without
//!   that placement the side is left out. Where the row does not hold
//!   there, it is measured with the side's own occurrence where the first
//!   later captured position that lists it has it (mitcad#4159: a
//!   relationship slides a part inside that component, which keeps its
//!   place; the placement kept with the face is where the part was
//!   picked, before the item).
//! - **Rows.** Side two is the row's `a`, side one its `b` (the file
//!   measures side two's plane from side one's), except that a point or an
//!   axis on a plane is `a` and the plane `b` (whichever side the plane is
//!   on, mitcad#3674):
//!   - two planes, or a plane and a circle: `align` (the file's offset
//!     along `b`'s normal);
//!   - a point or an axis and a plane: `align` (the point, the axis at
//!     the offset above the plane);
//!   - two axes, an axis and a circle: `align` (concentric; the file's
//!     offset between axes is 0 in every file read);
//!   - two circles: `insert` (the centres together, the planes the offset
//!     apart);
//!   - a centring of two faces on each side: `center` (side one's faces'
//!     middle on the plane midway between side two's);
//!   - an angle: `angle`.
//!
//!   `flip` and the offset's sign are those of the references as MitCad
//!   resolves them where the file places the occurrences right after the
//!   item (the `constraint_row` query's frames, each moved from where the
//!   replay has its path's occurrences before the item to where the file
//!   places them after it, then measured; mitcad#3937: before the item an
//!   occurrence an earlier captured position holds is where that position
//!   puts it and the others where the file places them at its end, so two
//!   sides were measured in different states): a face's normal may point the
//!   other way than the file's frame, and the file's sense `either` is
//!   one of the two there. Planes and circles must be parallel there, and
//!   the offset the parameter or its negative (within [`held`]), else the
//!   row does not hold.
//! - **Where the rows' occurrences start (mitcad#4040).** Where the set
//!   does not hold where the replay has the occurrences, an occurrence of
//!   its rows that is still at its end placement (nothing earlier placed
//!   it), that the file did not move before the item and that a later
//!   captured position places is put where the file places it right after
//!   the item (where the item records no placement of it, where the file
//!   has it before the item; `Relationships::start_where_the_file_has`)
//!   and the set tried again: its solve starts in the file's state, and
//!   the captured position still puts the occurrence where it ends. When
//!   the set does not hold there either, the occurrences go back. An
//!   occurrence a row names that the file records no placement for at the
//!   item and places next by a captured position may end wherever the
//!   set's rows all hold: the file keeps nothing of the item's own move to
//!   compare with.
//! - **Rows that hold where the file places the occurrences
//!   (mitcad#4233).** Each row is also measured where the file places the
//!   occurrences at the end of its timeline. Where every row of the set
//!   holds both there and right after the item (the same way), an
//!   occurrence a row names whose next placement in the file is a captured
//!   position's may end wherever the set's solve leaves it with the rows
//!   holding: the solve started where an earlier item the replay left out
//!   (a relationship that does not hold at the end) left the occurrence, so
//!   it ends elsewhere than the file along directions the rows leave free,
//!   and the captured position puts the occurrence where the file next has
//!   it. A tangent relationship is held so where its faces touch outside
//!   at both places.
//! - **Parts moved inside a copy (mitcad#4041).** A row that holds only
//!   with a part inside a copy of another document where the design's
//!   next captured position places it inside (the file keeps the
//!   relationship's move of the part only on the path to it) is measured
//!   there, and the occurrences of the path above the part are made
//!   flexible before the set is added, so that its solve moves the part
//!   inside them and not the whole copy.
//! - **Parts moved inside a copy through an earlier row (mitcad#4511).**
//!   Where the set's solve moves an occurrence of a copy that the file
//!   places where it is after the item, and a part inside it is elsewhere
//!   than the design's next captured position places it inside, that
//!   occurrence is made flexible and the set added again
//!   (`Relationships::add_flexing`), kept only where every row holds: an
//!   earlier relationship ties the part to an occurrence the set moves,
//!   and the file slides the part inside the copy *(a nut block made flush
//!   with another, its axis held on a threaded rod inside an inserted
//!   frame: the file slides the rod 15.28 mm inside the frame, which
//!   stays)*.
//! - **Parts inside a copy where the file has them (mitcad#4305).** The
//!   copy starts a part that the design's captured positions place inside
//!   it where they leave it at the end; a row that does not hold there is
//!   first measured with the part where the file has it inside at the
//!   item ([`At::Inside`]: its last captured placement up to the item,
//!   else where its document stores it), then as above *(the frame
//!   assembly's relationship between a profile and a T-nut inside an
//!   inserted belt idler, measured with the T-nut where the last captured
//!   position has it, 43.08 mm off and turned over)*.
//! - **Occurrences the file puts back (mitcad#4303).** The file's solve at
//!   a relationship item may drop what the last captured position before it
//!   moved: it then records the occurrences at the item where it had them
//!   before that captured position, turned as then or as right before the
//!   item (`Captures::put_back`). MitCad's solves
//!   keep a captured position's moves (`reference/assemblies.md`, "Later solves leave
//!   rows moved off where the Move put them"), and where every row on them
//!   leaves the direction of the move free, no row tells the two places
//!   apart. Where the replay has such occurrences elsewhere, a
//!   `capture_position` of the item puts them where the file has them, and
//!   then the set is added; where the set does not come in so (or others
//!   would move with them), both are taken back and the item is replayed
//!   without it. An occurrence a row names whose next placement in the
//!   file is such a putting back may end, as before a captured position
//!   (mitcad#4233), wherever the set's rows hold.
//! - **Tangent relationships.** A `tangent` row between the planar,
//!   cylindrical or spherical faces of the sides' components that the
//!   file's points lie on (`flip` where the bodies touch inside), added as
//!   a set is; else left out with the reason (MitCad's tangent rows take
//!   only those faces).
//! - **Read sides (mitcad#4985).** Each side's face or edge is also named
//!   by the file's own reference (`entitiesOne`/`Two`: the decoder looks
//!   its names up in the components' histories at the item's point of the
//!   timeline and gives it a point on the face or the edge's middle). Where
//!   that face or edge is among those that give the frame, the side goes on
//!   it (`file_geometry`), else on the one nearest the file's point as
//!   above. A set is `read` where every row of the item came in, each side
//!   on the file's own face or edge, each flip and offset sense the only
//!   one that holds where the file places the occurrences, and no
//!   occurrence made flexible for it (`set_provenance`); else `inferred`,
//!   its note saying why (a side found by its frame alone, with what the
//!   file lacks for it, or a choice the placements leave open).
//! - **Sides of other documents (mitcad#5238).** A side's reference is on
//!   a component of another document only where its document GUID is one
//!   of the documents the design places components of
//!   ([`of_other_document`]; every reference carries a GUID, the design's
//!   own entities one of the design's own). The decoder looks such a side
//!   up in that document's decoded history where its file is here
//!   (`resolve_external`), and a side of the design's own components also
//!   in the history of the component its occurrence names; the side then
//!   goes on that face as above. A side not found says which of these it
//!   is ([`unplaced`]).

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use mitcad_dump::{Reference as ParamRef, TimelineItem};
use mitcad_model::assembly::{inverse, matrix_rows};
use mitcad_model::constraints::{Geo, RowReference};
use mitcad_model::datum::{CurveGeometry, Datum, DatumPoint, SurfaceGeometry};
use mitcad_model::features::{FrameOverride, GeomRef};
use mitcad_model::{ComponentUid, OccurrenceUid, TopoName, Transform};

use mitcad_import_base::geom::{self, mm, mm3};
use mitcad_import_replay::frames::FrameEntity;
use mitcad_import_replay::report::Outcome;
use mitcad_import_replay::{Candidate, ImportKernel, Importer, InputProvenance};

use crate::joints::{
    ANGULAR, Joints, LINEAR, detail, frame, matrix, outer_levels, parts, path_text, same_sides,
    vec3,
};

use mitcad_vec3::Vec3;

/// The least of [`held`] (mm): the file's placements and frames agree to a
/// few 1e-5 mm in most designs read.
const HELD: f64 = 1e-4;

/// How far, mm, an occurrence may be from where the file places it for a
/// row to hold there, and its offset from the file's: the import's
/// geometric tolerance (0.01 mm unless given otherwise, mitcad#224). The
/// file's solve leaves its placements and frames a few 1e-4 mm from
/// holding its rows in some designs, and the replay's geometry of a
/// component of another document is its own replay's (mitcad#3988: an
/// assembly whose rows were 1.1e-4 to 2.5e-4 mm off where the file places
/// the occurrences, every one of them left out).
fn held() -> f64 {
    HELD.max(mitcad_import_replay::refs::geometric_tolerance())
}
/// How far, rad, the file's parallel planes and axes may be turned from
/// each other where it places the occurrences (a few 1e-6 rad in the
/// designs read), and an occurrence from where the file places it.
const TURNED: f64 = 1e-5;

/// Whether two placements are the same within [`held`] and [`TURNED`].
fn same_place(p: &Transform, q: &Transform) -> bool {
    geom::distance(p.translation, q.translation) <= held()
        && (0..3).all(|i| (0..3).all(|j| (p.linear[i][j] - q.linear[i][j]).abs() <= TURNED))
}

/// What a frame of the file stands for.
///
/// `pub` only because the [`Relationships`] trait names it; the crate
/// does not export it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Point,
    Axis,
    Plane,
    Circle,
}

impl Kind {
    fn of(name: &str) -> Option<Kind> {
        Some(match name {
            "point" => Kind::Point,
            "axis" => Kind::Axis,
            "plane" => Kind::Plane,
            "circle" => Kind::Circle,
            _ => return None,
        })
    }

    fn as_str(self) -> &'static str {
        match self {
            Kind::Point => "point",
            Kind::Axis => "axis",
            Kind::Plane => "plane",
            Kind::Circle => "circle",
        }
    }
}

/// A reference found for one of the file's frames.
///
/// `pub` only because the [`Relationships`] trait names it; the crate
/// does not export it.
pub struct Reference {
    /// The row's reference (`a`, `b`, ...).
    origin: Value,
    /// Fixed geometry: nothing of the component gives the frame.
    fixed: bool,
    /// On a component of another document.
    inserted: bool,
    /// Whether it is the face or edge the file's own reference names
    /// (mitcad#4985, [`file_geometry`]); else why the side is found by its
    /// frame alone, in words.
    file: Result<(), String>,
}

/// One side of a row: the component the paths start in, the path and the
/// component it ends in.
///
/// `pub` only because the [`Relationships`] trait names it; the crate
/// does not export it.
pub struct Side {
    path: Vec<OccurrenceUid>,
    end: ComponentUid,
}

/// A row ready to add, with what the report counts.
///
/// `pub` only because the [`Relationships`] trait names it; the crate
/// does not export it.
pub struct Row {
    def: Value,
    fixed: usize,
    inserted: usize,
    /// It holds, with the same flip and sense of its offset, where the
    /// file places the occurrences at the end of its timeline too
    /// (mitcad#4233).
    at_end: bool,
    /// The occurrences of copies of other documents to make flexible, so
    /// that the set moves a part inside them where the file's relationship
    /// does (mitcad#4041).
    flex: Vec<OccurrenceUid>,
    /// Why the row's inputs are not all the file's own (mitcad#4985): a
    /// side found by its frame alone, a flip or an offset's sense that the
    /// file's placements leave open. Empty: read.
    unread: Vec<String>,
}

/// A row's definition measured where the file places the occurrences, with
/// what was chosen where the placements leave it open
/// ([`Relationships::relation_row`]), or why it does not hold there.
type MeasuredRow = Result<(Map<String, Value>, Option<&'static str>), String>;

/// The input provenance of a relationship's set and, where it is
/// inferred, why (mitcad#4985). Read where every one of the item's `rows`
/// came in (`kept`), each on the faces and edges the file's own references
/// name, with its flip and its offset's sense the ones where the file
/// places the occurrences (not a choice between two that both hold there),
/// and no occurrence was made flexible for the set (`flexed`): every input
/// is then a decoded field. Otherwise inferred: a side found only by its
/// frame (the face nearest the file's point among those that give it), a
/// choice, or a row left out.
fn set_provenance(
    rows: usize,
    kept: &[&(usize, Row)],
    flexed: bool,
) -> (InputProvenance, Vec<String>) {
    let mut why: Vec<String> = kept
        .iter()
        .flat_map(|(k, r)| r.unread.iter().map(move |w| format!("row {}: {w}", k + 1)))
        .collect();
    if kept.len() < rows {
        why.push(format!("{} of its {rows} rows left out", rows - kept.len()));
    }
    if flexed {
        why.push(
            "an occurrence of a component of another document made flexible for it".to_owned(),
        );
    }
    let provenance = if why.is_empty() {
        InputProvenance::Read
    } else {
        InputProvenance::Inferred
    };
    (provenance, why)
}

/// The face or edge of `end`'s bodies that a side's reference in the file
/// names (mitcad#4985), as the row's geometry (`{"body", "face"}` or
/// `{"body", "edge"}`), or why it cannot be had, in words. The decoder
/// looks the reference's names up in the components' histories at the
/// item's point of the timeline and gives it a point on the face or the
/// edge's middle, in the coordinates of the component whose history has it
/// (`_f3d.component`); here it is found among `end`'s bodies by them, as a
/// feature's input is (within the import's geometric tolerance).
///
/// A face whose names fit several faces of its component's history
/// equally (mitcad#5238, `_f3d.candidates`: the geometry of each) gives
/// each of those faces found among `end`'s bodies; [`Relationships::
/// reference`] takes the one of them that gives the row's frame
/// ([`one_giving_frame`]).
fn file_geometry<K: ImportKernel>(
    importer: &Importer<'_, K>,
    end: ComponentUid,
    entity: Option<&Value>,
) -> Result<Vec<Value>, String> {
    let undecoded = || "the file's reference to it is not decoded".to_owned();
    let entity = entity.filter(|v| !v.is_null()).ok_or_else(undecoded)?;
    let reference: ParamRef = serde_json::from_value(entity.clone()).map_err(|_| undecoded())?;
    let (fp, what) = match &reference {
        ParamRef::Face(fp) => (&**fp, "face"),
        ParamRef::Edge(fp) => (&**fp, "edge"),
        _ => return Err("the file's reference to it is no face or edge".to_owned()),
    };
    let placed = match what {
        "face" => fp.point_on_face.is_some(),
        _ => fp.mid_point.is_some(),
    };
    let f3d = fp.f3d.as_ref();
    let candidates = f3d
        .and_then(|f| f.candidates.as_deref())
        .filter(|c| what == "face" && !c.is_empty());
    if !placed && candidates.is_none() {
        // Every reference carries a document GUID (the design's own
        // entities another one than the documents it places components
        // of): only one of those documents' is another document's
        // (mitcad#5238).
        let other = f3d
            .and_then(|f| f.document.as_deref())
            .filter(|guid| of_other_document(external_documents(importer.dump), guid))
            .map(|guid| !importer.doc.import_scope(guid).is_empty());
        return Err(unplaced(what, other));
    }
    // Its geometry is in the coordinates of the component whose history
    // has it.
    if let Some(c) = f3d.and_then(|f| f.component)
        && importer.components.of_object(c).is_some_and(|c| c != end)
    {
        return Err(format!(
            "the file's {what} is in another component's history than the side's"
        ));
    }
    let bodies = importer.doc.component_bodies(end);
    let keep = |b: mitcad_model::BodyUid| bodies.contains(&b);
    if let Some(candidates) = candidates.filter(|_| !placed) {
        // Each face the names fit, found by its own geometry.
        let mut faces: Vec<Value> = Vec::new();
        for c in candidates {
            let mut one = fp.clone();
            one.geometry.clone_from(&c.geometry);
            one.point_on_face = c.point_on_face;
            one.normal_at_point = c.normal_at_point;
            if let Some(f) = one.f3d.as_mut() {
                f.candidates = None;
            }
            match mitcad_import_replay::refs::resolve_face_where(importer.doc, &one, &keep) {
                Some((b, f)) => {
                    let g = json!({"body": b.to_string(), "face": f.to_string()});
                    if !faces.contains(&g) {
                        faces.push(g);
                    }
                }
                None => trace_file_side(importer, end, &one, what),
            }
        }
        if faces.is_empty() {
            return Err(format!(
                "none of the {} faces the file's names fit is on the side's bodies here",
                candidates.len()
            ));
        }
        return Ok(faces);
    }
    let found = match what {
        "face" => mitcad_import_replay::refs::resolve_face_where(importer.doc, fp, &keep)
            .map(|(b, f)| json!({"body": b.to_string(), "face": f.to_string()})),
        _ => mitcad_import_replay::refs::resolve_file_edge_where(importer.doc, fp, &keep)
            .map(|(b, e)| json!({"body": b.to_string(), "edge": e.to_string()})),
    };
    if found.is_none() {
        trace_file_side(importer, end, fp, what);
    }
    found
        .map(|g| vec![g])
        .ok_or_else(|| format!("the file's {what} is not on the side's bodies here"))
}

/// Of the faces or edges a side's reference names (`file`, from
/// [`file_geometry`]: one, or each face its names fit, mitcad#5238), the
/// one among `giving`, those that give the row's frame: `Ok(Some)` where
/// exactly one is, `Ok(None)` where none is, `Err(n)` where `n` of them
/// are (the names and the frame do not tell which).
fn one_giving_frame(file: &[Value], giving: &[Value]) -> Result<Option<Value>, usize> {
    let hits: Vec<&Value> = file.iter().filter(|g| giving.contains(g)).collect();
    match hits[..] {
        [] => Ok(None),
        [one] => Ok(Some(one.clone())),
        _ => Err(hits.len()),
    }
}

/// The documents the design places components of (`_f3d.
/// external_documents`).
fn external_documents(dump: &mitcad_dump::Dump) -> &[mitcad_dump::ExternalDocument] {
    dump.f3d
        .as_ref()
        .and_then(|f| f.external_documents.as_deref())
        .unwrap_or_default()
}

/// Whether a reference's document GUID (`_f3d.document`) is that of one of
/// the documents the design places components of (mitcad#5238): their
/// `document_guid` or one of the `guids` before their URN. The decoder
/// gives every face and edge reference a GUID, the design's own entities
/// one of the design's own, so a GUID alone does not tell that a side is
/// on another document's component.
fn of_other_document(documents: &[mitcad_dump::ExternalDocument], guid: &str) -> bool {
    documents.iter().any(|d| {
        d.document_guid
            .iter()
            .chain(d.guids.iter().flatten())
            .any(|g| g.eq_ignore_ascii_case(guid))
    })
}

/// Why the decoder gave no geometry for the face or edge (`what`) a side's
/// reference names (mitcad#4985, mitcad#5238), in words. `other`: None
/// where it is the design's own (its names are in none of the design's
/// histories at the item's point, nor in that of the component the side's
/// occurrence names); else it is on a component of another document, and
/// whether that document's file is here (its decoded history was looked
/// into, at the version at hand, and has no face or edge of those names)
/// or not (the design's file keeps the names only).
fn unplaced(what: &str, other: Option<bool>) -> String {
    match other {
        None => format!("the file's {what} is not found in the history the file keeps"),
        Some(true) => format!(
            "the file's {what} is on a component of another document and is not found in that \
             document's history"
        ),
        Some(false) => format!(
            "the file's {what} is on a component of another document: the file keeps its names \
             but not that document's history, which is in the document's own file"
        ),
    }
}

/// For `MITCAD_TRACE_RELATIONSHIP_SIDES` (mitcad#4985): where the face or
/// edge a side's reference names is not on the side's bodies
/// ([`file_geometry`]), what the file gives of it and, for each body within
/// 1 mm of its point or of the side's component, how far the body is and
/// the edges whose middles are nearest to it.
fn trace_file_side<K: ImportKernel>(
    importer: &Importer<'_, K>,
    end: ComponentUid,
    fp: &mitcad_dump::Fingerprint,
    what: &str,
) {
    if std::env::var_os("MITCAD_TRACE_RELATIONSHIP_SIDES").is_none() {
        return;
    }
    let f3d = fp.f3d.as_ref();
    let point = match what {
        "face" => fp.point_on_face,
        _ => fp.mid_point,
    }
    .map(mm3);
    let component = f3d.and_then(|f| f.component);
    eprintln!(
        "relationship side: the file's {what}: point {point:?}, length {:?}, ends {:?} {:?}, \
         seam {:?}, geometry {:?}, component {component:?} (here {:?}), the side's component \
         {end:?}, document {:?}, context {:?}, found {:?}",
        fp.length.map(mm),
        fp.start_point.flatten().map(mm3),
        fp.end_point.flatten().map(mm3),
        f3d.and_then(|f| f.seam).map(mm3),
        fp.geometry,
        component.and_then(|c| importer.components.of_object(c)),
        f3d.and_then(|f| f.document.as_deref()),
        f3d.and_then(|f| f.context.as_ref()),
        f3d.and_then(|f| f.found.as_deref()),
    );
    let Some(point) = point else {
        return;
    };
    let kernel = importer.doc.kernel();
    let Ok(at) = kernel.datum_shape(&Datum::Point(DatumPoint { point }), 0.0) else {
        return;
    };
    for body in importer.doc.bodies() {
        let a = mitcad_model::analysis::Selection {
            shape: body.shape,
            name: None,
        };
        let b = mitcad_model::analysis::Selection {
            shape: &at,
            name: None,
        };
        let Ok(d) = kernel.measure_between(&a, &b).map(|s| s.distance) else {
            continue;
        };
        let of = importer.doc.body_component(body.uid);
        if d > 1.0 && of != Some(end) {
            continue;
        }
        let mut near: Vec<(f64, f64, String)> = kernel
            .edge_middles(body.shape)
            .unwrap_or_default()
            .into_iter()
            .map(|m| (geom::distance(m.point, point), m.length, m.name))
            .collect();
        near.sort_by(|x, y| x.0.total_cmp(&y.0));
        near.truncate(3);
        eprintln!(
            "relationship side:   body {} of {of:?}: {d:.4} mm away; nearest edge middles \
             (distance, length, name): {near:?}",
            body.uid
        );
    }
}

/// Where a row is measured ([`Relationships::measures`]): where the file
/// places the occurrences of its paths right after the item, with those
/// the file records no placement for at the item where it next records
/// one, or where it places them at the end of its timeline.
///
/// `pub` only because the [`Relationships`] trait names it; the crate
/// does not export it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum At {
    After,
    Next,
    End,
    /// As `After`, with each part inside a copy of another document where
    /// the file has it inside at the item (mitcad#4305,
    /// [`Captures::inside_after`]).
    ///
    /// [`Captures::inside_after`]: mitcad_import_replay::captures::Captures::inside_after
    Inside,
}

/// A row's reference (`Reference::origin`) as the model checks it: the
/// fields of the `constraint_row` query's `a` and `b` (mitcad#778).
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RowSide {
    #[serde(default)]
    occurrence: String,
    geometry: GeomRef,
    #[serde(default)]
    frame_override: Option<FrameOverride>,
}

impl RowSide {
    fn reference(&self) -> RowReference<'_> {
        RowReference {
            occurrence: &self.occurrence,
            geometry: &self.geometry,
            frame_override: self.frame_override,
        }
    }
}

/// The fixed geometry with a frame's plane, axis or point.
fn fixed(kind: Kind, t: &Transform) -> Option<Value> {
    let [o, x, _, z] = parts(t);
    Some(match kind {
        Kind::Plane => json!({"origin": o, "normal": z, "x_axis": x}),
        Kind::Axis => json!({"origin": o, "direction": z}),
        Kind::Point => json!({"point": o}),
        // No fixed circle: a circle needs an edge.
        Kind::Circle => return None,
    })
}

/// A frame of the file (a 4x4 matrix, cm) in millimetres: its origin, x
/// and z axes. Some of the file's frames turn x, y and z all round (a
/// mirror image); only the origin and the z axis (and x for a plane's
/// fixed geometry) are used.
fn file_frame(v: &Value) -> Option<Transform> {
    let m: [[f64; 4]; 4] = serde_json::from_value(v.clone()).ok()?;
    let col = |c: usize| [m[0][c], m[1][c], m[2][c]];
    frame(mm3(col(3)), col(0), col(2))
}

/// The negative of a value (a parameter's name or a number).
fn negated(v: &Value) -> Value {
    match v {
        Value::String(name) => json!(format!("-({name})")),
        Value::Number(n) => json!(-n.as_f64().unwrap_or(0.0)),
        other => other.clone(),
    }
}

/// The assembly relationships family of the replay (mitcad#155,
/// mitcad#785): relationship and tangent items as constraint sets. The
/// joints family reaches it through `Joints::assembly_item`.
pub trait Relationships<K: ImportKernel> {
    /// A relationship item: its constraints as one constraint set.
    fn relationship_item(&mut self, at: usize, index: i64, item: &TimelineItem);

    /// The occurrences the file puts back at the relationship item at
    /// `index` where it had them before the last captured position, each
    /// with that placement in its parent, where the replay has them
    /// elsewhere (mitcad#4303, [`Captures::put_back`]).
    ///
    /// [`Captures::put_back`]: mitcad_import_replay::captures::Captures::put_back
    fn put_back(&self, index: i64) -> Vec<(OccurrenceUid, Transform)>;

    /// Puts `back` there by a captured position of the item (one per
    /// component they are placed in); its features where every one is
    /// there and nothing else moved, else None (the caller takes them
    /// back).
    fn capture_back(
        &mut self,
        item: &TimelineItem,
        index: i64,
        back: &[(OccurrenceUid, Transform)],
    ) -> Option<Vec<mitcad_model::FeatureUid>>;

    /// The relationship item's constraint set (see the module
    /// documentation), after the captured positions `captured` of the item
    /// that put `back` occurrences back (mitcad#4303; none: `(&[], 0)`).
    /// Whether the set came in.
    fn relationship_set(
        &mut self,
        at: usize,
        index: i64,
        item: &TimelineItem,
        captured: (&[mitcad_model::FeatureUid], usize),
    ) -> bool;

    /// A row's definition in its component, or why it is left out; the
    /// item is at timeline index `index`. With `next`, a side inside a
    /// component of another document whose occurrences are not here is
    /// where the file next records its own occurrence after the item
    /// (mitcad#4159, see [`Relationships::row_side`]); an error when no
    /// side is.
    fn relation_row(
        &self,
        item: &TimelineItem,
        index: i64,
        row: &Value,
        next: bool,
    ) -> Result<(ComponentUid, Row), String>;

    /// A row's side (`occurrenceOne` with `entitiesOne`, or `Two`): the
    /// component its path starts in and its path; for a side inside a
    /// component of another document whose occurrences are not here, the
    /// path down to that component's occurrence and where the file has the
    /// side's own occurrence in it (mitcad#3923). With `next`, that is
    /// where the first later captured position that lists the side's own
    /// occurrence has it, where there is one (mitcad#4159: the item moved
    /// it inside that component), and the last value says so.
    fn row_side(
        &self,
        item: &TimelineItem,
        index: i64,
        row: &Value,
        side: usize,
        next: bool,
    ) -> Result<(ComponentUid, Vec<OccurrenceUid>, Option<Transform>, bool), String>;

    /// Puts the occurrences of `paths` where the file places them right
    /// after the item at timeline index `index` (mitcad#4040,
    /// [`Captures::start_at`]), where the replay still has them where they
    /// start, at their end placements: nothing earlier in the timeline
    /// placed them, the file did not move them before the item, and a later
    /// captured position puts them where they end. An occurrence that
    /// cannot start there alone (others would move with it) stays where it
    /// was. Whether any occurrence was moved (each one an undo step).
    ///
    /// [`Captures::start_at`]: mitcad_import_replay::captures::Captures::start_at
    fn start_where_the_file_has(&mut self, index: i64, paths: &[Vec<OccurrenceUid>]) -> bool;

    /// Adds a constraint set to `component`; kept when every occurrence
    /// stays where it was, where the file places it after the item or
    /// where it ends, within [`held`], or, for an occurrence the file
    /// records no placement for at the item and next places by a captured
    /// position, wherever the set's rows all hold (mitcad#4040: the file
    /// keeps nothing of the item's own move to compare with, and the
    /// captured position puts it where the file next has it). With
    /// `at_file` (every row holds where the file places the occurrences
    /// right after the item and at its end), an occurrence a row names
    /// that the file places next by a captured position may also end
    /// wherever the set's rows all hold (mitcad#4233: the solve started
    /// elsewhere than the file's, where an earlier relationship that does
    /// not come in left it). Else taken back, with how far one moved.
    fn add_held(
        &mut self,
        def: &Value,
        name: Option<&str>,
        component: ComponentUid,
        index: i64,
        at_file: bool,
    ) -> Result<mitcad_model::FeatureUid, String>;

    /// What the `constraint_row` query measures between two references
    /// (mitcad#778: asked of the model, without the api), with their
    /// frames where the file places the occurrences of their paths right
    /// after the item at timeline index `index` (mitcad#3937); at
    /// [`At::Next`], each occurrence the file records no placement for at
    /// the item where it next records one (mitcad#4025,
    /// [`Captures::next_step`]), and a part inside a copy of another
    /// document where the design's captured positions next place it inside
    /// (mitcad#4041, [`Captures::next_in_copy`]); at [`At::End`], each where
    /// the file places it at the end of its timeline (mitcad#4233); at
    /// [`At::Inside`], as right after the item with each part inside a copy
    /// where the file has it inside then (mitcad#4305).
    ///
    /// [`Captures::next_step`]: mitcad_import_replay::captures::Captures::next_step
    /// [`Captures::next_in_copy`]: mitcad_import_replay::captures::Captures::next_in_copy
    fn measures(
        &self,
        component: ComponentUid,
        a: (&Value, &[OccurrenceUid]),
        b: (&Value, &[OccurrenceUid]),
        index: i64,
        at: At,
    ) -> Result<Map<String, Value>, String>;

    /// The reference for one of the file's frames on a side: the face or
    /// edge the file's own reference names (`entity`, mitcad#4985) where it
    /// gives the frame, else the one nearest `point` that does.
    fn reference(
        &self,
        side: &Side,
        kind: Kind,
        frame: &Transform,
        point: Option<Vec3>,
        entity: Option<&Value>,
    ) -> Result<Reference, String>;

    /// Faces and edges of `component`'s bodies at the marker that give the
    /// frame's plane, axis, circle or point, those nearest `point` first;
    /// `widened`: within the import's geometric tolerance and [`TURNED`]
    /// rather than exactly (mitcad#4256).
    fn geometry_for(
        &self,
        component: ComponentUid,
        kind: Kind,
        frame: &Transform,
        point: Option<Vec3>,
        widened: bool,
    ) -> Vec<Value>;

    /// How far a point (the component's coordinates, mm) is from a face or
    /// edge of a body, where the kernel measures it.
    fn distance_to(&self, body: mitcad_model::BodyUid, name: &TopoName, p: Vec3) -> Option<f64>;

    /// A tangent relationship item: a `tangent` row between the faces the
    /// file's points are on, where they are planar, cylindrical or
    /// spherical.
    fn tangent_item(&mut self, at: usize, index: i64, item: &TimelineItem);

    fn tangent_set(&mut self, at: usize, index: i64, item: &TimelineItem) -> Result<(), String>;

    /// A planar, cylindrical or spherical face of `component`'s bodies at
    /// the marker that `point` lies on, with its kind.
    fn face_at(
        &self,
        component: ComponentUid,
        point: Vec3,
    ) -> Option<(Value, &'static str, SurfaceGeometry)>;

    /// The levels of a side's path above its first occurrence that the
    /// design's captured positions next place, after the item at `index`,
    /// elsewhere inside a copy of another document than the replay has it
    /// (mitcad#4041): the occurrences to make flexible so that a set moves
    /// that part inside them. Empty where there is none.
    fn moved_inside(&self, path: &[OccurrenceUid], index: i64) -> Vec<OccurrenceUid>;

    /// [`Relationships::add_held`], with every occurrence the set's solve
    /// moves off where it may be when it is taken back (none when it is
    /// kept).
    fn add_held_moving(
        &mut self,
        def: &Value,
        name: Option<&str>,
        component: ComponentUid,
        index: i64,
        at_file: bool,
    ) -> Result<mitcad_model::FeatureUid, (String, Vec<OccurrenceUid>)>;

    /// [`Relationships::add_held`]; where the set's solve moves an
    /// occurrence of a copy of another document that the file keeps where
    /// it is, and a part inside it that the design's captured positions
    /// next place elsewhere inside (mitcad#4511, [`Relationships::slid_inside`]),
    /// that occurrence (and those down to the part) is made flexible and
    /// the set added again, a few times at most. Whether an occurrence was
    /// made flexible for it; on failure the flexible ones are taken back
    /// and the reason is the first try's.
    fn add_flexing(
        &mut self,
        def: &Value,
        name: Option<&str>,
        component: ComponentUid,
        index: i64,
        at_file: bool,
    ) -> Result<(mitcad_model::FeatureUid, bool), String>;

    /// The occurrences to make flexible so that a set's solve moves a part
    /// inside `occurrence` rather than `occurrence` itself (mitcad#4511):
    /// `occurrence` is where the file places it after the item at `index`,
    /// and a part inside its component (or inside a part of it, down to
    /// [`SLID_LEVELS`] levels) is where the replay has it elsewhere than the
    /// design's next captured position places it inside a copy of another
    /// document ([`Captures::next_in_copy`]): the chain from `occurrence`
    /// down to that part's parent occurrence. None where there is none.
    ///
    /// [`Captures::next_in_copy`]: mitcad_import_replay::captures::Captures::next_in_copy
    fn slid_inside(&self, occurrence: OccurrenceUid, index: i64) -> Option<Vec<OccurrenceUid>>;

    /// Whether every row of the constraint set `uid` holds at the marker.
    fn set_holds(&self, uid: mitcad_model::FeatureUid) -> bool;

    /// Traces why a set added with occurrences made flexible for it
    /// (mitcad#4511) does not hold: its rows, its warnings, and the rows of
    /// other sets that do not hold with no feature moving them off.
    fn trace_flexed_solve(&self, uid: mitcad_model::FeatureUid, index: i64);
}

/// How many levels below an occurrence [`Relationships::slid_inside`]
/// looks for a part moved inside a copy (mitcad#4511).
const SLID_LEVELS: usize = 4;

/// How many times [`Relationships::add_flexing`] makes occurrences
/// flexible and adds a set again (mitcad#4511).
const FLEX_TRIES: usize = 3;

/// The parts below `occurrence` (its component's occurrences, then
/// theirs, `levels` deep) that the design's captured positions next place
/// elsewhere inside a copy of another document than the replay has them
/// (mitcad#4511): the chain of occurrences from `occurrence` down to the
/// first such part's parent occurrence.
fn chain_to_slid<K: ImportKernel>(
    importer: &Importer<'_, K>,
    occurrence: OccurrenceUid,
    index: i64,
    levels: usize,
) -> Option<Vec<OccurrenceUid>> {
    if levels == 0 {
        return None;
    }
    let a = importer.doc.assembly();
    let component = a.occurrence(occurrence)?.component;
    let children: Vec<OccurrenceUid> = a.children(component).map(|c| c.uid).collect();
    let slid = children.iter().any(|c| {
        importer
            .captures
            .next_in_copy(*c, index)
            .is_some_and(|next| {
                importer
                    .doc
                    .placement(*c)
                    .is_none_or(|p| !same_place(&p, &next))
            })
    });
    if slid {
        return Some(vec![occurrence]);
    }
    children.iter().find_map(|c| {
        chain_to_slid(importer, *c, index, levels - 1).map(|below| {
            let mut chain = vec![occurrence];
            chain.extend(below);
            chain
        })
    })
}

/// Makes the occurrences of copies of other documents that `rows` move a
/// part inside flexible (mitcad#4041, [`Row::flex`]): the set's solve then
/// moves the part inside the occurrence, as the file's relationship does,
/// not the whole occurrence. One the model refuses stays rigid (the set
/// then moves the occurrence and is left out with how far).
fn make_flexible<K: ImportKernel>(importer: &mut Importer<'_, K>, rows: &[&(usize, Row)]) {
    for (_, row) in rows {
        for o in &row.flex {
            if importer.doc.is_flexible(*o) {
                continue;
            }
            let made = importer.doc.set_occurrence_flexible(*o, true);
            if let Err(e) = made
                && mitcad_import_replay::tracing()
            {
                eprintln!("import: relationship set: {o} stays rigid: {e}");
            }
        }
    }
}

impl<K: ImportKernel> Relationships<K> for Importer<'_, K> {
    fn relationship_item(&mut self, at: usize, index: i64, item: &TimelineItem) {
        // Occurrences the file puts back at the item where it had them
        // before the last captured position (mitcad#4303): a captured
        // position of the item puts them there before its set. Where the
        // set does not come in so, the item is replayed without it.
        let back = self.put_back(index);
        if !back.is_empty() {
            let depth = self.doc.undo_depth();
            let kept = (
                self.report.relationships.clone(),
                self.report.items[at].clone(),
            );
            if let Some(captured) = self.capture_back(item, index, &back)
                && self.relationship_set(at, index, item, (&captured, back.len()))
            {
                return;
            }
            self.undo_to(depth);
            self.report.relationships = kept.0;
            self.report.items[at] = kept.1;
        }
        self.relationship_set(at, index, item, (&[], 0));
    }

    fn put_back(&self, index: i64) -> Vec<(OccurrenceUid, Transform)> {
        let a = self.doc.assembly();
        a.occurrences
            .iter()
            .filter(|o| !o.grounded && o.pattern.is_none())
            .filter_map(|o| {
                let t = self.captures.put_back(o.uid, index)?;
                let now = self.doc.placement(o.uid)?;
                (!same_place(&now, &t)).then_some((o.uid, t))
            })
            .collect()
    }

    fn capture_back(
        &mut self,
        item: &TimelineItem,
        index: i64,
        back: &[(OccurrenceUid, Transform)],
    ) -> Option<Vec<mitcad_model::FeatureUid>> {
        let before = self.placements();
        let mut groups: BTreeMap<ComponentUid, Vec<Value>> = BTreeMap::new();
        for (o, t) in back {
            let Some(parent) = self.doc.assembly().occurrence(*o).map(|x| x.parent) else {
                continue;
            };
            groups
                .entry(parent)
                .or_default()
                .push(json!({"occurrence": o.to_string(), "transform": matrix_rows(t)}));
        }
        let mut uids = Vec::new();
        for (component, positions) in groups {
            let def = json!({"type": "capture_position", "positions": positions});
            match self.add_in(&def, item.name(), component) {
                Ok(uid) => uids.push(uid),
                Err(e) => {
                    if mitcad_import_replay::tracing() {
                        eprintln!("import: item {index}: the occurrences put back: {e}");
                    }
                    return None;
                }
            }
        }
        // Each where the file has it after the item, and nothing else moved
        // (a rigid group would carry others along).
        let placed = back
            .iter()
            .all(|(o, t)| self.doc.placement(*o).is_some_and(|p| same_place(&p, t)))
            && before.iter().all(|(u, b)| {
                back.iter().any(|(o, _)| o == u)
                    || self.doc.placement(*u).is_some_and(|p| same_place(&p, b))
            });
        if mitcad_import_replay::tracing() {
            let a = self.doc.assembly();
            let names: Vec<String> = back.iter().map(|(o, _)| a.occurrence_name(*o)).collect();
            eprintln!(
                "import: item {index}: the file puts back {} where it had them before the last \
                 captured position: {}",
                names.join(", "),
                if placed {
                    "a captured position of the item places them there"
                } else {
                    "others moved with them"
                }
            );
        }
        placed.then_some(uids)
    }

    fn relationship_set(
        &mut self,
        at: usize,
        index: i64,
        item: &TimelineItem,
        (captured, back): (&[mitcad_model::FeatureUid], usize),
    ) -> bool {
        let d = detail(item);
        let rows = d["rows"].as_array().cloned().unwrap_or_default();
        self.report.relationships.rows += rows.len();
        if rows.is_empty() {
            self.report
                .relationships
                .skipped("its constraints were not decoded");
            self.note(at, Outcome::Skipped, "its constraints were not decoded");
            return false;
        }
        // The rows' occurrences, to start where the file has them at the
        // item where the set does not hold where they are (mitcad#4040).
        let paths: Vec<Vec<OccurrenceUid>> = rows
            .iter()
            .flat_map(|row| {
                (0..2).filter_map(|side| {
                    self.row_side(item, index, row, side, false)
                        .ok()
                        .map(|(_, path, _, _)| path)
                })
            })
            .collect();
        // Each row's definition, or why it is left out.
        let mut component = None;
        let mut ready: Vec<(usize, Row)> = Vec::new();
        let mut reasons: Vec<String> = Vec::new();
        for (k, row) in rows.iter().enumerate() {
            // A side inside a component of another document whose
            // occurrences are not here is where the file has its own
            // occurrence before the item; where the row does not hold there,
            // it is measured where the file next records that occurrence
            // (mitcad#4159: the item moved it inside that component).
            // (A row left out for another reason is left out again there,
            // with the first reason.)
            let found = self
                .relation_row(item, index, row, false)
                .or_else(|why| self.relation_row(item, index, row, true).map_err(|_| why));
            match found {
                Ok((c, r)) if component.is_none_or(|x| x == c) => {
                    component = Some(c);
                    ready.push((k, r));
                }
                Ok(_) => reasons.push(format!(
                    "row {}: its sides start in another component than row 1's",
                    k + 1
                )),
                Err(why) => {
                    self.report.relationships.skipped(&why_short(&why));
                    reasons.push(format!("row {}: {why}", k + 1));
                }
            }
        }
        let Some(component) = component else {
            self.note(at, Outcome::Skipped, reasons.join("; "));
            return false;
        };
        // All rows, else as many as hold together (in order).
        let name = item.name();
        let set = |rows: &[&(usize, Row)]| {
            json!({"type": "constraint_set",
                "rows": rows.iter().map(|(_, r)| r.def.clone()).collect::<Vec<_>>()})
        };
        // Whether every row holds where the file places the occurrences
        // after the item and at its end (mitcad#4233).
        let at_file = |rows: &[&(usize, Row)]| rows.iter().all(|(_, r)| r.at_end);
        let all: Vec<&(usize, Row)> = ready.iter().collect();
        // Each try with the occurrences of copies its rows move a part
        // inside made flexible (mitcad#4041), taken back with it; and with
        // those of copies the solve would move whose parts the file moves
        // inside instead (mitcad#4511, `add_flexing`).
        let depth = self.doc.undo_depth();
        make_flexible(self, &all);
        let mut uid = self
            .add_flexing(&set(&all), name, component, index, at_file(&all))
            .ok();
        if uid.is_none() {
            // The whole set again with its occurrences where the file has
            // them at the item (mitcad#4040); they go back where they were
            // when it does not hold there either.
            if self.start_where_the_file_has(index, &paths) {
                uid = self
                    .add_flexing(&set(&all), name, component, index, at_file(&all))
                    .ok();
            }
            if uid.is_none() {
                self.undo_to(depth);
            }
        }
        let mut kept = if uid.is_some() { all } else { Vec::new() };
        if uid.is_none() {
            // The rows one by one onto those that held (each trial taken
            // back), then the set of those.
            for r in &ready {
                let mut trial = kept.clone();
                trial.push(r);
                let depth = self.doc.undo_depth();
                make_flexible(self, &trial);
                match self.add_flexing(&set(&trial), name, component, index, at_file(&trial)) {
                    Ok(_) => {
                        self.undo_to(depth);
                        kept = trial;
                    }
                    Err(why) => {
                        self.undo_to(depth);
                        self.report.relationships.skipped(&why_short(&why));
                        reasons.push(format!("row {}: {why}", r.0 + 1));
                    }
                }
            }
            if !kept.is_empty() {
                let depth = self.doc.undo_depth();
                make_flexible(self, &kept);
                uid = self
                    .add_flexing(&set(&kept), name, component, index, at_file(&kept))
                    .ok();
                if uid.is_none() {
                    self.undo_to(depth);
                }
            }
        }
        let Some((uid, flexed)) = uid else {
            self.note(at, Outcome::Skipped, reasons.join("; "));
            return false;
        };
        let r = &mut self.report.relationships;
        r.sets += 1;
        r.translated += kept.len();
        let fixed: usize = kept.iter().map(|(_, r)| r.fixed).sum();
        r.fixed_sides += fixed;
        r.inserted_sides += kept.iter().map(|(_, r)| r.inserted).sum::<usize>();
        let mut notes = Vec::new();
        if fixed > 0 {
            notes.push(format!("{fixed} sides on fixed geometry"));
        }
        if flexed || kept.iter().any(|(_, r)| !r.flex.is_empty()) {
            notes.push(
                "it moves a part inside a component of another document, whose occurrence is \
                 flexible for it, as the file's relationship does"
                    .to_owned(),
            );
        }
        notes.extend(reasons.iter().cloned());
        // The occurrences the file puts back where they were before the
        // last captured position (mitcad#4303).
        match back {
            0 => {}
            1 => notes.push(
                "the file puts an occurrence back where it was before the captured position \
                 before the item: a captured position of the item places it there"
                    .to_owned(),
            ),
            n => notes.push(format!(
                "the file puts {n} occurrences back where they were before the captured \
                 position before the item: a captured position of the item places them there"
            )),
        }
        let def = set(&kept);
        // The rows' kinds, sides and values are the file's; each side on the
        // face or edge the file's own reference names, and the flip of a row
        // and the sign of an offset those that hold where the file places
        // the occurrences: read (mitcad#4985). A side found by its frame
        // alone, or a flip or sense the placements leave open, is inferred,
        // with why.
        let (provenance, unread) = set_provenance(rows.len(), &kept, flexed);
        if !unread.is_empty() {
            notes.push(format!("inputs inferred: {}", unread.join("; ")));
        }
        let candidate = Candidate::new(def)
            .with_note(notes.join("; "))
            .with_provenance(provenance);
        let mut uids = vec![uid];
        uids.extend_from_slice(captured);
        self.accepted(at, index, &uids, &candidate, None);
        if fixed > 0 || kept.len() < rows.len() {
            self.report.items[at].outcome = Outcome::Partial;
        }
        true
    }

    fn relation_row(
        &self,
        item: &TimelineItem,
        index: i64,
        row: &Value,
        next: bool,
    ) -> Result<(ComponentUid, Row), String> {
        let kind = row["type"]
            .as_str()
            .ok_or("its constraint was not decoded")?;
        let geometry: Vec<Kind> = row["geometry"]
            .as_array()
            .map(|g| {
                g.iter()
                    .filter_map(|k| k.as_str().and_then(Kind::of))
                    .collect()
            })
            .unwrap_or_default();
        let frames: Vec<Transform> = row
            .pointer("/_f3d/frames")
            .and_then(Value::as_array)
            .map(|f| f.iter().filter_map(file_frame).collect())
            .unwrap_or_default();
        let points: Vec<Vec3> = row
            .pointer("/_f3d/points")
            .and_then(Value::as_array)
            .map(|p| p.iter().filter_map(vec3).map(mm3).collect())
            .unwrap_or_default();
        let n = frames.len();
        if n < 2 || geometry.len() != n {
            return Err("its geometry was not decoded".to_owned());
        }
        let (component, one, inside_one, later_one) = self.row_side(item, index, row, 0, next)?;
        let (component_two, two, inside_two, later_two) =
            self.row_side(item, index, row, 1, next)?;
        if next && !later_one && !later_two {
            // Nothing to measure again (the caller keeps its first reason).
            return Err(String::new());
        }
        if component != component_two {
            return Err("its sides start in different components".to_owned());
        }
        if one == two {
            return Err(same_sides(&one));
        }
        let sides = [
            Side {
                end: self.path_end(component, &one),
                path: one,
            },
            Side {
                end: self.path_end(component, &two),
                path: two,
            },
        ];
        // The frame's side: a centring's first two are side one's.
        let side_of = |k: usize| if n == 4 { k / 2 } else { k };
        let inside = [inside_one, inside_two];
        // The file's own reference of each frame's face or edge
        // (mitcad#4985): the side's list in order (a centring's two faces).
        let entities = ["entitiesOne", "entitiesTwo"]
            .map(|key| row[key].as_array().cloned().unwrap_or_default());
        let entity_of = |k: usize| entities[side_of(k)].get(if n == 4 { k % 2 } else { 0 });
        let mut refs = Vec::new();
        for k in 0..n {
            let side = &sides[side_of(k)];
            // A side inside a component of another document: its frame
            // and point in the occurrence of that component.
            let (frame, point) = match &inside[side_of(k)] {
                Some(t) => (
                    t.after(&frames[k]),
                    points.get(k).map(|p| t.apply_point(*p)),
                ),
                None => (frames[k], points.get(k).copied()),
            };
            // (The file's face or edge of a side inside a component of
            // another document is in that document's part, not on the
            // occurrence the side goes on here.)
            let entity = inside[side_of(k)].is_none().then(|| entity_of(k)).flatten();
            let mut reference = self.reference(side, geometry[k], &frame, point, entity)?;
            if inside[side_of(k)].is_some() {
                reference.file = Err(
                    "it is inside a component of another document whose occurrences are not \
                     here"
                        .to_owned(),
                );
            }
            refs.push(reference);
            if mitcad_import_replay::tracing() {
                // Each side's path, its frame where the replay and the file
                // place the occurrences, and the geometry found for it.
                let a = self.doc.assembly();
                let names: Vec<String> = side.path.iter().map(|o| a.occurrence_name(*o)).collect();
                let [o, _, _, z] = parts(&frame);
                let now = self.doc.path_transform(&side.path);
                let after = self.path_world(&side.path, index, true);
                eprintln!(
                    "import: relationship row side {} ({}): path {names:?} ends in {}; frame \
                     origin {o:?} z {z:?}, point {:?}; world origin before the item {:?} z \
                     {:?}, where the file places it after the item {:?} z {:?}; reference {}; \
                     the file's own reference: {} (decoder: {})",
                    side_of(k) + 1,
                    geometry[k].as_str(),
                    a.name(side.end),
                    point,
                    now.apply_point(o),
                    now.apply_vector(z),
                    after.apply_point(o),
                    after.apply_vector(z),
                    refs[k].origin,
                    match &refs[k].file {
                        Ok(()) => "this one",
                        Err(why) => why.as_str(),
                    },
                    entity_of(k)
                        .and_then(|e| e.pointer("/_f3d/found"))
                        .and_then(Value::as_str)
                        .unwrap_or("not looked for")
                );
            }
        }
        let fixed = refs.iter().filter(|r| r.fixed).count();
        // The sides found by their frames alone (mitcad#4985).
        let mut unread: Vec<String> = refs
            .iter()
            .enumerate()
            .filter_map(|(k, r)| {
                let why = r.file.as_ref().err()?;
                let side = if side_of(k) == 0 { "one" } else { "two" };
                Some(format!(
                    "side {side}'s {} found by its frame: {why}",
                    geometry[k].as_str()
                ))
            })
            .collect();
        let inserted = refs.iter().filter(|r| r.inserted).count();
        let value = |key: &str| {
            row.get(key)
                .and_then(|r| serde_json::from_value::<ParamRef>(r.clone()).ok())
                .and_then(|r| self.value(&Some(r)))
        };
        let file_value = |key: &str| {
            row.pointer(&format!("/{key}/value"))
                .and_then(Value::as_f64)
        };
        let mut def = Map::new();
        let mut at_end = false;
        // The occurrences of copies the set must move a part inside.
        let mut flex: Vec<OccurrenceUid> = Vec::new();
        let pair = (geometry[0], geometry[1]);
        let r = |k: usize| refs[k].origin.clone();
        match kind {
            "center" if n == 4 => {
                def.insert("type".into(), json!("center"));
                def.insert("a".into(), r(0));
                def.insert("a2".into(), r(1));
                def.insert("b".into(), r(2));
                def.insert("b2".into(), r(3));
            }
            "align" | "angle" if n == 2 => {
                // Side two is a, side one b; a point or an axis on a plane
                // is a and the plane b.
                let (a, b) = match pair {
                    (Kind::Point | Kind::Axis, Kind::Plane) => (0, 1),
                    _ => (1, 0),
                };
                def.insert("a".into(), r(a));
                def.insert("b".into(), r(b));
                // The row's kind, flip and offset where the file places the
                // occurrences right after the item (`At::Next`: where it
                // next records them, see below; `At::End`: at its end). With
                // it, where the file's placements leave the flip or the
                // offset's sense open (both hold there), what was chosen
                // (mitcad#4985).
                let measured = |at: At| -> MeasuredRow {
                    let mut def = Map::new();
                    let mut choice = None;
                    let measures = self.measures(
                        component,
                        (&r(a), &sides[a].path),
                        (&r(b), &sides[b].path),
                        index,
                        at,
                    )?;
                    let angle = measures.get("angle").and_then(Value::as_f64).unwrap_or(0.0);
                    let same_way = angle < std::f64::consts::FRAC_PI_2;
                    let row_type = match (kind, pair) {
                        ("angle", _) => "angle",
                        (_, (Kind::Circle, Kind::Circle)) => "insert",
                        _ => "align",
                    };
                    def.insert("type".into(), json!(row_type));
                    match row_type {
                        "angle" => {
                            let want = file_value("angle").unwrap_or(0.0);
                            let fits = |angle: f64| (angle - want).abs() <= ANGULAR.sqrt();
                            let (straight, turned) =
                                (fits(angle), fits(std::f64::consts::PI - angle));
                            if straight && turned {
                                choice = Some(
                                    "the file's angle holds both ways round where it places the \
                                     occurrences",
                                );
                            }
                            let flip = if straight {
                                false
                            } else if turned {
                                true
                            } else {
                                return Err(format!(
                                    "it does not hold where the file places the occurrences: the \
                                 angle is {:.6} rad there",
                                    angle
                                ));
                            };
                            if let Some(v) = value("angle") {
                                def.insert("angle".into(), v);
                            }
                            if flip {
                                def.insert("flip".into(), json!(true));
                            }
                        }
                        _ => {
                            let planar = matches!(pair.0, Kind::Plane | Kind::Circle)
                                && matches!(pair.1, Kind::Plane | Kind::Circle);
                            // A point or an axis on a plane, whichever side
                            // the plane is (mitcad#3674: side one's plane, side
                            // two's point).
                            let on_plane = matches!(
                                pair,
                                (Kind::Point | Kind::Axis, Kind::Plane)
                                    | (Kind::Plane, Kind::Point | Kind::Axis)
                            );
                            let axial = !planar && !on_plane;
                            // Planes, circles and axes parallel there.
                            let off = angle.min(std::f64::consts::PI - angle);
                            if (planar || axial) && off > TURNED {
                                return Err(format!(
                                    "it does not hold where the file places the occurrences: the \
                                 {} are at {angle:.6} rad there",
                                    if axial { "axes" } else { "normals" }
                                ));
                            }
                            // The same way (flip) or facing.
                            if planar && same_way {
                                def.insert("flip".into(), json!(true));
                            }
                            let want = file_value("offset").map_or(0.0, mm);
                            // Axes, circles' centres and points together
                            // there (mitcad#4006: a hole's axis 20 mm from the
                            // rod it was made concentric with, where the file
                            // places them, came in and pulled the part over).
                            // (a is side two, of kind `pair.1`; b side one.)
                            let apart = match (pair.1 == Kind::Point, pair.0 == Kind::Point) {
                                _ if !axial && row_type != "insert" => None,
                                (true, true) => Some("distance"),
                                // b a point: its distance from a's axis.
                                (false, true) => Some("radial_from_a"),
                                _ => Some("radial"),
                            };
                            if let Some(key) = apart {
                                let r = measures.get(key).and_then(Value::as_f64).unwrap_or(0.0);
                                if r > held() {
                                    return Err(if key == "distance" {
                                        format!(
                                            "it does not hold where the file places the \
                                         occurrences: the points are {r:.6} mm apart there"
                                        )
                                    } else if axial {
                                        format!(
                                            "it does not hold where the file places the \
                                         occurrences: the axes are {r:.6} mm apart there"
                                        )
                                    } else {
                                        format!(
                                            "it does not hold where the file places the \
                                         occurrences: the centres are {r:.6} mm apart there"
                                        )
                                    });
                                }
                            }
                            if axial {
                                if want.abs() > LINEAR {
                                    return Err("an offset between axes".to_owned());
                                }
                            } else {
                                let measured = measures
                                    .get("offset")
                                    .and_then(Value::as_f64)
                                    .ok_or("no offset measured")?;
                                let tol = held() + 1e-6 * (measured.abs() + want.abs());
                                let v = value("offset").unwrap_or(json!(want));
                                // The sense nearer the measured offset (both
                                // within the tolerance where the offset is
                                // smaller than it).
                                let (same, opposite) =
                                    ((measured - want).abs(), (measured + want).abs());
                                if want != 0.0 && same <= tol && opposite <= tol {
                                    choice = Some(
                                        "its offset holds in either sense where the file places \
                                         the occurrences",
                                    );
                                }
                                if same <= tol && same <= opposite {
                                    if want != 0.0 {
                                        def.insert("offset".into(), v);
                                    }
                                } else if opposite <= tol {
                                    def.insert("offset".into(), negated(&v));
                                } else {
                                    return Err(format!(
                                        "it does not hold where the file places the occurrences: \
                                     the offset is {measured:.6} mm there, the file's {want:.6} mm"
                                    ));
                                }
                            }
                        }
                    }
                    Ok((def, choice))
                };
                // An occurrence of the row the file records no placement for
                // at the item (the item moved it without the file keeping
                // that move, mitcad#4025): where the file next records it is
                // where the item left it, unless a later item moved it on,
                // so the row is measured there too where it does not hold
                // with the file's earlier placement.
                // A part inside a copy of another document likewise where
                // the design's captured positions next place it inside
                // (mitcad#4041).
                let unrecorded = [&sides[a].path, &sides[b].path].iter().any(|p| {
                    p.iter().any(|o| {
                        self.captures.next_step(*o, index).is_some()
                            || self.captures.next_in_copy(*o, index).is_some()
                    })
                });
                // A part inside a copy of another document that the
                // design's captured positions place inside: the copy starts
                // it where they leave it at the end, so where the row does
                // not hold there it is measured where the file has the part
                // inside at the item (its last captured placement up to the
                // item, else where its document stores it; mitcad#4305).
                let inside = [&sides[a].path, &sides[b].path].iter().any(|p| {
                    p.iter()
                        .any(|o| self.captures.inside_after(*o, index).is_some())
                });
                let more = match measured(At::After) {
                    Ok(more) => more,
                    Err(why) => match inside.then(|| measured(At::Inside).ok()).flatten() {
                        Some(more) => more,
                        None if unrecorded => {
                            let more = measured(At::Next).map_err(|_| why)?;
                            // Held only with a part inside a copy where the
                            // file next places it inside: the set moves that
                            // part inside the copy's occurrence, as the
                            // file's relationship does.
                            for side in &sides {
                                for o in self.moved_inside(&side.path, index) {
                                    if !flex.contains(&o) {
                                        flex.push(o);
                                    }
                                }
                            }
                            more
                        }
                        None => return Err(why),
                    },
                };
                // The row holds where the file places the occurrences at
                // its end too, the same way (mitcad#4233: `add_held` may
                // then let a set's solve leave an occurrence elsewhere
                // until a captured position places it).
                at_end = measured(At::End).is_ok_and(|(end, _)| end == more.0);
                let (more, choice) = more;
                def.extend(more);
                unread.extend(choice.map(str::to_owned));
            }
            _ => {
                return Err(format!(
                    "{kind} of {} is no constraint row of MitCad's",
                    geometry
                        .iter()
                        .map(|g| g.as_str())
                        .collect::<Vec<_>>()
                        .join(" and ")
                ));
            }
        }
        if !flex.is_empty() {
            unread.push(
                "it holds only with a part moved inside a component of another document".to_owned(),
            );
        }
        Ok((
            component,
            Row {
                def: Value::Object(def),
                fixed,
                inserted,
                at_end,
                flex,
                unread,
            },
        ))
    }

    fn row_side(
        &self,
        item: &TimelineItem,
        index: i64,
        row: &Value,
        side: usize,
        next: bool,
    ) -> Result<(ComponentUid, Vec<OccurrenceUid>, Option<Transform>, bool), String> {
        let (key, entities, label) = match side {
            0 => ("occurrenceOne", "entitiesOne", "side one's occurrence"),
            _ => ("occurrenceTwo", "entitiesTwo", "side two's occurrence"),
        };
        let why = match self.occurrence_path(item, &row[key], label) {
            Ok((component, path)) => return Ok((component, path, None, false)),
            Err(why) if why.contains("inside a component of another document") => why,
            Err(why) => return Err(why),
        };
        // The occurrence of this design the side is inside, and the
        // placement the file keeps with the side's faces and edges: where
        // the occurrence they were picked in is, in the item's component,
        // before the item (SCHEMA.md, `_f3d.context`).
        let Some(outer) = outer_levels(&row[key]) else {
            return Err(why);
        };
        let Some(context) = row[entities].as_array().and_then(|list| {
            list.iter()
                .find_map(|e| e.pointer("/_f3d/context").and_then(matrix))
        }) else {
            return Err(why);
        };
        let (component, path) = self.occurrence_path(item, &outer, label)?;
        let a = self.doc.assembly();
        if next {
            // Where the first later captured position that lists the side's
            // own occurrence (the levels inside, by their GUIDs) has it, in
            // the occurrence of this design it is inside then (mitcad#4159).
            let levels = outer
                .pointer("/_f3d/path")
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            let inner: Vec<String> = row[key]
                .pointer("/_f3d/path_guids")
                .and_then(Value::as_array)
                .map(|g| {
                    g.iter()
                        .skip(levels)
                        .map(|g| g.as_str().unwrap_or_default().to_owned())
                        .collect()
                })
                .unwrap_or_default();
            let later = (!inner.is_empty() && inner.iter().all(|g| !g.is_empty()))
                .then(|| self.captures.next_inside(a, &path, &inner, index))
                .flatten();
            if let Some((above, placement)) = later {
                return Ok((
                    component,
                    path,
                    Some(inverse(&above).after(&placement)),
                    true,
                ));
            }
        }
        let before = path.iter().fold(Transform::IDENTITY, |t, o| {
            let stored = a
                .occurrence(*o)
                .map_or(Transform::IDENTITY, |x| x.transform);
            t.after(
                &self
                    .captures
                    .placement_after(a, *o, index - 1)
                    .unwrap_or(stored),
            )
        });
        Ok((
            component,
            path,
            Some(inverse(&before).after(&context)),
            false,
        ))
    }

    fn start_where_the_file_has(&mut self, index: i64, paths: &[Vec<OccurrenceUid>]) -> bool {
        let mut any = false;
        let mut seen: Vec<OccurrenceUid> = Vec::new();
        for &o in paths.iter().flatten() {
            if seen.contains(&o) {
                continue;
            }
            seen.push(o);
            let Some(start) = self.captures.start_at(o, index) else {
                if mitcad_import_replay::tracing() {
                    eprintln!(
                        "import: item {index}: {} does not start where the file has it: {}",
                        self.doc.assembly().occurrence_name(o),
                        self.captures.why_not_start_at(o, index)
                    );
                }
                continue;
            };
            let Some(x) = self.doc.assembly().occurrence(o) else {
                continue;
            };
            if x.grounded || x.pattern.is_some() {
                continue;
            }
            let own = x.transform;
            let Some(now) = self.doc.placement(o) else {
                continue;
            };
            // Still where it starts, at its end placement: nothing earlier
            // in the timeline placed it.
            let end = self.captures.final_placement(o, own);
            if !same_place(&now, &own) || !same_place(&own, &end) || same_place(&now, &start) {
                if mitcad_import_replay::tracing() {
                    eprintln!(
                        "import: item {index}: {} stays: now {:?}, own {:?}, end {:?}, where \
                         the file has it {:?}",
                        self.doc.assembly().occurrence_name(o),
                        now.translation,
                        own.translation,
                        end.translation,
                        start.translation
                    );
                }
                continue;
            }
            let before = self.placements();
            let depth = self.doc.undo_depth();
            let moved = self.doc.set_occurrence_transform(o, start, false);
            // It alone moves, and to where the file has it (a member of a
            // rigid group would carry the others, an earlier row on it
            // would move them).
            let alone = moved.is_ok()
                && self
                    .doc
                    .placement(o)
                    .is_some_and(|p| same_place(&p, &start))
                && before.iter().all(|(u, b)| {
                    *u == o || self.doc.placement(*u).is_some_and(|p| same_place(&p, b))
                });
            if mitcad_import_replay::tracing() {
                eprintln!(
                    "import: item {index}: {} starts where the file has it after the item {:?} \
                     instead of its end placement {:?}: {}",
                    self.doc.assembly().occurrence_name(o),
                    start.translation,
                    now.translation,
                    match (&moved, alone) {
                        (Ok(_), true) => "moved".to_owned(),
                        (Ok(_), false) => "taken back (others moved with it)".to_owned(),
                        (Err(e), _) => format!("not moved: {e}"),
                    }
                );
            }
            if alone {
                any = true;
            } else {
                self.undo_to(depth);
            }
        }
        any
    }

    fn add_held(
        &mut self,
        def: &Value,
        name: Option<&str>,
        component: ComponentUid,
        index: i64,
        at_file: bool,
    ) -> Result<mitcad_model::FeatureUid, String> {
        self.add_held_moving(def, name, component, index, at_file)
            .map_err(|(why, _)| why)
    }

    fn add_held_moving(
        &mut self,
        def: &Value,
        name: Option<&str>,
        component: ComponentUid,
        index: i64,
        at_file: bool,
    ) -> Result<mitcad_model::FeatureUid, (String, Vec<OccurrenceUid>)> {
        let depth = self.doc.undo_depth();
        let before = self.placements();
        if mitcad_import_replay::tracing() {
            // The earlier rows of the component that do not hold where the
            // occurrences are before the set.
            for e in self.doc.features() {
                let Some(r) = self.doc.constraint_result(e.uid) else {
                    continue;
                };
                if r.component != component {
                    continue;
                }
                for (i, row) in r.rows.iter().enumerate() {
                    if !row.holds {
                        eprintln!(
                            "import: relationship set before {}: {} row {} does not hold (moved \
                             off by {:?})",
                            name.unwrap_or(""),
                            e.name,
                            i + 1,
                            row.moved_off_by
                        );
                    }
                }
            }
        }
        let uid = self
            .add_in(def, name, component)
            .map_err(|why| (why, Vec::new()))?;
        let a = self.doc.assembly();
        let held = held();
        let near = |p: &Transform, q: &Transform| {
            geom::distance(p.translation, q.translation) <= held
                && (0..3).all(|i| (0..3).all(|j| (p.linear[i][j] - q.linear[i][j]).abs() <= TURNED))
        };
        // Whether the set's rows all hold where its solve leaves the
        // occurrences.
        let rows_hold = self
            .doc
            .constraint_result(uid)
            .is_some_and(|r| !r.rows.is_empty() && r.rows.iter().all(|row| row.holds));
        // The occurrences the set's rows name (their paths' levels).
        let named: Vec<String> = def["rows"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|row| ["a", "a2", "b", "b2"].map(|k| row[k]["occurrence"].clone()))
            .filter_map(|v| v.as_str().map(str::to_owned))
            .flat_map(|path| path.split('/').map(str::to_owned).collect::<Vec<_>>())
            .collect();
        // Every occurrence the set moves off where it may be, with how far
        // (the first one's is the reason).
        let off: Vec<(OccurrenceUid, String)> = a
            .occurrences
            .iter()
            .filter_map(|o| {
                let p = self.doc.placement(o.uid)?;
                let file = self.captures.final_placement(o.uid, o.transform);
                // A row names it, the file records no placement of it at the
                // item and places it next by a captured position (mitcad#4040:
                // a relationship moved
                // a magazine 231.36 mm back along a profile, and the next
                // placement the file records, a captured position's, also lifts
                // it 56.34 mm).
                let unrecorded = || {
                    named.contains(&o.uid.to_string())
                        && self
                            .captures
                            .next_step(o.uid, index)
                            .is_some_and(|next| self.captures.captured_at(o.uid, next))
                };
                // A row names it, every row holds where the file places the
                // occurrences right after the item and at its end, and the
                // next item that places it is a captured position (mitcad#4233:
                // an earlier relationship that does not come in left an
                // occurrence 713 mm from where the file has it at a
                // relationship whose solve only moves it 2.33 mm; the rows
                // hold where the file
                // has it, so the solve's place differs from the file's only
                // along directions the rows leave free, and the captured
                // position puts it where the file next has it).
                let placed_next = || {
                    at_file
                        && named.contains(&o.uid.to_string())
                        && self.captures.next_placed_by_capture(o.uid, index)
                };
                let kept = before.get(&o.uid).is_some_and(|b| near(&p, b))
                    || near(&p, &file)
                    || self
                        .captures
                        .placement_after(a, o.uid, index)
                        .is_some_and(|t| near(&p, &t))
                    || (rows_hold && (unrecorded() || placed_next()));
                (!kept).then(|| {
                    (
                        o.uid,
                        format!(
                            "it moves {} by {}",
                            a.occurrence_name(o.uid),
                            crate::joints::gap(&p, &file)
                        ),
                    )
                })
            })
            .collect();
        if let Some((_, why)) = off.first() {
            let why = why.clone();
            let moved: Vec<OccurrenceUid> = off.iter().map(|(o, _)| *o).collect();
            if mitcad_import_replay::tracing() {
                // Every occurrence the set moved: where it was, where the
                // solve put it, where the file places it after the item.
                for o in &a.occurrences {
                    let (Some(p), Some(b)) = (self.doc.placement(o.uid), before.get(&o.uid)) else {
                        continue;
                    };
                    if near(&p, b) {
                        continue;
                    }
                    let after = self.captures.placement_after(a, o.uid, index);
                    eprintln!(
                        "import: relationship set moved {}: before {:?} now {:?} (gap {}); file \
                         after the item {:?}; grounded {}",
                        a.occurrence_name(o.uid),
                        b.translation,
                        p.translation,
                        crate::joints::gap(&p, b),
                        after.map(|t| t.translation),
                        o.grounded
                    );
                }
            }
            self.undo_to(depth);
            return Err((why, moved));
        }
        Ok(uid)
    }

    fn add_flexing(
        &mut self,
        def: &Value,
        name: Option<&str>,
        component: ComponentUid,
        index: i64,
        at_file: bool,
    ) -> Result<(mitcad_model::FeatureUid, bool), String> {
        let depth = self.doc.undo_depth();
        let (first, mut moved) = match self.add_held_moving(def, name, component, index, at_file) {
            Ok(uid) => return Ok((uid, false)),
            Err(e) => e,
        };
        for _ in 0..FLEX_TRIES {
            // The first occurrence the solve moved whose part inside the
            // file moves instead (the set is taken back: each is where it
            // was).
            let Some(chain) = moved.iter().find_map(|o| self.slid_inside(*o, index)) else {
                break;
            };
            let mut made = false;
            for o in chain {
                if self.doc.is_flexible(o) {
                    continue;
                }
                let result = self.doc.set_occurrence_flexible(o, true);
                made |= result.is_ok();
                if mitcad_import_replay::tracing() {
                    eprintln!(
                        "import: item {index}: {} made flexible (a part inside it is elsewhere \
                         than the design's next captured position has it): {result:?}",
                        self.doc.assembly().occurrence_name(o)
                    );
                }
            }
            if !made {
                break;
            }
            moved = match self.add_held_moving(def, name, component, index, at_file) {
                // Kept only where its rows all hold: a solve that cannot
                // move the part inside leaves every occurrence where it
                // was, which is no evidence.
                Ok(uid) if self.set_holds(uid) => return Ok((uid, true)),
                Ok(uid) => {
                    if mitcad_import_replay::tracing() {
                        self.trace_flexed_solve(uid, index);
                    }
                    break;
                }
                Err((_, moved)) => moved,
            };
        }
        self.undo_to(depth);
        Err(first)
    }

    fn set_holds(&self, uid: mitcad_model::FeatureUid) -> bool {
        self.doc
            .constraint_result(uid)
            .is_some_and(|r| !r.rows.is_empty() && r.rows.iter().all(|row| row.holds))
    }

    fn trace_flexed_solve(&self, uid: mitcad_model::FeatureUid, index: i64) {
        let a = self.doc.assembly();
        if let Some(r) = self.doc.constraint_result(uid) {
            for (i, row) in r.rows.iter().enumerate() {
                eprintln!(
                    "import: item {index}: flexed set row {} ({:?}) holds {} value {:?}",
                    i + 1,
                    row.kind,
                    row.holds,
                    row.value
                );
            }
        }
        for w in self.doc.warnings(uid) {
            eprintln!("import: item {index}: flexed set warning: {w}");
        }
        // The other sets and joints whose rows do not hold, with their
        // warnings (a set of a copy brought into the solve through the
        // flexible occurrence warns there).
        for e in self.doc.features() {
            if e.uid == uid {
                continue;
            }
            let off: Vec<usize> = self
                .doc
                .constraint_result(e.uid)
                .map(|r| {
                    r.rows
                        .iter()
                        .enumerate()
                        .filter(|(_, row)| !row.holds && row.moved_off_by.is_none())
                        .map(|(i, _)| i + 1)
                        .collect()
                })
                .unwrap_or_default();
            let flexible_warnings: Vec<&String> = self
                .doc
                .warnings(e.uid)
                .iter()
                .filter(|w| w.contains("flexible"))
                .collect();
            if !off.is_empty() || !flexible_warnings.is_empty() {
                eprintln!(
                    "import: item {index}: flexed solve: {} ({}) rows not holding {off:?}, \
                     warnings {flexible_warnings:?}",
                    e.name,
                    a.name(e.component)
                );
            }
        }
    }

    fn slid_inside(&self, occurrence: OccurrenceUid, index: i64) -> Option<Vec<OccurrenceUid>> {
        let a = self.doc.assembly();
        let o = a.occurrence(occurrence)?;
        if o.grounded || o.pattern.is_some() {
            return None;
        }
        // The file keeps it where it is (the set is taken back) right after
        // the item: what moves there is inside it.
        let now = self.doc.placement(occurrence)?;
        let file = self.captures.placement_after(a, occurrence, index)?;
        if !same_place(&now, &file) {
            return None;
        }
        chain_to_slid(self, occurrence, index, SLID_LEVELS)
    }

    fn measures(
        &self,
        component: ComponentUid,
        (a, a_path): (&Value, &[OccurrenceUid]),
        (b, b_path): (&Value, &[OccurrenceUid]),
        index: i64,
        at: At,
    ) -> Result<Map<String, Value>, String> {
        let references = |e: String| format!("its references: {e}");
        if !self.doc.assembly().exists(component) {
            return Err(references(format!("no component {component}")));
        }
        let side = |v: &Value| {
            serde_json::from_value::<RowSide>(v.clone())
                .map_err(|e| references(format!("invalid query: {e}")))
        };
        let (a, b) = (side(a)?, side(b)?);
        let row = self
            .doc
            .constraint_row(component, &a.reference(), &b.reference(), None, None, None)
            .map_err(references)?;
        // The query resolves the references where the replay has the
        // occurrences before the item, which mixes states: an occurrence an
        // earlier captured position holds is where that position puts it,
        // the others where the file places them at its end (mitcad#3937:
        // a part inside a sub-assembly at its final placement, the rail
        // it sits on where an earlier captured position holds it, every
        // row between them off by the same 254 mm). Each frame is taken
        // back into its path's end and placed where the file places the
        // path's occurrences right after the item, both sides in the one
        // state the file's rows hold in.
        // At `Next`, an occurrence the file records no placement for at
        // the item where it next records one, and a part inside a copy of
        // another document where the design's captured positions next
        // place it inside (mitcad#4041); at `End`, each where the file
        // places it at the end of its timeline (its last captured
        // placement, else its own placement).
        let world = |path: &[OccurrenceUid]| {
            let a = self.doc.assembly();
            match at {
                At::After => self.path_world(path, index, true),
                At::Next => path.iter().fold(Transform::IDENTITY, |t, o| {
                    let at = self
                        .captures
                        .next_step(*o, index)
                        .and_then(|i| self.captures.placement_after(a, *o, i))
                        .or_else(|| self.captures.next_in_copy(*o, index))
                        .or_else(|| self.captures.placement_after(a, *o, index))
                        .or_else(|| self.doc.placement(*o))
                        .unwrap_or(Transform::IDENTITY);
                    t.after(&at)
                }),
                At::Inside => path.iter().fold(Transform::IDENTITY, |t, o| {
                    let at = self
                        .captures
                        .placement_after(a, *o, index)
                        .or_else(|| self.captures.inside_after(*o, index))
                        .or_else(|| self.doc.placement(*o))
                        .unwrap_or(Transform::IDENTITY);
                    t.after(&at)
                }),
                At::End => end_world(self, path),
            }
        };
        let placed = |geo: &Geo, path: &[OccurrenceUid]| Geo {
            frame: world(path).after(&inverse(&self.doc.path_transform(path)).after(&geo.frame)),
            ..*geo
        };
        let (a, b) = (placed(&row.a, a_path), placed(&row.b, b_path));
        let mut out: Map<String, Value> = mitcad_model::constraints::measures(&a, &b)
            .iter()
            .map(|(k, v)| ((*k).to_owned(), json!(v)))
            .collect();
        // How far each origin is from the other's z axis, and from the
        // other origin (mitcad#4006: concentric axes and circles are
        // checked there too).
        let [oa, _, _, za] = parts(&a.frame);
        let [ob, _, _, zb] = parts(&b.frame);
        let off_axis = |p: Vec3, o: Vec3, z: Vec3| {
            let d: Vec3 = std::array::from_fn(|i| p[i] - o[i]);
            let along = d[0] * z[0] + d[1] * z[1] + d[2] * z[2];
            (0..3)
                .map(|i| (d[i] - along * z[i]).powi(2))
                .sum::<f64>()
                .sqrt()
        };
        out.insert("radial".into(), json!(off_axis(oa, ob, zb)));
        out.insert("radial_from_a".into(), json!(off_axis(ob, oa, za)));
        out.insert("distance".into(), json!(geom::distance(oa, ob)));
        Ok(out)
    }

    fn reference(
        &self,
        side: &Side,
        kind: Kind,
        frame: &Transform,
        point: Option<Vec3>,
        entity: Option<&Value>,
    ) -> Result<Reference, String> {
        let with_path = |geometry: Value| {
            let mut v = json!({"geometry": geometry});
            if !side.path.is_empty() {
                v["occurrence"] = json!(path_text(&side.path));
            }
            v
        };
        if self.components.is_inserted(side.end) && !self.components.is_filled(side.end) {
            let g = fixed(kind, frame)
                .ok_or("a circle on a component of another document (no edge of it here)")?;
            return Ok(Reference {
                origin: with_path(g),
                fixed: false,
                inserted: true,
                file: Err(
                    "it is on a component of another document that is not here (fixed geometry \
                     with the file's frame)"
                        .to_owned(),
                ),
            });
        }
        // The face or edge the file's own reference names (mitcad#4985).
        let file = file_geometry(self, side.end, entity);
        // Exactly where the file's frame is, else within the import's
        // geometric tolerance (mitcad#4256: a mirrored component's faces
        // 3.5e-6 mm and 3e-7 rad from the file's frames, the noise of the
        // placements the mirror is seen through). The file's own face or
        // edge where it is among them, else the one nearest the file's
        // point.
        // Where the names fit several faces (mitcad#5238), the one of them
        // that gives the frame; with several that do, none.
        let files: &[Value] = file.as_deref().unwrap_or_default();
        let exact = self.geometry_for(side.end, kind, frame, point, false);
        let mut several = None;
        let mut own = one_giving_frame(files, &exact).unwrap_or_else(|n| {
            several = Some(n);
            None
        });
        let mut found = exact.into_iter().next();
        if found.is_none() || (file.is_ok() && own.is_none() && several.is_none()) {
            let widened = self.geometry_for(side.end, kind, frame, point, true);
            if own.is_none() && several.is_none() {
                own = one_giving_frame(files, &widened).unwrap_or_else(|n| {
                    several = Some(n);
                    None
                });
            }
            found = found.or_else(|| widened.into_iter().next());
        }
        if let Some(g) = own {
            return Ok(Reference {
                origin: with_path(g),
                fixed: false,
                inserted: false,
                file: Ok(()),
            });
        }
        match found {
            Some(g) => Ok(Reference {
                origin: with_path(g),
                fixed: false,
                inserted: false,
                file: Err(match file {
                    Ok(_) if several.is_some() => format!(
                        "{} faces the file's names fit give its {} where the file's frame is",
                        several.unwrap_or_default(),
                        kind.as_str()
                    ),
                    Ok(_) => format!(
                        "the {} the file names does not give its {} where the file's frame is",
                        if entity.is_some_and(|e| e["kind"] == "edge") {
                            "edge"
                        } else {
                            "face"
                        },
                        kind.as_str()
                    ),
                    Err(why) => why,
                }),
            }),
            None => {
                let g = fixed(kind, frame)
                    .ok_or("no circular edge of the component is where the file's circle is")?;
                // Nothing of a component filled from another document is
                // where the file's frame is (an origin plane of that
                // document, say): fixed geometry of that component, as of
                // an empty one.
                let inserted =
                    self.components.is_inserted(side.end) || self.doc.in_import_scope(side.end);
                Ok(Reference {
                    origin: with_path(g),
                    fixed: !inserted,
                    inserted,
                    file: Err(format!(
                        "nothing of the side's bodies gives its {} where the file's frame is \
                         (fixed geometry with the frame)",
                        kind.as_str()
                    )),
                })
            }
        }
    }

    fn geometry_for(
        &self,
        component: ComponentUid,
        kind: Kind,
        frame: &Transform,
        point: Option<Vec3>,
        widened: bool,
    ) -> Vec<Value> {
        let [o, _, _, z] = parts(frame);
        let exact = LINEAR * (1.0 + o.iter().fold(0.0_f64, |m, v| m.max(v.abs())));
        let (tol, angular) = if widened {
            (exact + held(), TURNED)
        } else {
            (exact, ANGULAR)
        };
        let along =
            |d: Vec3| geom::unit(d).is_some_and(|d| geom::norm(geom::cross(d, z)) <= angular);
        let on_axis = |p: Vec3, d: Vec3| {
            geom::unit(d)
                .is_some_and(|d| geom::norm(geom::cross(geom::sub(o, p), d)) <= tol && along(d))
        };
        let mut found: Vec<(f64, Value)> = Vec::new();
        for body in self.doc.component_bodies(component) {
            for entity in self.body_frame_entities(body).iter() {
                let (fits, name) = match (kind, entity) {
                    (
                        Kind::Plane,
                        FrameEntity::Face(name, SurfaceGeometry::Plane { origin, normal }),
                    ) => (
                        along(*normal)
                            && geom::unit(*normal)
                                .is_some_and(|n| geom::dot(geom::sub(o, *origin), n).abs() <= tol),
                        TopoName::Face(name.clone()),
                    ),
                    (
                        Kind::Axis,
                        FrameEntity::Face(
                            name,
                            SurfaceGeometry::Cylinder { origin, axis, .. }
                            | SurfaceGeometry::Cone { origin, axis, .. },
                        ),
                    ) => (on_axis(*origin, *axis), TopoName::Face(name.clone())),
                    (
                        Kind::Circle,
                        FrameEntity::Edge(name, CurveGeometry::Circle { center, normal, .. }),
                    ) => (
                        geom::distance(*center, o) <= tol && along(*normal),
                        TopoName::Edge(name.clone()),
                    ),
                    (
                        Kind::Point,
                        FrameEntity::Face(name, SurfaceGeometry::Sphere { center, .. }),
                    ) => (
                        geom::distance(*center, o) <= tol,
                        TopoName::Face(name.clone()),
                    ),
                    _ => continue,
                };
                if !fits {
                    continue;
                }
                let distance = point
                    .and_then(|p| self.distance_to(body, &name, p))
                    .unwrap_or(f64::INFINITY);
                let v = match &name {
                    TopoName::Face(f) => json!({"body": body.to_string(), "face": f.to_string()}),
                    TopoName::Edge(e) => json!({"body": body.to_string(), "edge": e.to_string()}),
                    TopoName::Vertex(_) => continue,
                };
                found.push((distance, v));
                mitcad_import_replay::tick();
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found.into_iter().map(|(_, v)| v).collect()
    }

    fn distance_to(&self, body: mitcad_model::BodyUid, name: &TopoName, p: Vec3) -> Option<f64> {
        let kernel = self.doc.kernel();
        let shape = mitcad_import_base::body_scope::shape(self.doc, body)?;
        let point = kernel
            .datum_shape(&Datum::Point(DatumPoint { point: p }), 0.0)
            .ok()?;
        let a = mitcad_model::analysis::Selection {
            shape,
            name: Some(name),
        };
        let b = mitcad_model::analysis::Selection {
            shape: &point,
            name: None,
        };
        kernel.measure_between(&a, &b).ok().map(|s| s.distance)
    }

    fn tangent_item(&mut self, at: usize, index: i64, item: &TimelineItem) {
        self.report.relationships.tangents += 1;
        if let Err(why) = self.tangent_set(at, index, item) {
            self.report.relationships.skipped(&why_short(&why));
            self.note(at, Outcome::Skipped, why);
        }
    }

    fn tangent_set(&mut self, at: usize, index: i64, item: &TimelineItem) -> Result<(), String> {
        let d = detail(item);
        let (component, one) =
            self.occurrence_path(item, &d["occurrenceOne"], "side one's occurrence")?;
        let (component_two, two) =
            self.occurrence_path(item, &d["occurrenceTwo"], "side two's occurrence")?;
        if component != component_two {
            return Err("its sides start in different components".to_owned());
        }
        if one == two {
            return Err(same_sides(&one));
        }
        let mut refs = Vec::new();
        let mut surfaces = Vec::new();
        for (label, path, key) in [("one", &one, "pointOne"), ("two", &two, "pointTwo")] {
            let point = vec3(&d[key])
                .map(mm3)
                .ok_or("its points were not decoded")?;
            let end = self.path_end(component, path);
            if self.components.is_inserted(end) && !self.components.is_filled(end) {
                return Err(format!(
                    "side {label} is on a component of another document (no face of it here)"
                ));
            }
            let (face, kind, surface) = self.face_at(end, point).ok_or_else(|| {
                format!(
                    "side {label}'s face at the file's point is not planar, cylindrical or \
                     spherical (MitCad's tangent takes those)"
                )
            })?;
            let mut v = json!({"geometry": face});
            if !path.is_empty() {
                v["occurrence"] = json!(path_text(path));
            }
            refs.push((v, kind));
            surfaces.push((surface, path.clone()));
        }
        // The faces touch where the file places the occurrences right after
        // the item and at its end (mitcad#4233, see `add_held`).
        let touching = |end: bool| {
            let placed: Vec<SurfaceGeometry> = surfaces
                .iter()
                .map(|(s, path)| {
                    let world = if end {
                        end_world(self, path)
                    } else {
                        self.path_world(path, index, true)
                    };
                    placed(s, &world)
                })
                .collect();
            surface_gap(&placed[0], &placed[1]).is_some_and(|g| g <= held())
        };
        let at_file = touching(false) && touching(true);
        let mut last = String::new();
        // Where the replay has the occurrences, then with them where the
        // file has them at the item (mitcad#4040), taken back when neither
        // flip holds there either.
        for at_item in [false, true] {
            let depth = self.doc.undo_depth();
            if at_item && !self.start_where_the_file_has(index, &[one.clone(), two.clone()]) {
                break;
            }
            for flip in [false, true] {
                let mut row = json!({"type": "tangent", "a": refs[1].0, "b": refs[0].0});
                if flip {
                    row["flip"] = json!(true);
                }
                let def = json!({"type": "constraint_set", "rows": [row]});
                // (The faces' gap is measured outside: the flipped row,
                // touching inside, is not held so.)
                match self.add_held(&def, item.name(), component, index, at_file && !flip) {
                    Ok(uid) => {
                        // The faces are found at the file's points and the
                        // flip is the one that holds where the file places
                        // the occurrences.
                        let candidate = Candidate::new(def)
                            .with_note(format!("a {} touching a {}", refs[1].1, refs[0].1))
                            .with_provenance(InputProvenance::Inferred);
                        self.accepted(at, index, &[uid], &candidate, None);
                        let r = &mut self.report.relationships;
                        r.sets += 1;
                        return Ok(());
                    }
                    Err(why) => last = why,
                }
            }
            self.undo_to(depth);
        }
        // Where the faces are: the angle between their z axes and how far
        // the second's origin is from the first's plane (or axis point).
        // How far apart the faces are where the file places the
        // occurrences right after the item and at the end.
        let gap = |after: bool| {
            let placed: Vec<SurfaceGeometry> = surfaces
                .iter()
                .map(|(s, path)| placed(s, &self.path_world(path, index, after)))
                .collect();
            surface_gap(&placed[0], &placed[1])
        };
        let mm_or_not =
            |g: Option<f64>| g.map_or("not parallel".to_owned(), |g| format!("{g:.6} mm"));
        Err(format!(
            "a tangent of a {} and a {}: {last} (the faces' gap {} where the file places the \
             occurrences after the item, {} at the end)",
            refs[1].1,
            refs[0].1,
            mm_or_not(gap(true)),
            mm_or_not(gap(false))
        ))
    }

    fn face_at(
        &self,
        component: ComponentUid,
        point: Vec3,
    ) -> Option<(Value, &'static str, SurfaceGeometry)> {
        let tol = LINEAR * (1.0 + point.iter().fold(0.0_f64, |m, v| m.max(v.abs())));
        for body in self.doc.component_bodies(component) {
            for entity in self.body_frame_entities(body).iter() {
                let FrameEntity::Face(name, surface) = entity else {
                    continue;
                };
                let (on, kind) = match *surface {
                    SurfaceGeometry::Plane { origin, normal } => (
                        geom::unit(normal)
                            .is_some_and(|n| geom::dot(geom::sub(point, origin), n).abs() <= tol),
                        "plane",
                    ),
                    SurfaceGeometry::Cylinder {
                        origin,
                        axis,
                        radius,
                    } => (
                        geom::unit(axis).is_some_and(|a| {
                            (geom::norm(geom::cross(geom::sub(point, origin), a)) - radius).abs()
                                <= tol
                        }),
                        "cylinder",
                    ),
                    SurfaceGeometry::Sphere { center, radius } => (
                        (geom::distance(point, center) - radius).abs() <= tol,
                        "sphere",
                    ),
                    _ => continue,
                };
                let topo = TopoName::Face(name.clone());
                if on
                    && self
                        .distance_to(body, &topo, point)
                        .is_some_and(|d| d <= tol)
                {
                    return Some((
                        json!({"body": body.to_string(), "face": name.to_string()}),
                        kind,
                        surface.clone(),
                    ));
                }
            }
        }
        None
    }

    fn moved_inside(&self, path: &[OccurrenceUid], index: i64) -> Vec<OccurrenceUid> {
        let moved = path.iter().position(|o| {
            self.captures.next_in_copy(*o, index).is_some_and(|next| {
                self.doc
                    .placement(*o)
                    .is_none_or(|p| !same_place(&p, &next))
            })
        });
        match moved {
            Some(k) if k > 0 => path[..k].to_vec(),
            _ => Vec::new(),
        }
    }
}

/// A plane, cylinder or sphere moved by `t`.
fn placed(s: &SurfaceGeometry, t: &Transform) -> SurfaceGeometry {
    match *s {
        SurfaceGeometry::Plane { origin, normal } => SurfaceGeometry::Plane {
            origin: t.apply_point(origin),
            normal: t.apply_vector(normal),
        },
        SurfaceGeometry::Cylinder {
            origin,
            axis,
            radius,
        } => SurfaceGeometry::Cylinder {
            origin: t.apply_point(origin),
            axis: t.apply_vector(axis),
            radius,
        },
        SurfaceGeometry::Sphere { center, radius } => SurfaceGeometry::Sphere {
            center: t.apply_point(center),
            radius,
        },
        ref other => other.clone(),
    }
}

/// Where the file places a path's end at the end of its timeline
/// (mitcad#4233): each occurrence at its last captured placement, else at
/// its own placement.
fn end_world<K: ImportKernel>(importer: &Importer<'_, K>, path: &[OccurrenceUid]) -> Transform {
    let a = importer.doc.assembly();
    path.iter().fold(Transform::IDENTITY, |t, o| {
        let own = a
            .occurrence(*o)
            .map_or(Transform::IDENTITY, |x| x.transform);
        t.after(&importer.captures.final_placement(*o, own))
    })
}

/// How far two planes, cylinders or spheres are from touching (outside;
/// 0 when they touch), mm; None where planes and axes are not parallel
/// or perpendicular as touching needs.
fn surface_gap(a: &SurfaceGeometry, b: &SurfaceGeometry) -> Option<f64> {
    use SurfaceGeometry as S;
    let unit = |v: Vec3| geom::unit(v);
    // A point's distance from a line.
    let off_axis =
        |p: Vec3, o: Vec3, d: Vec3| unit(d).map(|d| geom::norm(geom::cross(geom::sub(p, o), d)));
    let parallel = |x: Vec3, y: Vec3| {
        unit(x)
            .zip(unit(y))
            .is_some_and(|(x, y)| geom::norm(geom::cross(x, y)) <= TURNED)
    };
    let gap = match (a, b) {
        (
            S::Plane { origin, normal },
            S::Plane {
                origin: o2,
                normal: n2,
            },
        ) => {
            if !parallel(*normal, *n2) {
                return None;
            }
            geom::dot(geom::sub(*o2, *origin), unit(*normal)?).abs()
        }
        (
            S::Plane { origin, normal },
            S::Cylinder {
                origin: c,
                axis,
                radius,
            },
        )
        | (
            S::Cylinder {
                origin: c,
                axis,
                radius,
            },
            S::Plane { origin, normal },
        ) => {
            let n = unit(*normal)?;
            if geom::dot(n, unit(*axis)?).abs() > TURNED {
                return None;
            }
            geom::dot(geom::sub(*c, *origin), n).abs() - radius
        }
        (S::Plane { origin, normal }, S::Sphere { center, radius })
        | (S::Sphere { center, radius }, S::Plane { origin, normal }) => {
            geom::dot(geom::sub(*center, *origin), unit(*normal)?).abs() - radius
        }
        (
            S::Cylinder {
                origin,
                axis,
                radius,
            },
            S::Cylinder {
                origin: o2,
                axis: a2,
                radius: r2,
            },
        ) => {
            if !parallel(*axis, *a2) {
                return None;
            }
            off_axis(*o2, *origin, *axis)? - radius - r2
        }
        (
            S::Cylinder {
                origin,
                axis,
                radius,
            },
            S::Sphere { center, radius: r2 },
        )
        | (
            S::Sphere { center, radius: r2 },
            S::Cylinder {
                origin,
                axis,
                radius,
            },
        ) => off_axis(*center, *origin, *axis)? - radius - r2,
        (
            S::Sphere { center, radius },
            S::Sphere {
                center: c2,
                radius: r2,
            },
        ) => geom::distance(*center, *c2) - radius - r2,
        _ => return None,
    };
    Some(gap)
}

/// A reason without its numbers, for the report's counts.
fn why_short(why: &str) -> String {
    let head = why.split(':').next().unwrap_or(why).trim();
    // Without object ids (`(object 226)`) and the side's number.
    let mut out = String::new();
    let mut rest = head;
    while let Some(i) = rest.find(" (object ") {
        out.push_str(&rest[..i]);
        rest = rest[i..].find(')').map_or("", |j| &rest[i + j + 1..]);
    }
    out.push_str(rest);
    out.replace("side one's", "a side's")
        .replace("side two's", "a side's")
        .replace("side one ", "a side ")
        .replace("side two ", "a side ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A row with what keeps it from being read.
    fn row(unread: &[&str]) -> Row {
        Row {
            def: json!({"type": "align"}),
            fixed: 0,
            inserted: 0,
            at_end: true,
            flex: Vec::new(),
            unread: unread.iter().map(|w| (*w).to_owned()).collect(),
        }
    }

    /// The provenance rule of a relationship's set (mitcad#4985): read
    /// where every row of the item came in on the file's own faces and
    /// edges, with the flips and senses the file's placements settle, and
    /// no occurrence was made flexible for it; else inferred with why, each
    /// reason under its row's number.
    #[test]
    fn a_set_is_read_where_its_rows_are_the_files_own() {
        // Two rows, both on the file's own references (the reported
        // relationships: two circle edges, two cylinders' axes).
        let rows = [(0, row(&[])), (1, row(&[]))];
        let kept: Vec<&(usize, Row)> = rows.iter().collect();
        assert_eq!(
            set_provenance(2, &kept, false),
            (InputProvenance::Read, Vec::new())
        );
        // A side found by its frame alone: inferred, with what the file
        // lacks, under the row's number.
        let lacking = "side one's circle found by its frame: the file's edge is not found in the \
                       history the file keeps";
        let rows = [(0, row(&[])), (1, row(&[lacking]))];
        let kept: Vec<&(usize, Row)> = rows.iter().collect();
        assert_eq!(
            set_provenance(2, &kept, false),
            (InputProvenance::Inferred, vec![format!("row 2: {lacking}")])
        );
        // An offset that holds in either sense: a choice, inferred.
        let open = "its offset holds in either sense where the file places the occurrences";
        let rows = [(0, row(&[open]))];
        let kept: Vec<&(usize, Row)> = rows.iter().collect();
        assert_eq!(set_provenance(1, &kept, false).0, InputProvenance::Inferred);
        // A row of the item left out, or an occurrence made flexible for
        // the set: inferred, though the rows that came in are the file's.
        let rows = [(0, row(&[]))];
        let kept: Vec<&(usize, Row)> = rows.iter().collect();
        assert_eq!(
            set_provenance(2, &kept, false),
            (
                InputProvenance::Inferred,
                vec!["1 of its 2 rows left out".to_owned()]
            )
        );
        let (provenance, why) = set_provenance(1, &kept, true);
        assert_eq!(provenance, InputProvenance::Inferred);
        assert_eq!(why.len(), 1, "{why:?}");
        assert!(why[0].contains("made flexible"), "{why:?}");
    }

    /// A side whose names fit several faces (mitcad#5238): the one face of
    /// them that gives the row's frame is the side's; none of them, or
    /// several, leave the side to its frame alone. A side the names fit
    /// one face of is that face where it gives the frame, as before.
    #[test]
    fn of_the_faces_a_sides_names_fit_the_one_giving_the_frame_is_taken() {
        let face = |b: u32, f: &str| json!({"body": format!("b{b}"), "face": f});
        let named = [face(1, "F3"), face(1, "F9")];
        // The frame's faces, the nearest to the file's point first.
        let giving = [face(1, "F2"), face(1, "F9")];
        assert_eq!(one_giving_frame(&named, &giving), Ok(Some(face(1, "F9"))));
        assert_eq!(one_giving_frame(&named, &[face(1, "F2")]), Ok(None));
        assert_eq!(
            one_giving_frame(&named, &[face(1, "F9"), face(1, "F3")]),
            Err(2)
        );
        assert_eq!(
            one_giving_frame(&[face(2, "F1")], &[face(2, "F1")]),
            Ok(Some(face(2, "F1")))
        );
        assert_eq!(one_giving_frame(&[], &giving), Ok(None));
    }

    /// Which document a side's face is looked up in (mitcad#5238): the
    /// decoder gives every reference a document GUID, so a side is on a
    /// component of another document only where its GUID is one of the
    /// documents the design places components of (their `document_guid`
    /// or a GUID before their URN, in any case); the design's own face
    /// keeps the reason of the design's histories. A face of another
    /// document says whether that document's file was here to look into.
    #[test]
    fn a_side_is_on_another_document_only_by_its_documents_guid() {
        let documents: Vec<mitcad_dump::ExternalDocument> = serde_json::from_value(json!([
            {"key": "00000000000000a1", "urn": "urn:a?version=2", "version": 2,
             "guids": ["11111111-1111-1111-1111-111111111111",
                       "22222222-2222-2222-2222-222222222222"],
             "document_guid": "33333333-3333-3333-3333-333333333333"}
        ]))
        .expect("external documents");
        assert!(of_other_document(
            &documents,
            "33333333-3333-3333-3333-333333333333"
        ));
        assert!(of_other_document(
            &documents,
            "22222222-2222-2222-2222-222222222222"
        ));
        assert!(!of_other_document(
            &documents,
            "33333333-3333-3333-3333-33333333333a"
        ));
        assert!(of_other_document(
            &documents,
            "11111111-1111-1111-1111-111111111111"
                .to_uppercase()
                .as_str()
        ));
        // The design's own face: a GUID of none of them.
        assert!(!of_other_document(
            &documents,
            "44444444-4444-4444-4444-444444444444"
        ));
        assert!(!of_other_document(
            &[],
            "33333333-3333-3333-3333-333333333333"
        ));
        assert_eq!(
            unplaced("face", None),
            "the file's face is not found in the history the file keeps"
        );
        assert!(unplaced("face", Some(true)).contains("not found in that document's history"));
        assert!(unplaced("edge", Some(false)).contains("which is in the document's own file"));
        for other in [None, Some(true), Some(false)] {
            assert!(unplaced("edge", other).starts_with("the file's edge "));
        }
    }
}
