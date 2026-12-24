// SPDX-License-Identifier: MIT
//! The profile regions an extrusion or revolution selected, from the loops
//! the stream decoder reads (`_f3d_profile_loops` of its detail, mitcad#96;
//! the grammar in `mitcad_f3d_design`'s `build/profiles.rs`).
//!
//! [`mapped_regions`] maps them onto Mitcad's regions of the sketch, so
//! that the import tries those regions first and the history's guesses
//! after them (*What the history settles* in `docs/f3d-history.md`). It is a function
//! of its own so that a better mapping can replace it.
//!
//! The rule *(found on the learning dump of the private corpora: it gives
//! the regions the history accepted for 1473 of 1552 extrusions, most of
//! the others sets the history cannot tell from them)*: a listed profile
//! is a face, its outer loops less its hole loops; a region is selected
//! when its inside point lies inside a profile by the even-odd rule
//! against the listed curve pieces, and not inside a whole closed curve a
//! hole loop lists (a hole inside another hole adds no material;
//! mitcad#5073). A record names piece `piece` of
//! `pieces` of a curve cut at its crossings with the other curves of the
//! same loop, numbered along the curve's parameter (a line from its start,
//! an arc from its start angle, a circle from its x axis counter-clockwise,
//! the piece holding that point first). The geometry is the file's (sketch
//! space, cm), so that the pieces are numbered as the file numbers them;
//! curves the sketch no longer has (a profile older than the sketch's last
//! edit) are left out.
//!
//! A curve cut into as many pieces as the file counts is numbered as the
//! file numbers it; where the cuts of the record's loop do not give the
//! file's count, the profile's other curves and then the sketch's are tried.
//! A hole whose records name no curve of the sketch any more is dropped.
//! Ellipses, elliptical arcs and splines ([`curves`]) take part like lines,
//! arcs and circles; where their cuts contradict the file's count the
//! rule gives way to the next one.
//!
//! An outer loop and a hole that both lost curves of the sketch and do not
//! close without them, each leaving one open chain (a band between curves
//! and their offset, whose offset the sketch later made of half the
//! curves, mitcad#4220), bound the band between the two chains: each
//! chain's last point is joined with a line to the other's first point
//! where they are each other's nearest, the chains walked their loops' ways
//! (an outer loop counter-clockwise, a hole clockwise, as the records'
//! `reversed` give it) and no join crossing a curve of the profile
//! ([`curves::joins`]).
//!
//! A profile made before a later edit of its sketch can number pieces as
//! the sketch was cut then (mitcad#4545: a line along another line of the
//! loop lengthened past it, so that the file counts two pieces of each
//! where the sketch now cuts one into three and the other not at all).
//! Its selection is still exact where every reading of the records that
//! disagree with the cuts (each piece of the curve, or none) that closes
//! the loops selects the same regions ([`readings`]); pieces lying on
//! each other count once.
//!
//! A loop whose records the cuts of a linked curve of the loop (a
//! projection of the model's edges, which a later change of the model
//! moves) make disagree with the file's counts, and that does not close
//! as the sketch is cut now, is read with those records numbered by the
//! loop's other curves where they give the file's count; where it then
//! closes without the linked curve's pieces, those are left out and the
//! selection stays exact (mitcad#5150: a projected circle that lay on a
//! circle of the sketch when the profile was made).
//!
//! A closed curve whose every piece a loop lists (pieces 1 to n of the n
//! the file counts) is that whole curve, however the sketch's curves cut it
//! now (mitcad#4920: a circle with 90 notches, its 103 pieces in the file
//! against 180 cuts). A piece that lies on another piece of its loop (a
//! projected arc on that circle, a short line drawn over a side) has no
//! ends of its own that the loop must close (`curves::uncovered`). A
//! line closing the gap of a curve the sketch no longer has that runs
//! along curves the sketch has now (the curve drawn again under a new id)
//! closes the loop with the sketch's own curves: the selection stays
//! exact.
//!
//! Where no reading above closes the loops of a profile that lost curves
//! (mitcad#4983), each loop is closed by its deleted curves drawn again: the
//! piece of a curve of the sketch the loop does not list, cut by the loop's
//! curves as the file numbers the deleted one, that runs between the gap's
//! ends (an arc drawn again closes with the arc, not a chord); every such
//! reading must agree. A
//! profile older than its sketch's last edit whose curves enclose no part of
//! any region of the sketch now selects nothing, where another profile of
//! the item selects regions.
//!
//! A profile with no record of a deleted curve whose readings above do not
//! close (mitcad#5027: lines shortened and joined by a new line, an arc
//! made smaller so that it cuts the loop in two) is read walking every piece
//! the way its record says (`reversed`): where pieces meet, one arrives and
//! the next leaves, and each gap (a piece arriving where none leaves) is
//! closed by a stretch of one curve of the sketch, along a curve the loop
//! names whose records the loop's cuts do not number as the file counts the
//! way they walk it (its record read as more than one stretch of it), or
//! along a curve the loop does not name, one for each record read as
//! nothing, never so that the loop walks the whole of a curve whose
//! records count it in more than one piece. Every such reading must agree.
//! A record that the loop's own cuts number as the file counts is that
//! piece there, or, where the record next to it on its curve is walked the
//! same way and its other end meets no such piece, that record's piece (the
//! two one stretch whose cut between them moved).
//! A loop whose pieces do not close,
//! where a record counts its curve in more than one piece and no cuts give
//! that count, is not complete.
//!
//! A loop that names a circle in pieces where nothing cuts it any more,
//! beside curves that meet the circle nowhere now (mitcad#5059: a circle
//! tangent to a pointed tip's lines, whose loop names the tip's rounding,
//! which a later change of the model moved off the circle), is the
//! circle alone: the curves apart from it are left out, and the selection
//! is inferred ([`curves::closed_apart`]).
//!
//! A linked arc whose records count it in pieces the loop's curves cut its
//! whole circle into, and not the arc (mitcad#6282: a projected hole's rim
//! that a later change of the model opened), is read as that circle; a
//! region of the sketch now that the arc's opening runs through is taken
//! with the loop's inside, and the selection is inferred
//! ([`opened_circles`]).
//!
//! Where a profile has curves the rule cannot use (a kind it does not follow,
//! or cuts the file contradicts) or selects nothing, its loops select the regions whose outer
//! loops share most of their curves (at least half of the two together),
//! the pieces of a profile split by curves inside it (its children) each
//! their own; a sketch of one region gives that one.

mod curves;

use std::collections::{BTreeSet, HashMap, HashSet};

use mitcad_dump::Geometry;
use serde_json::Value;

use curves::{
    Curve, along_curves, bridges, closes, gap, inside, joins, pieces, pieces_near_ends, spans,
    uncovered,
};

/// One record of a loop: the curve's sketch-local id (where the sketch
/// has it) and its ids in the file, and which piece.
#[derive(Debug, Clone, PartialEq)]
struct Piece {
    id: Option<String>,
    key: (u64, u64),
    piece: usize,
    /// How many pieces the file says the curve is cut into.
    pieces: usize,
    /// Whether the loop runs against the curve's direction (an outer
    /// loop runs counter-clockwise, a hole clockwise).
    reversed: bool,
}

#[derive(Debug, Clone, PartialEq)]
struct Loop {
    outer: bool,
    pieces: Vec<Piece>,
}

#[derive(Debug, Clone, PartialEq)]
struct Profile {
    loops: Vec<Loop>,
    children: Vec<Vec<Loop>>,
}

fn loops_of(v: &Value) -> Option<Vec<Loop>> {
    v.as_array()?
        .iter()
        .map(|l| {
            let pieces = l["curves"]
                .as_array()?
                .iter()
                .map(|c| {
                    Some(Piece {
                        id: c["id"].as_str().map(str::to_owned),
                        key: (c["primary"].as_u64()?, c["secondary"].as_u64()?),
                        piece: c["piece"].as_u64()? as usize,
                        pieces: c["pieces"].as_u64()? as usize,
                        reversed: c["reversed"].as_bool().unwrap_or(false),
                    })
                })
                .collect::<Option<Vec<_>>>()?;
            Some(Loop {
                outer: l["outer"].as_bool()?,
                pieces,
            })
        })
        .collect()
}

fn profiles_of(v: &Value) -> Option<Vec<Profile>> {
    v.as_array()?
        .iter()
        .map(|p| {
            Some(Profile {
                loops: loops_of(&p["loops"])?,
                children: p["children"]
                    .as_array()?
                    .iter()
                    .map(loops_of)
                    .collect::<Option<Vec<_>>>()?,
            })
        })
        .collect()
}

/// How many curves the decoded loops (`_f3d_profile_loops`) name when
/// none of their records names a curve the sketch has (the profile is
/// older than the sketch's last edit, which removed its curves): what the
/// note of an item that does not give its state says (mitcad#379). None
/// when a record names a curve of the sketch or the loops do not read.
pub(crate) fn gone_curves(loops: &Value) -> Option<usize> {
    let profiles = profiles_of(loops)?;
    let records = || {
        profiles
            .iter()
            .flat_map(|p| p.loops.iter().chain(p.children.iter().flatten()))
            .flat_map(|l| l.pieces.iter())
    };
    if records().next().is_none() || records().any(|r| r.id.is_some()) {
        return None;
    }
    let keys: BTreeSet<(u64, u64)> = records().map(|r| r.key).collect();
    Some(keys.len())
}

/// How many of the curves the decoded loops (`_f3d_profile_loops`) name
/// the sketch no longer has (records that name no curve of the sketch), and
/// how many curves they name in all, each curve once by its ids in the
/// file: `(gone, all)` (mitcad#4649). None when every curve they name is in
/// the sketch or the loops do not read.
pub(crate) fn stale_curves(loops: &Value) -> Option<(usize, usize)> {
    let profiles = profiles_of(loops)?;
    let mut all = BTreeSet::new();
    let mut gone = BTreeSet::new();
    for r in profiles
        .iter()
        .flat_map(|p| p.loops.iter().chain(p.children.iter().flatten()))
        .flat_map(|l| l.pieces.iter())
    {
        all.insert(r.key);
        if r.id.is_none() {
            gone.insert(r.key);
        }
    }
    (!gone.is_empty()).then_some((gone.len(), all.len()))
}

/// Whether a decoded loop (`_f3d_profile_loops`) of the sketch's `curves`
/// no longer closes though every curve it names is still in the sketch
/// (mitcad#5112): the sketch, or the model its projected curves follow,
/// changed after the item was made. A revolution's loop of an arc and its
/// chord, both projected edges of the face the sketch is on, lost the
/// chord's middle when a later cut notched that face. The gap is wider than
/// the import's geometric tolerance (a narrower one is the curves' own
/// noise). `construction` and `linked` are [`mapped_with`]'s.
pub(crate) fn opened(
    loops: &Value,
    curves: &HashMap<String, Geometry>,
    construction: &HashSet<String>,
    linked: &HashSet<String>,
) -> bool {
    profiles_of(loops).is_some_and(|profiles| {
        profiles.iter().any(|p| {
            by_geometry(p, curves, construction, linked, &[]).is_some_and(|read| read.opened)
        })
    })
}

/// A region of Mitcad's sketch as [`mapped_regions`] sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct RegionView {
    /// A point inside it (sketch mm).
    pub inside: Option<[f64; 2]>,
    /// The file's ids of the curves of its outer loop; None when one is
    /// Mitcad's own.
    pub outer: Option<Vec<String>>,
    /// Its boundary sampled (sketch mm): the outer loop, then its holes;
    /// empty where it is not known.
    pub rings: Vec<Vec<[f64; 2]>>,
}

/// The regions (indices into `regions`) the decoded loops `loops`
/// (`_f3d_profile_loops`) select, by the module's rule; `curves` gives the
/// file's geometry of the sketch's curves by their ids. None when the loops
/// do not read or select nothing.
#[cfg(test)]
pub(crate) fn mapped_regions(
    loops: &Value,
    curves: &HashMap<String, Geometry>,
    regions: &[RegionView],
) -> Option<Vec<usize>> {
    mapped(loops, curves, regions).map(|(regions, _)| regions)
}

/// [`mapped_with`] without construction curves (for the tests).
#[cfg(test)]
pub(crate) fn mapped(
    loops: &Value,
    curves: &HashMap<String, Geometry>,
    regions: &[RegionView],
) -> Option<(Vec<usize>, bool)> {
    mapped_linked(loops, curves, &HashSet::new(), regions)
}

/// [`mapped`] with the sketch's linked curves `linked` (for the tests).
#[cfg(test)]
pub(crate) fn mapped_linked(
    loops: &Value,
    curves: &HashMap<String, Geometry>,
    linked: &HashSet<String>,
    regions: &[RegionView],
) -> Option<(Vec<usize>, bool)> {
    mapped_with(loops, curves, &HashSet::new(), linked, regions)
        .map(|(found, exact, _)| (found, exact))
}

/// Whether [`mapped`]'s selection is *inferred* (the third value of
/// [`mapped_with`]), for the tests.
#[cfg(test)]
pub(crate) fn mapped_inferred(
    loops: &Value,
    curves: &HashMap<String, Geometry>,
    regions: &[RegionView],
) -> Option<bool> {
    mapped_with(loops, curves, &HashSet::new(), &HashSet::new(), regions)
        .map(|(_, _, inferred)| inferred)
}

/// The selected regions and whether the selection is *exact* (mitcad#186):
/// every profile's regions came from the even-odd rule alone, with every
/// curve piece the profile lists found in the file's sketch and numbered
/// (no listed curve missing, no piece beyond the curve's cuts, no
/// by-curve-overlap fallback); only an exact selection counts as read.
/// `construction` holds the ids of the sketch's construction curves, which cut
/// no profile. The third value: the selection is *inferred* (not exact, but
/// no unknown either; mitcad#4267): a loop whose records of curves the
/// sketch no longer has left it open was closed with lines where those
/// curves were, and its regions were taken by the even-odd rule. `linked`
/// holds the ids of the sketch's linked curves (projections of the model's
/// edges, which a later change of the model moves; mitcad#5150).
pub(crate) fn mapped_with(
    loops: &Value,
    curves: &HashMap<String, Geometry>,
    construction: &HashSet<String>,
    linked: &HashSet<String>,
    regions: &[RegionView],
) -> Option<(Vec<usize>, bool, bool)> {
    let profiles = profiles_of(loops)?;
    let mut out = BTreeSet::new();
    let mut exact = true;
    // Every profile not complete was closed where its deleted curves were.
    let mut inferred = true;
    // Profiles that select nothing (see `encloses_no_region` below).
    let mut empty: Vec<&Profile> = Vec::new();
    // A profile no record of which names a curve of the sketch (mitcad#4125:
    // one record of a closed curve deleted from the sketch after the
    // extrusion was made, beside a profile of curves that are there) selects
    // nothing in the sketch as it is: the profile is lost, as a hole whose
    // curves are all gone is (`by_geometry`), and the item is what its other
    // profiles select. Where every profile is so, none is left out
    // ([`gone_curves`], mitcad#379).
    let lost = |p: &Profile| {
        let mut records = p
            .loops
            .iter()
            .chain(p.children.iter().flatten())
            .flat_map(|l| l.pieces.iter())
            .peekable();
        records.peek().is_some() && records.all(|r| r.id.is_none())
    };
    let all_lost = profiles.iter().all(lost);
    for p in &profiles {
        if !all_lost && lost(p) {
            if crate::tracing() {
                eprintln!(
                    "import: a profile of {} records names no curve of the sketch: lost, left out",
                    p.loops.iter().map(|l| l.pieces.len()).sum::<usize>()
                );
            }
            continue;
        }
        let geometric = by_geometry(p, curves, construction, linked, regions);
        let found_nothing = matches!(&geometric, Some(read) if read.regions.is_empty());
        let geometric = geometric.filter(|read| !read.regions.is_empty());
        // A linked arc that was a whole circle when the profile was made
        // (mitcad#6282): inferred, before the readings below, which would
        // take the arc's own pieces for the circle's. Also where the loops
        // close as they are, by pieces of the arc that no cuts number as
        // the file does.
        let complete = geometric.as_ref().is_some_and(|read| read.complete);
        if let Some(found) = opened_circles(p, curves, construction, linked, regions, complete) {
            exact = false;
            out.extend(found);
            continue;
        }
        // Records numbered as the sketch was cut before a later edit: exact
        // where every reading of them that closes the loops selects the
        // same regions (mitcad#4545; a piece sticking out of the loop can
        // leave the rule above selecting nothing).
        let read = (!geometric.as_ref().is_some_and(|read| read.complete))
            .then(|| readings(p, curves, construction, regions))
            .flatten();
        if let Some(read) = read {
            out.extend(read);
            continue;
        }
        match geometric {
            Some(read) => {
                exact &= read.complete;
                inferred &= read.complete || read.inferred;
                out.extend(read.regions);
            }
            None => {
                // A profile older than its sketch's last edit whose loops
                // enclose no part of any region of the sketch now (mitcad#4983:
                // a second rectangle of an extrusion, whose two sides were
                // deleted after it was made, where the sketch has no region
                // any more) selects nothing; its curves bound no region, so
                // the curve-overlap rule below has nothing to go by.
                if found_nothing && encloses_no_region(p, curves, regions) {
                    if crate::tracing() {
                        eprintln!(
                            "import: profile of curves the sketch no longer has encloses no \
                             region of the sketch now: it selects nothing"
                        );
                    }
                    empty.push(p);
                    continue;
                }
                exact = false;
                inferred = false;
                out.extend(by_curves(p, regions));
            }
        }
    }
    // An extrusion has at least one profile that selects something: where
    // no other profile did, those that selected nothing go by their curves.
    if out.is_empty() && !empty.is_empty() {
        exact = false;
        inferred = false;
        for p in empty {
            out.extend(by_curves(p, regions));
        }
    }
    // A sketch with one region has one choice: whatever the profile's
    // records say (a profile older than the sketch's last edit lists curves
    // the sketch has since replaced), the selection is that region.
    let exact = exact || (regions.len() == 1 && !out.is_empty());
    let inferred = inferred && !exact;
    (!out.is_empty()).then(|| (out.into_iter().collect(), exact, inferred))
}

/// What [`by_geometry`] reads of a profile.
struct ByGeometry {
    /// The regions (indices) inside its loops.
    regions: Vec<usize>,
    /// Every record of its loops took part (found in the sketch, its piece
    /// numbered).
    complete: bool,
    /// The loops that are not complete are each closed with lines where
    /// their records of curves the sketch no longer has were (mitcad#4267).
    inferred: bool,
    /// A loop whose every record took part does not close ([`opened`]).
    opened: bool,
}

/// The regions inside a profile's loops and how they were read; None when a
/// curve it lists that the sketch has is no line, arc or circle.
fn by_geometry(
    p: &Profile,
    curves: &HashMap<String, Geometry>,
    construction: &HashSet<String>,
    linked: &HashSet<String>,
    regions: &[RegionView],
) -> Option<ByGeometry> {
    // The curves of the whole profile, and of the whole sketch, for the
    // records whose curve the other curves of their loop do not cut into
    // as many pieces as the file counts (built when one needs them).
    let mut profile_cutters: Option<Vec<(String, Curve)>> = None;
    let mut sketch_cutters: Option<Vec<(String, Curve)>> = None;
    let mut listed = Vec::new();
    // The whole closed curves the profile's holes list (mitcad#5073): a
    // profile is its outer loops less its holes, so a region inside one is
    // not in the profile, also where the even-odd rule over all the pieces
    // counts it in. Holes apart from one another give the rule's result;
    // where one lies inside another, the rule took the inner one's inside
    // for material again (a cut's profile of a ring between two circles
    // whose hole loop lists the ring's inner circle and a smaller circle
    // inside it selected the smaller circle's disc too, and its cut took
    // 1249 mm3 where the file's took 450 mm3).
    let mut hole_rings: Vec<(Curve, f64, f64)> = Vec::new();
    let mut complete = true;
    // Loops not complete that were closed with lines in place of the
    // curves the sketch no longer has, and loops not complete otherwise.
    let mut inferred = false;
    let mut unknown = false;
    // Whether a loop of curves that are all there does not close ([`opened`]).
    let mut opened = false;
    // The loops that lost curves and do not close without them: the
    // points each of their listed pieces is walked from and to (see
    // `joins` below), and the range of `listed` that holds their pieces.
    let mut open: Vec<Vec<(curves::P, curves::P)>> = Vec::new();
    let mut open_at: Vec<(usize, usize)> = Vec::new();
    for l in &p.loops {
        // A hole whose curves are all gone from the sketch is no hole any
        // more: the profile is what its other loops enclose now (the
        // sketch was edited after the profile; the material inside it is
        // selected with the rest).
        if !l.outer && !l.pieces.is_empty() && l.pieces.iter().all(|r| r.id.is_none()) {
            if crate::tracing() {
                eprintln!(
                    "import: profile hole of {} records names no curve of the sketch: dropped",
                    l.pieces.len()
                );
            }
            continue;
        }
        // (Whether this loop's records all took part; the profile's below.)
        let before = complete;
        complete = true;
        if crate::tracing() {
            let records: Vec<String> = l
                .pieces
                .iter()
                .map(|r| {
                    // (`<-`: the loop runs against the curve, mitcad#5027.)
                    format!(
                        "{} {}/{}{}",
                        r.id.as_deref().unwrap_or("?"),
                        r.piece,
                        r.pieces,
                        if r.reversed { " <-" } else { "" }
                    )
                })
                .collect();
            eprintln!(
                "import: profile loop ({}): {}",
                if l.outer { "outer" } else { "hole" },
                records.join(", ")
            );
        }
        let mut known: Vec<(&Piece, Curve)> = Vec::new();
        // Records of curves the sketch no longer has (the profile is older
        // than the sketch's last edit); see `closes` below.
        let mut ghosts = false;
        let from = listed.len();
        for r in &l.pieces {
            let Some(id) = &r.id else {
                if crate::tracing() {
                    eprintln!(
                        "import: profile record {:?} has no curve id in the sketch",
                        r.key
                    );
                }
                ghosts = true;
                if crate::tracing() {
                    eprintln!("import:   a profile loop piece without a curve id");
                }
                continue;
            };
            let Some(g) = curves.get(id) else {
                if crate::tracing() {
                    eprintln!(
                        "import: profile record {:?} names curve {id}, not in the file's sketch",
                        r.key
                    );
                }
                ghosts = true;
                if crate::tracing() {
                    eprintln!(
                        "import:   a profile loop names curve {id}, which the sketch does not have"
                    );
                }
                continue;
            };
            let Some(curve) = Curve::of(g) else {
                if crate::tracing() {
                    eprintln!(
                        "import: profile curve {id} is a {:?}, not a line, arc or circle",
                        g.geometry_type
                    );
                }
                return None;
            };
            known.push((r, curve));
        }
        // Records naming a piece beyond their curve's cuts (see below).
        let mut beyond = Vec::new();
        // Where the loop walks each listed piece from and to.
        let mut walk: Vec<(curves::P, curves::P)> = Vec::new();
        // Whether a record's curve is cut into another number of pieces
        // than the file counts, and no set of cutting curves gives the
        // file's count: the loop's pieces then are no chain end to end, and
        // their loose ends are no gap (see the lines closing gaps below).
        let mut uncut = false;
        // Whether such a record counts more than one piece (see the loop's
        // completeness below, mitcad#5027).
        let mut miscounted = false;
        // Curves the loop lists every piece of (see `whole_curves`), each
        // taken once as the whole curve.
        let whole = whole_curves(&l.pieces);
        let mut whole_taken: HashSet<&str> = HashSet::new();
        // A hole's whole closed curves, each a ring of the hole on its own
        // (see `hole_rings`).
        if !l.outer {
            for (r, c) in &known {
                if c.is_closed()
                    && r.id
                        .as_deref()
                        .is_some_and(|id| r.pieces == 1 || whole.contains(id))
                    && !hole_rings.iter().any(|(h, _, _)| h == c)
                {
                    hole_rings.push((c.clone(), 0.0, 1.0));
                }
            }
        }
        // Whether a record names a closed curve (a circle) that the file
        // counts in pieces and that nothing cuts now: neither the loop's
        // curves nor any other set (mitcad#5059, see below).
        let mut stale_whole = false;
        // The loop read with the records whose cuts disagree with the file's
        // count numbered by the loop's curves less the linked curves that
        // cut them (mitcad#5150, see below): each entry's curve id, piece
        // and walk; whether every record has its piece so; whether a record
        // is numbered so; whether a record still disagrees; and the linked
        // curves left out of the cuts.
        type AltEntry<'a> = (Option<&'a str>, (Curve, f64, f64), (curves::P, curves::P));
        let mut alt: Vec<AltEntry> = Vec::new();
        let mut alt_ok = true;
        let mut rescued_any = false;
        let mut alt_uncut = false;
        let mut moved: HashSet<&str> = HashSet::new();
        for (r, c) in &known {
            if let Some(id) = r.id.as_deref()
                && whole.contains(id)
                && c.is_closed()
            {
                if whole_taken.insert(id) {
                    if crate::tracing() {
                        eprintln!(
                            "import: profile loop lists every piece of curve {id} ({}): the whole \
                             curve",
                            r.pieces
                        );
                    }
                    let (a, b) = (c.point(0.0), c.point(1.0));
                    let way = if r.reversed { (b, a) } else { (a, b) };
                    walk.push(way);
                    listed.push((c.clone(), 0.0, 1.0));
                    alt.push((Some(id), (c.clone(), 0.0, 1.0), way));
                }
                continue;
            }
            let others: Vec<&Curve> = known
                .iter()
                .filter(|(o, _)| o.id != r.id)
                .map(|(_, c)| c)
                .collect();
            let mut all = pieces(c, &others);
            // The record's pieces by the loop's curves less the linked
            // curves that cut it, where those give the file's count.
            let mut rescued: Option<Vec<(f64, f64)>> = None;
            if all.len() != r.pieces {
                let mut matched = "no cuts";
                let own = r.id.as_deref();
                let by_profile = profile_cutters.get_or_insert_with(|| {
                    let mut seen = HashSet::new();
                    p.loops
                        .iter()
                        .chain(p.children.iter().flatten())
                        .flat_map(|l| l.pieces.iter())
                        .filter_map(|r| r.id.as_deref())
                        .filter(|id| seen.insert(*id))
                        .filter_map(|id| Some((id.to_owned(), Curve::of(curves.get(id)?)?)))
                        .collect()
                });
                let set: Vec<&Curve> = by_profile
                    .iter()
                    .filter(|(id, _)| Some(id.as_str()) != own)
                    .map(|(_, c)| c)
                    .collect();
                let alt = pieces(c, &set);
                if alt.len() == r.pieces {
                    all = alt;
                    matched = "the profile's curves";
                } else {
                    let by_sketch = sketch_cutters.get_or_insert_with(|| {
                        curves
                            .iter()
                            .filter(|(id, _)| !construction.contains(*id))
                            .filter_map(|(id, g)| Some((id.clone(), Curve::of(g)?)))
                            .collect()
                    });
                    let set: Vec<&Curve> = by_sketch
                        .iter()
                        .filter(|(id, _)| Some(id.as_str()) != own)
                        .map(|(_, c)| c)
                        .collect();
                    let alt = pieces(c, &set);
                    if alt.len() == r.pieces {
                        all = alt;
                        matched = "the sketch's curves";
                    }
                }
                // Cuts closer to the curve's end than the curves' meeting
                // distance (mitcad#4035: a projected edge ending on a line
                // 0.1 µm from that line's end), where the file counts the
                // piece they make: the loop's curves, the profile's, then
                // the sketch's.
                if matched == "no cuts" {
                    let profile_set: Vec<&Curve> = by_profile
                        .iter()
                        .filter(|(id, _)| Some(id.as_str()) != own)
                        .map(|(_, c)| c)
                        .collect();
                    let sketch_set: Vec<&Curve> = sketch_cutters
                        .iter()
                        .flatten()
                        .filter(|(id, _)| Some(id.as_str()) != own)
                        .map(|(_, c)| c)
                        .collect();
                    for (set, label) in [
                        (&others, "the loop's curves, cut near an end"),
                        (&profile_set, "the profile's curves, cut near an end"),
                        (&sketch_set, "the sketch's curves, cut near an end"),
                    ] {
                        let alt = pieces_near_ends(c, set);
                        if alt.len() == r.pieces {
                            all = alt;
                            matched = label;
                            break;
                        }
                    }
                }
                // Linked curves of the loop that cut the curve (projections
                // of the model's edges): a later change of the model moves
                // them, and their cuts can be newer than the profile
                // (mitcad#5150: a projected circle that lay on a circle of
                // the sketch when the profile was made, the two listed as
                // one stretch of the loop, now lies 14.5 mm inside it and
                // cuts the loop's two lines once more). Where the loop's
                // other curves give the file's count, the record may be
                // numbered by them (taken below only where the loop then
                // closes).
                if matched == "no cuts" {
                    let cutting: HashSet<&str> = known
                        .iter()
                        .filter_map(|(o, oc)| {
                            let id = o.id.as_deref()?;
                            (o.id != r.id && linked.contains(id) && pieces(c, &[oc]).len() > 1)
                                .then_some(id)
                        })
                        .collect();
                    if !cutting.is_empty() {
                        let rest: Vec<&Curve> = known
                            .iter()
                            .filter(|(o, _)| {
                                o.id != r.id
                                    && !o.id.as_deref().is_some_and(|id| cutting.contains(id))
                            })
                            .map(|(_, c)| c)
                            .collect();
                        let by_rest = pieces(c, &rest);
                        if by_rest.len() == r.pieces {
                            if crate::tracing() {
                                eprintln!(
                                    "import: profile record {:?} of curve {:?}: the loop's curves \
                                     less the linked curves {:?} that cut it give the file's {} \
                                     pieces",
                                    r.key, r.id, cutting, r.pieces
                                );
                            }
                            moved.extend(cutting);
                            rescued = Some(by_rest);
                            rescued_any = true;
                        }
                    }
                }
                if crate::tracing() {
                    eprintln!(
                        "import: profile record {:?} of curve {:?}: the file counts {} pieces, the loop's cuts give {}; {}",
                        r.key,
                        r.id,
                        r.pieces,
                        pieces(c, &others).len(),
                        matched
                    );
                }
                // Cuts found numerically that disagree with the file's own count
                // number the pieces unreliably: the loops are left to the
                // curve-overlap rule.
                if matched == "no cuts" && (c.is_numeric() || others.iter().any(|o| o.is_numeric()))
                {
                    return None;
                }
                uncut |= matched == "no cuts";
                miscounted |= matched == "no cuts" && r.pieces > 1;
                alt_uncut |= matched == "no cuts" && rescued.is_none();
                stale_whole |= matched == "no cuts" && c.is_closed() && all.len() == 1;
            }
            match rescued
                .as_ref()
                .unwrap_or(&all)
                .get(r.piece.wrapping_sub(1))
            {
                Some(&(t0, t1)) => {
                    let (a, b) = (c.point(t0), c.point(t1));
                    let way = if r.reversed { (b, a) } else { (a, b) };
                    alt.push((r.id.as_deref(), (c.clone(), t0, t1), way));
                }
                None => alt_ok = false,
            }
            let (t0, t1) = match all.get(r.piece.wrapping_sub(1)) {
                Some(&range) => range,
                None => {
                    if crate::tracing() {
                        eprintln!(
                            "import: profile record {:?} names piece {} of curve {:?}, which has {}",
                            r.key,
                            r.piece,
                            r.id,
                            all.len()
                        );
                    }
                    if crate::tracing() {
                        eprintln!(
                            "import:   a profile loop names piece {} of curve {:?}, which has {}",
                            r.piece,
                            r.id,
                            all.len()
                        );
                    }
                    beyond.push((c.clone(), 0.0, 1.0));
                    continue;
                }
            };
            let (a, b) = (c.point(t0), c.point(t1));
            walk.push(if r.reversed { (b, a) } else { (a, b) });
            listed.push((c.clone(), t0, t1));
        }
        // A loop whose records disagree with the cuts of linked curves of
        // it (mitcad#5150, above), and that does not close as the sketch
        // is cut now: read with those records numbered by the loop's other
        // curves, it closes without the pieces of those linked curves,
        // which a later change of the model moved away from the loop (as a
        // piece its curve no longer has is left out, mitcad#4016). Every
        // record still takes part as the file numbers it, so the selection
        // stays exact. (A loop that closes either way keeps its reading.)
        if rescued_any
            && alt_ok
            && !alt_uncut
            && !ghosts
            && from < listed.len()
            && !closes_once(&listed[from..])
        {
            let kept: Vec<&AltEntry> = alt
                .iter()
                .filter(|(id, ..)| !id.is_some_and(|id| moved.contains(id)))
                .collect();
            let pieces_kept: Vec<(Curve, f64, f64)> =
                kept.iter().map(|(_, piece, _)| piece.clone()).collect();
            if !pieces_kept.is_empty() && closes_once(&pieces_kept) {
                if crate::tracing() {
                    eprintln!(
                        "import:   the loop closes without the {} pieces of the linked curves \
                         {:?}, which moved since the profile was made",
                        alt.len() - kept.len(),
                        moved
                    );
                }
                listed.truncate(from);
                listed.extend(pieces_kept);
                walk = kept.iter().map(|(_, _, way)| *way).collect();
                beyond.clear();
                uncut = false;
                stale_whole = false;
            }
        }
        // A record naming a piece its curve no longer has (mitcad#4016:
        // a projected edge of the model shortened after the profile was
        // made, which no longer reaches the loop it once ran along) is
        // left out where the loop's other pieces close up without it, as a
        // record of a curve the sketch no longer has is below; else the
        // whole curve stands in for it and the selection is not exact.
        // (The loop's pieces less those lying on another of them, which
        // have no ends of their own to close: `uncovered`.)
        if !beyond.is_empty() {
            if from < listed.len() && closes_once(&listed[from..]) {
                if crate::tracing() {
                    eprintln!(
                        "import:   the loop closes without the {} pieces its curves no longer have",
                        beyond.len()
                    );
                }
            } else {
                complete = false;
                listed.extend(beyond);
            }
        }
        // A loop of a circle the file counts in pieces and of curves that
        // cut it when the profile was made but meet it nowhere now
        // (mitcad#5059: a circle drawn tangent to two projected edges of a
        // pointed tip, whose loop names the circle's far piece and the
        // tip's rounding; a later change of the model moved the rounding
        // 0.04 mm off the circle). The circle, standing in whole (or as its
        // one piece), and the open arc beside it do not close, and the
        // even-odd rule's ray from the sliver between them crossed the arc
        // once: the sliver was taken with the circle on one side of the
        // design and not on the other. The original application's own
        // records of the item give the circle's inside alone; the curves
        // apart from it are left out, and the selection is inferred.
        let mut moved_off = false;
        if stale_whole
            && !ghosts
            && from < listed.len()
            && !closes(&listed[from..])
            && let Some(closed) = curves::closed_apart(&listed[from..])
        {
            if crate::tracing() {
                eprintln!(
                    "import:   the loop's {} closed curves alone: its other {} pieces meet them nowhere now",
                    closed.len(),
                    listed.len() - from - closed.len()
                );
            }
            listed.truncate(from);
            listed.extend(closed);
            complete = false;
            moved_off = true;
        }
        // A record of a curve the sketch made again after the profile
        // (mitcad#5083: a cap's arc drawn anew when its strip was
        // lengthened, in a loop of which a line is cut in two): the one
        // curve of the sketch that runs from one loose end of the loop's
        // other pieces to the other stands in for it, as the decoder gives
        // such a record its curve by the loop's ends where every record of
        // the loop is a whole curve (`ids_by_ends`, mitcad#4210).
        if ghosts
            && from < listed.len()
            && !closes_once(&listed[from..])
            && let Some((id, curve)) = remade(l, &listed[from..], curves, construction)
        {
            if crate::tracing() {
                eprintln!(
                    "import:   the loop's gap is closed by curve {id}, the one curve of the \
                     sketch from one of its ends to the other"
                );
            }
            listed.push((curve, 0.0, 1.0));
        }
        // A record of a curve the sketch no longer has is left out where
        // the loop's other pieces close up without it: the loop's inside
        // is what they enclose, and the file's own reading of the profile
        // lists no curve of it (the original application's dumps of such
        // profiles list the closed loop's curves only). Where they do not
        // close, they may close with another such loop (`joins` below).
        let mut joined_later = false;
        if ghosts && !closes_once(&listed[from..]) {
            if walk.len() == listed.len() - from {
                open.push(walk);
                open_at.push((from, listed.len()));
                joined_later = true;
            } else {
                complete = false;
            }
        }
        // Every record names a curve the sketch has, and still the pieces
        // do not close: a curve of the loop was shortened after the profile
        // was made (mitcad#3766). The part cut off is closed with a line,
        // so that the even-odd rule's ray cannot leave through the gap.
        // Not where the loop's records disagree with its cuts (`uncut`):
        // a profile of the `.sldprt` import names whole curves, which the
        // loop's other curves cut into more pieces than the file counts
        // (a line ending on a slot's side, circles touched by tangent
        // lines); their ends meet no other end without any gap, and lines
        // between them would turn the even-odd rule's count round and drop
        // regions the profile holds.
        // The same where the pieces do not close without the records of
        // curves the sketch no longer has, and a record names a piece its
        // curve no longer has, so that the pieces do not all walk end to
        // end (mitcad#4267: an extrusion's profile whose deleted curves had
        // cut one of its lines in two; the file counts more pieces than the
        // cuts give, and the loose ends are the deleted curves' gap). Such
        // a loop whose pieces all walk waits for `joins` below instead.
        let mut bridged = false;
        if !joined_later
            && (ghosts || !uncut)
            && !closes_once(&listed[from..])
            && let Some(lines) = bridges(&uncovered(&listed[from..]))
        {
            if crate::tracing() {
                eprintln!(
                    "import: profile loop of {} pieces does not close: {} gaps closed with lines",
                    listed.len() - from,
                    lines.len()
                );
            }
            // (Lines in cm, the tolerance in mm.)
            let wide = |(c, a, b): &(Curve, f64, f64)| {
                let (p, q) = (c.point(*a), c.point(*b));
                (p[0] - q[0]).hypot(p[1] - q[1]) * 10.0 > crate::refs::geometric_tolerance()
            };
            opened |= !ghosts && complete && lines.iter().any(wide);
            listed.extend(lines);
            bridged = true;
        }
        // A loop whose pieces do not close, where a record counts its curve
        // in more pieces than one and no curves of the sketch cut it so
        // (mitcad#5027: the U of a frame whose arc the sketch made smaller
        // after the profile, so that the arc now cuts the U in two and the
        // loop's one record of it would be two stretches), is not complete:
        // its pieces were numbered as the sketch was cut then, and what they
        // enclose now is no reading of the file's. (The `.sldprt` import's
        // loops of whole curves, one piece each, are left as they are,
        // mitcad#2930.) The readings below try it.
        if miscounted && !ghosts && complete && !closes_once(&listed[from..]) {
            if crate::tracing() {
                eprintln!(
                    "import: profile loop of {} pieces does not close, a record's count \
                     given by no cuts: not complete",
                    listed.len() - from
                );
            }
            complete = false;
        }
        // A loop closed with lines where its deleted curves were is
        // inferred: the profile is older than the sketch's last edit, and
        // the pieces its curves no longer have (cut by the deleted curves)
        // are that edit's too. So is a loop reduced to its closed curves
        // where its other curves moved off them (mitcad#5059). Any other
        // loop not complete is unknown.
        if !complete {
            if (ghosts && bridged) || moved_off {
                inferred = true;
            } else {
                unknown = true;
            }
        }
        complete &= before;
    }
    // An outer loop and a hole that lost the curves of the same side
    // (mitcad#4220: a band between curves and their offset, whose offset
    // the sketch later made of half the curves, the other half's linked
    // curves projected again under new ids): what is left of each is one
    // open chain, and the band is what lies between the two chains. Each
    // chain's last point is joined with a line to the other's first point
    // where the two are each other's nearest; the selection stays exact.
    // A region a join passes through is taken where its inside point is
    // inside, as with the lines that close a shortened curve's gap above.
    if !open.is_empty() {
        match joins(&open, &listed) {
            Some(lines) => {
                if crate::tracing() {
                    eprintln!(
                        "import: {} profile loops that lost curves close as one: {} ends joined \
                         with lines",
                        open.len(),
                        lines.len()
                    );
                }
                listed.extend(lines);
            }
            // Not joined: each such loop is closed on its own with lines
            // where its deleted curves were, the selection inferred
            // (mitcad#4267: a plate's outer loop of its top and bottom
            // lines, its two side lines deleted when the outline was
            // widened; left open, a ray from a disc inside one of its
            // holes left past the top line's end, and the disc was taken
            // for material).
            // Where every such line runs along curves the sketch has now
            // (mitcad#4920: the deleted curve made again under a new id),
            // the loop is closed by the sketch's own curves, and the
            // selection stays exact.
            None => {
                let mut lines = Vec::new();
                let mut closed = true;
                for &(a, b) in &open_at {
                    match bridges(&uncovered(&listed[a..b])) {
                        Some(more) => lines.extend(more),
                        None => closed = false,
                    }
                }
                let by_sketch = closed && !lines.is_empty() && {
                    let sketch = sketch_cutters.get_or_insert_with(|| {
                        curves
                            .iter()
                            .filter(|(id, _)| !construction.contains(*id))
                            .filter_map(|(id, g)| Some((id.clone(), Curve::of(g)?)))
                            .collect()
                    });
                    let sketch: Vec<&Curve> = sketch.iter().map(|(_, c)| c).collect();
                    lines.iter().all(|l| along_curves(l, &sketch))
                };
                if crate::tracing() {
                    eprintln!(
                        "import: {} profile loops that lost curves do not close as one: {} \
                         gaps closed with lines{}",
                        open.len(),
                        lines.len(),
                        if by_sketch {
                            ", each along curves of the sketch"
                        } else {
                            ""
                        }
                    );
                }
                if !by_sketch {
                    complete = false;
                    inferred = true;
                    unknown |= !closed;
                }
                listed.extend(lines);
            }
        }
    }
    if listed.is_empty() {
        return Some(ByGeometry {
            regions: Vec::new(),
            complete: false,
            inferred: false,
            opened,
        });
    }
    Some(ByGeometry {
        regions: regions
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                r.inside.is_some_and(|q| {
                    let q = [q[0] / 10.0, q[1] / 10.0];
                    inside(&listed, q)
                        && !hole_rings
                            .iter()
                            .any(|ring| inside(std::slice::from_ref(ring), q))
                })
            })
            .map(|(i, _)| i)
            .collect(),
        complete,
        inferred: inferred && !unknown,
        opened,
    })
}

/// Whether the pieces close up into loops ([`closes`]), also with the
/// pieces that lie on another of them left out ([`uncovered`], mitcad#4920:
/// a line drawn over part of another, both listed by the loop).
fn closes_once(pieces: &[(Curve, f64, f64)]) -> bool {
    closes(pieces) || closes(&uncovered(pieces))
}

/// The curves a loop lists every piece of (mitcad#4920): records of one
/// curve that name each of its pieces 1 to n once, n the count the file
/// gives them all (more than one). Together they are the whole curve,
/// however the curves the sketch has now cut it (a circle with 90 notches
/// on it, whose profile lists the 103 pieces the file cut it into where
/// the sketch's curves cut it into 180, and numbered by those the pieces
/// left gaps). Its callers take a closed curve (a circle, an ellipse, a
/// closed spline) whole, which closes on its own; an open curve's pieces
/// still take part one by one, so that a loop whose records of it
/// disagree with the cuts is read by every reading of them (mitcad#4545).
fn whole_curves(records: &[Piece]) -> HashSet<&str> {
    let mut by_curve: HashMap<&str, Vec<&Piece>> = HashMap::new();
    for r in records {
        if let Some(id) = r.id.as_deref() {
            by_curve.entry(id).or_default().push(r);
        }
    }
    by_curve
        .into_iter()
        .filter(|(_, rs)| {
            let n = rs[0].pieces;
            let numbers: BTreeSet<usize> = rs.iter().map(|r| r.piece).collect();
            n > 1
                && rs.len() == n
                && rs.iter().all(|r| r.pieces == n)
                && numbers.len() == n
                && numbers.first() == Some(&1)
                && numbers.last() == Some(&n)
        })
        .map(|(id, _)| id)
        .collect()
}

/// The curve of the sketch (its id and geometry) that stands in for the
/// one record of loop `l` whose curve the sketch no longer has
/// (mitcad#5083): the record is a whole curve (piece 1 of 1), the loop's
/// other pieces `listed` leave one gap, and exactly one whole curve of the
/// sketch that is no construction curve and no curve the loop names runs
/// from one end of the gap to the other. None otherwise (no such curve, or
/// two).
fn remade(
    l: &Loop,
    listed: &[(Curve, f64, f64)],
    curves: &HashMap<String, Geometry>,
    construction: &HashSet<String>,
) -> Option<(String, Curve)> {
    let gone: Vec<&Piece> = l
        .pieces
        .iter()
        .filter(|r| r.id.as_ref().is_none_or(|id| !curves.contains_key(id)))
        .collect();
    let [r] = gone[..] else {
        return None;
    };
    if r.piece != 1 || r.pieces != 1 {
        return None;
    }
    let (a, b) = gap(listed)?;
    let named: HashSet<&str> = l.pieces.iter().filter_map(|r| r.id.as_deref()).collect();
    let mut found = curves
        .iter()
        .filter(|(id, _)| !construction.contains(*id) && !named.contains(id.as_str()))
        .filter_map(|(id, g)| Some((id, Curve::of(g)?)))
        .filter(|(_, c)| spans(c, a, b));
    let (id, curve) = found.next()?;
    found.next().is_none().then(|| (id.clone(), curve))
}

/// The most readings [`readings`] tries for one profile.
const MAX_READINGS: usize = 4096;

/// The regions a profile selects whose records the sketch's curves no
/// longer cut as the file counts (mitcad#4545: a profile made before a
/// later edit of its sketch, which lengthened a line along another line of
/// the loop, so that the file numbers the pieces of the two lines as they
/// were cut then), where that numbering does not matter: every reading of
/// the records that closes the profile's loops selects the same regions.
/// A record whose curve the cuts number as the file counts is that piece
/// (as [`by_geometry`] numbers it); any other record of a curve the sketch
/// has is read as each of its curve's pieces among the sketch's curves, or
/// as nothing; a record of a curve the sketch no longer has is nothing (as
/// [`by_geometry`] leaves it out where the loop closes without it). Pieces
/// that lie on each other (a loop along two overlapping lines lists the
/// stretch they share twice) count once. None where a profile has a curve
/// the rule cannot follow, too many readings, or where no reading closes
/// its loops or two select different regions.
///
/// Where no such reading closes the loops of a profile that lost curves of
/// its sketch (mitcad#4983), each gap a deleted curve left is closed by that
/// curve drawn again ([`drawn_again`]): the piece of a curve of the sketch
/// that the loop does not list, which the loop's curves cut into as many
/// pieces as the file counts of the deleted curve, its piece the record
/// names running between the gap's two ends (an arc deleted and drawn again
/// under a new id: the loop's closing piece is that arc's, not a chord).
/// Every such reading that closes the loops must select the same regions.
fn readings(
    p: &Profile,
    curves: &HashMap<String, Geometry>,
    construction: &HashSet<String>,
    regions: &[RegionView],
) -> Option<Vec<usize>> {
    // (Its children, the pieces curves inside it split it into, together
    // are what its own loops enclose: the loops are read, as
    // [`by_geometry`] reads them.)
    let of = |id: &str| curves.get(id).and_then(Curve::of);
    let sketch: Vec<(String, Curve)> = curves
        .iter()
        .filter(|(id, _)| !construction.contains(*id))
        .filter_map(|(id, g)| Some((id.clone(), Curve::of(g)?)))
        .collect();
    let profile: Vec<(String, Curve)> = {
        let mut seen = HashSet::new();
        p.loops
            .iter()
            .flat_map(|l| l.pieces.iter())
            .filter_map(|r| r.id.as_deref())
            .filter(|id| seen.insert(*id))
            .filter_map(|id| Some((id.to_owned(), of(id)?)))
            .collect()
    };
    // Per loop, per record of a curve the sketch has: its readings (and
    // what the gaps closed by deleted curves drawn again need, mitcad#4983).
    let mut loops: Vec<LoopReadings> = Vec::new();
    for l in &p.loops {
        // A hole whose curves are all gone is no hole (as in
        // [`by_geometry`]).
        if !l.outer && !l.pieces.is_empty() && l.pieces.iter().all(|r| r.id.is_none()) {
            continue;
        }
        // (A curve of a kind the rule does not follow refuses the readings;
        // a record of a curve the sketch no longer has is left out.)
        let mut known: Vec<(&Piece, Curve)> = Vec::new();
        let mut ghosts = Vec::new();
        for r in &l.pieces {
            match r.id.as_deref().and_then(|id| curves.get(id)) {
                Some(g) => known.push((r, Curve::of(g)?)),
                None => ghosts.push((r.piece, r.pieces)),
            }
        }
        let mut records = Vec::new();
        // Per record in `records` (the third pass, mitcad#5027): the piece
        // the cuts numbered it as (None for a whole closed curve and for a
        // record read every way), its curve's pieces among the sketch's
        // curves, whether the loop runs against its curve, and whether the
        // cuts of the loop's own curves gave the file's count.
        let mut numbered_as: Vec<Option<(Curve, f64, f64)>> = Vec::new();
        let mut in_sketch_pieces: Vec<Vec<Option3>> = Vec::new();
        let mut walks: Vec<bool> = Vec::new();
        let mut by_loop: Vec<bool> = Vec::new();
        // The same: the record's curve and which piece it names.
        let mut named_piece: Vec<(Option<&str>, usize)> = Vec::new();
        // The same per curve: whether the loop's own cuts number every
        // record of it.
        let mut own_of: HashMap<String, bool> = HashMap::new();
        // (A curve the loop lists every piece of is the whole curve, as in
        // [`by_geometry`].)
        let whole = whole_curves(&l.pieces);
        let mut whole_taken: HashSet<&str> = HashSet::new();
        for (r, c) in &known {
            if let Some(id) = r.id.as_deref()
                && whole.contains(id)
                && c.is_closed()
            {
                if whole_taken.insert(id) {
                    records.push(vec![Some((c.clone(), 0.0, 1.0))]);
                    numbered_as.push(None);
                    in_sketch_pieces.push(vec![Some((c.clone(), 0.0, 1.0))]);
                    walks.push(r.reversed);
                    by_loop.push(true);
                    named_piece.push((Some(id), r.piece));
                }
                own_of.entry(id.to_owned()).or_insert(true);
                continue;
            }
            let others: Vec<&Curve> = known
                .iter()
                .filter(|(o, _)| o.id != r.id)
                .map(|(_, c)| c)
                .collect();
            fn besides<'a>(set: &'a [(String, Curve)], own: Option<&str>) -> Vec<&'a Curve> {
                set.iter()
                    .filter(|(id, _)| Some(id.as_str()) != own)
                    .map(|(_, c)| c)
                    .collect()
            }
            let own = r.id.as_deref();
            let (in_profile, in_sketch) = (besides(&profile, own), besides(&sketch, own));
            let found = [&others, &in_profile, &in_sketch]
                .into_iter()
                .enumerate()
                .flat_map(|(k, set)| [(k, pieces(c, set)), (k, pieces_near_ends(c, set))])
                .find(|(_, cuts)| cuts.len() == r.pieces);
            let own_cuts = matches!(found, Some((0, _)));
            walks.push(r.reversed);
            by_loop.push(own_cuts);
            named_piece.push((r.id.as_deref(), r.piece));
            if let Some(id) = &r.id {
                *own_of.entry(id.clone()).or_insert(true) &= own_cuts;
            }
            let numbered = found.map(|(_, cuts)| cuts);
            let by_sketch: Vec<Option3> = pieces(c, &in_sketch)
                .into_iter()
                .map(|(t0, t1)| Some((c.clone(), t0, t1)))
                .collect();
            match numbered {
                Some(cuts) => {
                    let &(t0, t1) = cuts.get(r.piece.checked_sub(1)?)?;
                    records.push(vec![Some((c.clone(), t0, t1))]);
                    numbered_as.push(Some((c.clone(), t0, t1)));
                }
                None => {
                    if c.is_numeric() || in_sketch.iter().any(|o| o.is_numeric()) {
                        return None;
                    }
                    records.push(by_sketch.iter().cloned().chain([None]).collect());
                    numbered_as.push(None);
                }
            }
            in_sketch_pieces.push(by_sketch);
        }
        // Whether a piece's end meets a piece of another record that the
        // cuts of the loop's own curves number as the file counts.
        let ends_of = |q: &(Curve, f64, f64)| [q.0.point(q.1), q.0.point(q.2)];
        let tol = 5.0 * curves::TOL;
        let near = |a: curves::P, b: curves::P| (a[0] - b[0]).hypot(a[1] - b[1]) <= tol;
        let met_own = |i: usize, at: curves::P| {
            numbered_as
                .iter()
                .zip(&by_loop)
                .enumerate()
                .any(|(j, (q, &own))| {
                    j != i
                        && own
                        && q.as_ref()
                            .is_some_and(|q| ends_of(q).iter().any(|&e| near(e, at)))
                })
        };
        // The piece of the record next to record `i` (its piece `q`, numbered
        // by the loop's own cuts) on its curve (mitcad#5027): another record
        // of the same curve that the loop's own cuts number, the piece before
        // or after it, walked the same way and sharing an end with it, where
        // `q`'s other end meets no piece of another record the loop's own
        // cuts number. The two records then are one stretch of the curve
        // whose cut between them the sketch's edit moved: the U of a frame
        // whose outer right side the file cut where the arc and a short line
        // crossed it, and whose piece between those two cuts the loop walked
        // up from the short line, which the arc, made smaller, no longer
        // reaches; the loop now leaves the side where the arc meets it.
        let neighbour = |i: usize, q: &(Curve, f64, f64)| -> Option<(Curve, f64, f64)> {
            let (id, piece) = named_piece[i];
            let id = id?;
            let [a, b] = ends_of(q);
            (0..numbered_as.len())
                .filter(|&j| {
                    j != i
                        && by_loop[j]
                        && walks[j] == walks[i]
                        && named_piece[j].0 == Some(id)
                        && named_piece[j].1.abs_diff(piece) == 1
                })
                .filter_map(|j| numbered_as[j].clone())
                .find(|p| {
                    let [c, d] = ends_of(p);
                    ((near(a, c) || near(a, d)) && !met_own(i, b))
                        || ((near(b, c) || near(b, d)) && !met_own(i, a))
                })
        };
        // The third pass's readings (mitcad#5027): a record that the cuts of
        // the loop's own curves number as the file counts is that piece (its
        // curve is cut where the file had it, also where a cut moved with an
        // edit of the sketch), or the piece of the record next to it on its
        // curve (`neighbour`, counted once); any other record is read as each
        // of its curve's pieces among the sketch's curves, or as nothing.
        let third: Vec<Vec<Option3>> = records
            .iter()
            .zip(&numbered_as)
            .zip(&in_sketch_pieces)
            .zip(&by_loop)
            .enumerate()
            .map(
                |(i, (((first, numbered), by_sketch), &own))| match numbered {
                    Some(q) if own => {
                        let mut options = first.clone();
                        if let Some(p) = neighbour(i, q)
                            && !same_piece(&p, q)
                        {
                            options.push(Some(p));
                        }
                        options
                    }
                    Some(q) => {
                        let mut options = by_sketch.clone();
                        if !options.iter().flatten().any(|o| same_piece(o, q)) {
                            options.push(Some(q.clone()));
                        }
                        options.push(None);
                        options
                    }
                    None => first.clone(),
                },
            )
            .collect();
        let mut seen = HashSet::new();
        let named: Vec<(String, Curve)> = known
            .iter()
            .filter_map(|(r, c)| Some((r.id.clone()?, c.clone())))
            .filter(|(id, _)| seen.insert(id.clone()))
            .collect();
        // The ways the records walk each curve, and whether the loop's own
        // cuts number every record of it as the file counts (such a curve
        // closes no gap: see [`closings`]).
        let mut walks_of: HashMap<String, (Vec<bool>, bool)> = HashMap::new();
        for (r, _) in &known {
            if let Some(id) = &r.id {
                let (w, _) = walks_of
                    .entry(id.clone())
                    .or_insert_with(|| (Vec::new(), own_of.get(id).copied().unwrap_or(false)));
                if !w.contains(&r.reversed) {
                    w.push(r.reversed);
                }
            }
        }
        loops.push(LoopReadings {
            records,
            third,
            walks,
            walks_of,
            ghosts,
            named,
        });
    }
    if loops.iter().all(|l| l.records.is_empty()) {
        return None;
    }
    let (first, count) = select(&loops, false, &sketch, regions);
    if crate::tracing() {
        eprintln!("import: profile readings ({count}) that close its loops select {first:?}");
    }
    match first {
        Selected::Regions(found) => (!found.is_empty()).then_some(found),
        Selected::NoClosing if loops.iter().any(|l| !l.ghosts.is_empty()) => {
            let (second, count) = select(&loops, true, &sketch, regions);
            if crate::tracing() {
                eprintln!(
                    "import: profile readings ({count}) closed by their deleted curves drawn \
                     again select {second:?}"
                );
            }
            match second {
                Selected::Regions(found) => (!found.is_empty()).then_some(found),
                _ => None,
            }
        }
        // A profile made before its sketch was edited, with no record of a
        // deleted curve (mitcad#5027): read walking every piece the way its
        // record says, gaps closed along curves of the sketch.
        Selected::NoClosing => {
            let (third, count) = select_walked(&loops, &sketch, regions);
            if crate::tracing() {
                eprintln!(
                    "import: profile readings ({count}) walked as their records say, closed \
                     along the sketch's curves, select {third:?}"
                );
            }
            match third {
                Selected::Regions(found) => (!found.is_empty()).then_some(found),
                _ => None,
            }
        }
        _ => None,
    }
}

/// A piece of a curve as a reading takes it, or nothing.
type Option3 = Option<(Curve, f64, f64)>;

/// A piece of a curve: the curve and the parameters it runs between.
type Stretch = (Curve, f64, f64);

/// One loop of a profile as [`readings`] reads it.
struct LoopReadings {
    /// Per record of a curve the sketch has: its readings.
    records: Vec<Vec<Option3>>,
    /// The same for the third pass (mitcad#5027, [`select_walked`]).
    third: Vec<Vec<Option3>>,
    /// Per record: whether the loop runs against its curve (`reversed`).
    walks: Vec<bool>,
    /// Per curve its records name: the ways (`reversed`) they walk it, and
    /// whether the cuts of the loop's own curves number every one of them as
    /// the file counts.
    walks_of: HashMap<String, (Vec<bool>, bool)>,
    /// Its records of curves the sketch no longer has: which piece of how
    /// many.
    ghosts: Vec<(usize, usize)>,
    /// The curves of the sketch its records name, each once by its id.
    named: Vec<(String, Curve)>,
}

/// What the readings of a profile's loops select ([`select`]).
#[derive(Debug)]
enum Selected {
    /// Every reading that closes the loops selects these regions.
    Regions(Vec<usize>),
    /// Two readings that close the loops select different regions.
    Differ,
    /// No reading closes the loops.
    NoClosing,
    /// More readings than [`MAX_READINGS`].
    TooMany,
}

/// The regions every reading of the loops that closes them selects, and
/// how many readings there were ([`readings`]). `drawn`: each loop that has
/// records of curves the sketch no longer has is closed by those curves
/// drawn again ([`drawn_again`], mitcad#4983); such a loop that closes
/// without them does not count (the first pass took it).
fn select(
    loops: &[LoopReadings],
    drawn: bool,
    sketch: &[(String, Curve)],
    regions: &[RegionView],
) -> (Selected, usize) {
    let Some(count) = loops
        .iter()
        .flat_map(|l| l.records.iter())
        .try_fold(1usize, |n, o| n.checked_mul(o.len()))
        .filter(|n| *n <= MAX_READINGS)
    else {
        return (Selected::TooMany, 0);
    };
    let mut chosen: Option<Vec<usize>> = None;
    let mut choice = vec![0usize; loops.iter().map(|l| l.records.len()).sum()];
    for _ in 0..count {
        let mut k = 0;
        let mut all: Vec<(Curve, f64, f64)> = Vec::new();
        let mut closed = true;
        for l in loops {
            let mut listed: Vec<(Curve, f64, f64)> = Vec::new();
            for o in &l.records {
                if let Some(piece) = &o[choice[k]] {
                    listed.push(piece.clone());
                }
                k += 1;
            }
            let mut listed = once(listed);
            if !drawn || l.ghosts.is_empty() {
                closed &= closes_once(&listed);
            } else {
                match (!closes_once(&listed))
                    .then(|| drawn_again(&listed, l, sketch))
                    .flatten()
                {
                    Some(again) => {
                        listed.extend(again);
                        closed &= closes_once(&listed);
                    }
                    None => closed = false,
                }
            }
            all.extend(listed);
        }
        if closed {
            let all = once(all);
            let found: Vec<usize> = regions
                .iter()
                .enumerate()
                .filter(|(_, r)| {
                    r.inside
                        .is_some_and(|q| inside(&all, [q[0] / 10.0, q[1] / 10.0]))
                })
                .map(|(i, _)| i)
                .collect();
            match &chosen {
                Some(c) if *c != found => {
                    if crate::tracing() {
                        eprintln!(
                            "import: profile readings select different regions: {c:?} and \
                             {found:?}"
                        );
                    }
                    return (Selected::Differ, count);
                }
                _ => chosen = Some(found),
            }
        }
        // The next reading.
        let sizes = loops.iter().flat_map(|l| l.records.iter()).map(Vec::len);
        for (digit, size) in choice.iter_mut().zip(sizes) {
            *digit += 1;
            if *digit < size {
                break;
            }
            *digit = 0;
        }
    }
    (chosen.map_or(Selected::NoClosing, Selected::Regions), count)
}

/// The pieces that close a reading's loop where its records of curves the
/// sketch no longer has were (mitcad#4983), each that deleted curve drawn
/// again: the loop's loose ends paired up into one gap for each such
/// record, and each gap closed by the piece of a curve of the sketch the
/// loop does not list, which the loop's curves cut into as many pieces as
/// the record counts, the piece it names running from one end of the gap
/// to the other (an arc deleted and drawn again closes its gap with the
/// arc's piece, not a chord). None where the loose ends do not pair up into
/// as many gaps as the loop has such records, where no such piece closes a
/// gap, or where two that are not one could (copies of a curve are one).
fn drawn_again(
    listed: &[(Curve, f64, f64)],
    l: &LoopReadings,
    sketch: &[(String, Curve)],
) -> Option<Vec<(Curve, f64, f64)>> {
    let gaps = bridges(&uncovered(listed))?;
    if gaps.len() != l.ghosts.len() {
        return None;
    }
    let cutters: Vec<&Curve> = l.named.iter().map(|(_, c)| c).collect();
    let tol = 5.0 * curves::TOL;
    let near = |a: curves::P, b: curves::P| (a[0] - b[0]).hypot(a[1] - b[1]) <= tol;
    let mut free = l.ghosts.clone();
    let mut out = Vec::new();
    for gap in &gaps {
        let (a, b) = (gap.0.point(gap.1), gap.0.point(gap.2));
        // Each piece that could close the gap, with the record it stands for.
        let mut found: Vec<((Curve, f64, f64), usize)> = Vec::new();
        for (k, &(piece, count)) in free.iter().enumerate() {
            for (_, x) in sketch
                .iter()
                .filter(|(id, _)| !l.named.iter().any(|(own, _)| own == id))
            {
                let cuts = pieces(x, &cutters);
                if cuts.len() != count {
                    continue;
                }
                if let Some(&(t0, t1)) = cuts.get(piece.wrapping_sub(1)) {
                    let (s, e) = (x.point(t0), x.point(t1));
                    if (near(s, a) && near(e, b)) || (near(s, b) && near(e, a)) {
                        found.push(((x.clone(), t0, t1), k));
                    }
                }
            }
        }
        let (first, k) = found.first()?.clone();
        if found.iter().any(|(other, _)| !same_piece(&first, other)) {
            if crate::tracing() {
                eprintln!(
                    "import: a gap of a profile loop that lost curves could be closed by {} \
                     pieces of the sketch: not read",
                    found.len()
                );
            }
            return None;
        }
        free.swap_remove(k);
        out.push(first);
    }
    Some(out)
}

/// The most ways [`walked_ways`] closes one loop of a reading, and the most
/// combinations of its loops' ways [`select_walked`] tries for one reading.
const MAX_WAYS: usize = 16;

/// The regions every reading of a profile's loops selects that walks every
/// piece the way its record says (mitcad#5027), each loop closed where
/// pieces of it are no more by stretches of curves of the sketch
/// ([`walked_ways`]), and how many readings there were. The records are
/// read by [`LoopReadings::third`].
///
/// The cases: a pocket between two lines down to an arc, whose top line the
/// lines no longer reach (they were shortened and joined by a new line
/// after the profile was made). Read as each of the lines' pieces, the pocket
/// closes above the arc along the new line and below it along another line
/// of the sketch; the arc's record walks it one way, which only the pocket
/// above the arc walks. And the U of a band whose corner an arc cut off,
/// made smaller after the profile, so that it cuts the U in two: the arc's
/// one record is one of the two stretches that close the two loops, the
/// other closes its gap along the arc; the outer side's record of the piece
/// between the arc and a short line the arc no longer reaches is read as
/// the side's next piece, and the short line's record as nothing.
fn select_walked(
    loops: &[LoopReadings],
    sketch: &[(String, Curve)],
    regions: &[RegionView],
) -> (Selected, usize) {
    let sizes: Vec<usize> = loops
        .iter()
        .flat_map(|l| l.third.iter())
        .map(Vec::len)
        .collect();
    let Some(count) = sizes
        .iter()
        .try_fold(1usize, |n, s| n.checked_mul(*s))
        .filter(|n| *n <= MAX_READINGS)
    else {
        return (Selected::TooMany, 0);
    };
    // The stretches closing a loop's gap from one point to another, by the
    // loop and the points (the same ends come back reading after reading).
    let key = |p: curves::P| [(p[0] * 1e7).round() as i64, (p[1] * 1e7).round() as i64];
    type Gap = (usize, [i64; 2], [i64; 2]);
    let mut cache: HashMap<Gap, Vec<(Stretch, bool)>> = HashMap::new();
    let mut chosen: Option<Vec<usize>> = None;
    let mut choice = vec![0usize; sizes.len()];
    for _ in 0..count {
        let mut k = 0;
        // Per loop: its pieces as the reading takes them (with the way its
        // record walks each) and how many of its records it reads as nothing.
        let mut taken: Vec<(Vec<(Stretch, bool)>, usize)> = Vec::new();
        for l in loops {
            let mut listed = Vec::new();
            let mut nothing = 0;
            for (o, &reversed) in l.third.iter().zip(&l.walks) {
                match &o[choice[k]] {
                    Some(piece) => listed.push((piece.clone(), reversed)),
                    None => nothing += 1,
                }
                k += 1;
            }
            taken.push((listed, nothing));
        }
        // The ways each loop closes.
        let mut ways: Vec<Vec<Vec<Stretch>>> = Vec::new();
        for (n, (l, (listed, nothing))) in loops.iter().zip(&taken).enumerate() {
            let mut closing = |from: curves::P, to: curves::P| {
                cache
                    .entry((n, key(from), key(to)))
                    .or_insert_with(|| closings(&l.walks_of, sketch, from, to))
                    .clone()
            };
            match walked_ways(listed, *nothing, &mut closing) {
                Some(w) if w.is_empty() => break,
                Some(w) => ways.push(w),
                None => return (Selected::TooMany, count),
            }
        }
        if ways.len() == loops.len() {
            let Some(combinations) = ways
                .iter()
                .try_fold(1usize, |n, w| n.checked_mul(w.len()))
                .filter(|n| *n <= MAX_WAYS)
            else {
                return (Selected::TooMany, count);
            };
            let mut at = vec![0usize; ways.len()];
            for _ in 0..combinations {
                let all = once(
                    ways.iter()
                        .zip(&at)
                        .flat_map(|(w, &i)| w[i].iter().cloned())
                        .collect(),
                );
                let found: Vec<usize> = regions
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| {
                        r.inside
                            .is_some_and(|q| inside(&all, [q[0] / 10.0, q[1] / 10.0]))
                    })
                    .map(|(i, _)| i)
                    .collect();
                match &chosen {
                    Some(c) if *c != found => {
                        if crate::tracing() {
                            eprintln!(
                                "import: profile readings walked as their records say select \
                                 different regions: {c:?} and {found:?}"
                            );
                        }
                        return (Selected::Differ, count);
                    }
                    _ => chosen = Some(found),
                }
                for (digit, w) in at.iter_mut().zip(&ways) {
                    *digit += 1;
                    if *digit < w.len() {
                        break;
                    }
                    *digit = 0;
                }
            }
        }
        // The next reading.
        for (digit, size) in choice.iter_mut().zip(&sizes) {
            *digit += 1;
            if *digit < *size {
                break;
            }
            *digit = 0;
        }
    }
    (chosen.map_or(Selected::NoClosing, Selected::Regions), count)
}

/// The ways one loop of a reading closes walking every piece the way its
/// record says (mitcad#5027): `listed` holds its pieces, each with whether
/// its record runs against its curve (`reversed`), and `nothing` how many of
/// its records the reading takes as nothing. Each stretch counts once and a
/// piece lying on another is left out (as [`closes_once`] does). Where the
/// pieces meet, one must arrive and the next leave: a place where two
/// arrive, two leave or more than two meet is no loop walked as recorded.
/// The places where a piece arrives and none leaves (and those where one
/// leaves and none arrives) are the loop's gaps: each is closed by a stretch
/// of one curve of the sketch from an arrival to a departure, passing no
/// other end of the loop ([`closings`]): along a curve the loop names whose
/// cuts moved, the way its records walk it (the curve's record read as more
/// than one stretch of it), along a curve it does not name, at most one for
/// each record read as nothing. Each way: the loop's pieces and the
/// stretches closing it. Empty where the loop does not close so; None where
/// it closes in more ways than [`MAX_WAYS`].
fn walked_ways(
    listed: &[(Stretch, bool)],
    nothing: usize,
    closing: &mut dyn FnMut(curves::P, curves::P) -> Vec<(Stretch, bool)>,
) -> Option<Vec<Vec<Stretch>>> {
    let tol = 5.0 * curves::TOL;
    let near = |a: curves::P, b: curves::P| (a[0] - b[0]).hypot(a[1] - b[1]) <= tol;
    let mut kept: Vec<(Stretch, bool)> = Vec::new();
    for (p, reversed) in listed {
        if !kept.iter().any(|(q, _)| same_piece(q, p)) {
            kept.push((p.clone(), *reversed));
        }
    }
    let bare: Vec<Stretch> = kept.iter().map(|(p, _)| p.clone()).collect();
    let kept: Vec<(Stretch, bool)> = curves::uncovered_at(&bare)
        .into_iter()
        .map(|i| kept[i].clone())
        .collect();
    if kept.is_empty() {
        return Some(Vec::new());
    }
    // Where each piece is walked from and to (a whole closed curve has no
    // ends).
    let mut starts: Vec<curves::P> = Vec::new();
    let mut stops: Vec<curves::P> = Vec::new();
    for ((c, t0, t1), reversed) in &kept {
        let (a, b) = (c.point(*t0), c.point(*t1));
        if near(a, b) {
            continue;
        }
        let (a, b) = if *reversed { (b, a) } else { (a, b) };
        starts.push(a);
        stops.push(b);
    }
    let at = |set: &[curves::P], p: curves::P| set.iter().filter(|q| near(**q, p)).count();
    let mut open_stops = Vec::new();
    for &b in &stops {
        match (at(&stops, b), at(&starts, b)) {
            (1, 1) => {}
            (1, 0) => open_stops.push(b),
            _ => return Some(Vec::new()),
        }
    }
    let mut open_starts = Vec::new();
    for &a in &starts {
        match (at(&starts, a), at(&stops, a)) {
            (1, 1) => {}
            (1, 0) => open_starts.push(a),
            _ => return Some(Vec::new()),
        }
    }
    let pieces: Vec<Stretch> = kept.into_iter().map(|(p, _)| p).collect();
    if open_stops.len() != open_starts.len() {
        return Some(Vec::new());
    }
    if open_stops.is_empty() {
        return Some(vec![pieces]);
    }
    // Per gap's arrival: the departures a stretch leads to.
    let ends: Vec<curves::P> = starts.iter().chain(&stops).copied().collect();
    let mut options: Vec<Vec<(usize, (Stretch, bool))>> = Vec::new();
    for &b in &open_stops {
        let mut here = Vec::new();
        for (j, &a) in open_starts.iter().enumerate() {
            for (s, named) in closing(b, a) {
                if !ends.iter().any(|&e| curves::within(&s.0, s.1, s.2, e)) {
                    here.push((j, (s, named)));
                }
            }
        }
        options.push(here);
    }
    let mut found = Vec::new();
    let mut used = vec![false; open_starts.len()];
    pairings(&options, &mut used, &mut Vec::new(), &mut found);
    if found.len() > MAX_WAYS {
        return None;
    }
    Some(
        found
            .into_iter()
            // A stretch of a curve the loop does not name stands for a
            // record read as nothing.
            .filter(|lines| lines.iter().filter(|(_, named)| !named).count() <= nothing)
            .filter(|lines| !closed_whole(&pieces, lines))
            .map(|lines| {
                pieces
                    .iter()
                    .cloned()
                    .chain(lines.into_iter().map(|(s, _)| s))
                    .collect::<Vec<_>>()
            })
            .filter(|all| closes(all) && curves::uncovered_at(all).len() == all.len())
            .collect(),
    )
}

/// Whether the stretches closing a loop's gaps (`lines`, each with whether
/// the loop names its curve) make the loop, with its `pieces`, walk the
/// whole of a curve its records name (mitcad#5027): its records then count
/// the curve in more than one piece (a curve the loop walks whole has a
/// record of one piece, or one of each piece) and name a part of it, so a
/// reading that adds the rest is not what the file's profile had. A circle
/// cut in two whose loop names piece 2 of 5 is not the circle with its
/// other half added. A curve the loop does not name may be walked whole: a
/// line drawn after the profile across the gap it closes (the pocket's new
/// top line) is such a stretch from one of its ends to the other.
fn closed_whole(pieces: &[Stretch], lines: &[(Stretch, bool)]) -> bool {
    lines
        .iter()
        .filter(|(_, named)| *named)
        .any(|((x, _, _), _)| {
            let span: f64 = pieces
                .iter()
                .chain(lines.iter().map(|(s, _)| s))
                .filter(|(c, _, _)| c == x)
                .map(|(_, t0, t1)| (t1 - t0).abs())
                .sum();
            span >= 1.0 - 1e-9
        })
}

/// Each choice of one stretch per gap (`options`, by the departure it leads
/// to) that leads to every departure once, appended to `out` (no more than
/// one past [`MAX_WAYS`]).
fn pairings(
    options: &[Vec<(usize, (Stretch, bool))>],
    used: &mut [bool],
    path: &mut Vec<(Stretch, bool)>,
    out: &mut Vec<Vec<(Stretch, bool)>>,
) {
    if out.len() > MAX_WAYS {
        return;
    }
    let Some((here, rest)) = options.split_first() else {
        out.push(path.clone());
        return;
    };
    for (j, s) in here {
        if used[*j] {
            continue;
        }
        used[*j] = true;
        path.push(s.clone());
        pairings(rest, used, path, out);
        path.pop();
        used[*j] = false;
    }
}

/// The stretches of curves of the sketch from `from` to `to` (mitcad#5027),
/// as pieces, each with whether the loop names its curve. Along a curve the
/// loop names (`walks_of`) only those walked the way one of its records
/// walks it, and none along a curve whose every record the loop's own cuts
/// number as the file counts (its pieces are where the file has them; a
/// stretch along it would be more of the curve than the records name). A
/// stretch lying on another counts once (a curve drawn twice).
fn closings(
    walks_of: &HashMap<String, (Vec<bool>, bool)>,
    sketch: &[(String, Curve)],
    from: curves::P,
    to: curves::P,
) -> Vec<(Stretch, bool)> {
    let mut out: Vec<(Stretch, bool)> = Vec::new();
    for (id, x) in sketch {
        let named = walks_of.get(id);
        if named.is_some_and(|(_, own)| *own) {
            continue;
        }
        for (t0, t1) in curves::stretches(x, from, to) {
            let against = t1 < t0;
            if named.is_some_and(|(w, _)| !w.contains(&against)) {
                continue;
            }
            let s = (x.clone(), t0.min(t1), t0.max(t1));
            if !out.iter().any(|(o, _)| same_piece(o, &s)) {
                out.push((s, named.is_some()));
            }
        }
    }
    out
}

/// Whether two pieces are one: the same ends (either way round) and the
/// same middle.
fn same_piece(a: &(Curve, f64, f64), b: &(Curve, f64, f64)) -> bool {
    once(vec![a.clone(), b.clone()]).len() == 1
}

/// The regions a profile selects whose loops list pieces of circles that
/// are open arcs now (mitcad#6282: the rim of a hole, projected into the
/// sketch, which a second hole through its side opened after the profile
/// was made). The records number the pieces of the whole circle, whose
/// first piece holds the circle's start; the arc, which starts at its
/// opening, is cut into one piece more, and read by those the loop closed
/// along the far side of the circle.
///
/// Every record names a curve the sketch has, at least one of them a linked
/// arc that the loop's other curves do not cut as the file counts; with
/// each such arc taken as its whole circle, the loop's own curves cut every
/// curve of it as the file counts, and the pieces the records name close.
/// The regions are those inside the loops, and those that the opening of
/// such an arc runs through where the loop runs along it: the sketch has no
/// boundary there any more, so that region holds the loop's inside. None
/// where any of this does not hold; the caller's selection is inferred.
///
/// `complete`: the loops close as the sketch is cut now. An arc's piece can
/// close them the wrong way round (the far side of the rim for the near
/// one, both being piece 2), so such an arc is still taken as its circle,
/// but only where the curves of the profile and those of the sketch do not
/// cut it as the file counts either: a count they give is the file's own.
fn opened_circles(
    p: &Profile,
    curves: &HashMap<String, Geometry>,
    construction: &HashSet<String>,
    linked: &HashSet<String>,
    regions: &[RegionView],
    complete: bool,
) -> Option<Vec<usize>> {
    // Whether the profile's curves, or the sketch's, cut `c` into `count`.
    let counted = |id: &str, c: &Curve, count: usize| {
        let cut_by = |ids: &mut dyn Iterator<Item = &str>| {
            let cutters: Vec<Curve> = ids
                .filter(|o| *o != id)
                .filter_map(|o| Curve::of(curves.get(o)?))
                .collect();
            pieces(c, &cutters.iter().collect::<Vec<_>>()).len() == count
        };
        let listed: HashSet<&str> = p
            .loops
            .iter()
            .chain(p.children.iter().flatten())
            .flat_map(|l| l.pieces.iter())
            .filter_map(|r| r.id.as_deref())
            .collect();
        cut_by(&mut listed.into_iter())
            || cut_by(
                &mut curves
                    .keys()
                    .map(String::as_str)
                    .filter(|o| !construction.contains(*o)),
            )
    };
    // Each loop's records, and its curves, each once, the opened circles
    // whole (with the arc they are now).
    type Record<'a> = (&'a Piece, &'a str, Curve);
    type Taken<'a> = (&'a str, Curve, Option<Curve>);
    let mut loops: Vec<(Vec<Record>, Vec<Taken>)> = Vec::new();
    for l in &p.loops {
        let named: Vec<Record> = l
            .pieces
            .iter()
            .map(|r| {
                let id = r.id.as_deref()?;
                Some((r, id, Curve::of(curves.get(id)?)?))
            })
            .collect::<Option<_>>()?;
        let mut taken: Vec<Taken> = Vec::new();
        for (r, id, c) in &named {
            if taken.iter().any(|(t, ..)| t == id) {
                continue;
            }
            let others: Vec<&Curve> = named
                .iter()
                .filter(|(_, o, _)| o != id)
                .map(|(.., c)| c)
                .collect();
            let g = &curves[*id];
            let whole = (linked.contains(*id)
                && g.geometry_type.as_deref() == Some("Arc3D")
                && pieces(c, &others).len() != r.pieces
                && !(complete && counted(id, c, r.pieces)))
            .then(|| {
                Curve::of(&Geometry {
                    geometry_type: Some("Circle3D".into()),
                    ..g.clone()
                })
            })
            .flatten();
            taken.push(match whole {
                Some(whole) => (*id, whole, Some(c.clone())),
                None => (*id, c.clone(), None),
            });
        }
        loops.push((named, taken));
    }
    if !loops
        .iter()
        .any(|(_, taken)| taken.iter().any(|(.., arc)| arc.is_some()))
    {
        return None;
    }
    let mut all: Vec<Stretch> = Vec::new();
    // The middle of each opening the loops run along (sketch cm).
    let mut openings: Vec<curves::P> = Vec::new();
    for (named, taken) in &loops {
        let mut listed: Vec<Stretch> = Vec::new();
        for (r, id, _) in named {
            let (_, c, arc) = taken.iter().find(|(t, ..)| t == id)?;
            let others: Vec<&Curve> = taken
                .iter()
                .filter(|(o, ..)| o != id)
                .map(|(_, c, _)| c)
                .collect();
            let cuts = pieces(c, &others);
            if cuts.len() != r.pieces {
                return None;
            }
            let &(t0, t1) = cuts.get(r.piece.checked_sub(1)?)?;
            if let Some(arc) = arc {
                // (The opening runs on from the arc's end to its start.)
                let (from, to) = (c.param(arc.point(1.0)), c.param(arc.point(0.0)));
                let middle = from + 0.5 * (to - from).rem_euclid(1.0);
                if (middle - t0).rem_euclid(1.0) < t1 - t0 {
                    openings.push(c.point(middle));
                }
            }
            listed.push((c.clone(), t0, t1));
        }
        if !closes_once(&listed) {
            return None;
        }
        all.extend(listed);
    }
    let found: Vec<usize> = regions
        .iter()
        .enumerate()
        .filter(|(_, r)| {
            r.inside
                .is_some_and(|q| inside(&all, [q[0] / 10.0, q[1] / 10.0]))
                || openings.iter().any(|m| {
                    let m = [10.0 * m[0], 10.0 * m[1]];
                    r.rings.split_first().is_some_and(|(outline, holes)| {
                        in_ring(outline, m) && !holes.iter().any(|h| in_ring(h, m))
                    })
                })
        })
        .map(|(i, _)| i)
        .collect();
    if crate::tracing() {
        eprintln!(
            "import: a profile's linked arcs read as the whole circles its records count: \
             {} openings run through, regions {found:?}",
            openings.len()
        );
    }
    (!found.is_empty()).then_some(found)
}

/// Whether a profile older than its sketch's last edit (a record names a
/// curve the sketch no longer has) encloses no part of any region of the
/// sketch now (mitcad#4983): the box around the curves of the sketch its
/// records name (whole, so that the deleted curves between them are within
/// it however they ran between their ends) meets no region's boundary and
/// lies inside none. False where a region's boundary is not known, or the
/// profile names no curve of the sketch or one the rule does not follow.
fn encloses_no_region(
    p: &Profile,
    curves: &HashMap<String, Geometry>,
    regions: &[RegionView],
) -> bool {
    let records = || p.loops.iter().flat_map(|l| l.pieces.iter());
    let gone = |r: &Piece| r.id.as_deref().is_none_or(|id| !curves.contains_key(id));
    if !records().any(gone) {
        return false;
    }
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for r in records().filter(|r| !gone(r)) {
        let Some(c) =
            r.id.as_deref()
                .and_then(|id| curves.get(id))
                .and_then(Curve::of)
        else {
            return false;
        };
        const SAMPLES: usize = 64;
        for k in 0..=SAMPLES {
            // (Sketch cm to the regions' mm.)
            let q = c.point(k as f64 / SAMPLES as f64);
            for i in 0..2 {
                lo[i] = lo[i].min(10.0 * q[i]);
                hi[i] = hi[i].max(10.0 * q[i]);
            }
        }
    }
    if !(lo[0] <= hi[0] && lo[1] <= hi[1]) {
        return false;
    }
    // Grown by the import's tolerance (mm): a region that only touches the
    // box meets it.
    let grow = 0.01;
    let (lo, hi) = ([lo[0] - grow, lo[1] - grow], [hi[0] + grow, hi[1] + grow]);
    let middle = [0.5 * (lo[0] + hi[0]), 0.5 * (lo[1] + hi[1])];
    regions.iter().all(|r| {
        let Some(outline) = r.rings.first().filter(|o| o.len() > 2) else {
            return false;
        };
        let meets = r.rings.iter().any(|ring| {
            ring.iter()
                .zip(ring.iter().cycle().skip(1))
                .any(|(a, b)| segment_meets_box(*a, *b, lo, hi))
        });
        let holds = in_ring(outline, middle) && !r.rings[1..].iter().any(|h| in_ring(h, middle));
        !meets && !holds
    })
}

/// Whether the segment from `a` to `b` meets the box from `lo` to `hi`
/// (clipped to it, Liang-Barsky).
fn segment_meets_box(a: [f64; 2], b: [f64; 2], lo: [f64; 2], hi: [f64; 2]) -> bool {
    let d = [b[0] - a[0], b[1] - a[1]];
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for k in 0..2 {
        for (p, q) in [(-d[k], a[k] - lo[k]), (d[k], hi[k] - a[k])] {
            if p.abs() < 1e-15 {
                if q < 0.0 {
                    return false;
                }
                continue;
            }
            let r = q / p;
            if p < 0.0 {
                t0 = t0.max(r);
            } else {
                t1 = t1.min(r);
            }
            if t0 > t1 {
                return false;
            }
        }
    }
    true
}

/// Whether `p` lies inside the closed polygon `ring` (even-odd).
fn in_ring(ring: &[[f64; 2]], p: [f64; 2]) -> bool {
    let mut inside = false;
    for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1])
        {
            inside = !inside;
        }
    }
    inside
}

/// The pieces with each that lies on an earlier one (the same ends, either
/// way round, and the same middle) left out.
fn once(pieces: Vec<(Curve, f64, f64)>) -> Vec<(Curve, f64, f64)> {
    let tol = 5.0 * curves::TOL;
    let near = |a: curves::P, b: curves::P| (a[0] - b[0]).hypot(a[1] - b[1]) <= tol;
    let mut out: Vec<(Curve, f64, f64)> = Vec::new();
    for (c, t0, t1) in pieces {
        let (s, e, m) = (c.point(t0), c.point(t1), c.point(0.5 * (t0 + t1)));
        let same = out.iter().any(|(o, u0, u1)| {
            let (os, oe, om) = (o.point(*u0), o.point(*u1), o.point(0.5 * (u0 + u1)));
            near(m, om) && ((near(s, os) && near(e, oe)) || (near(s, oe) && near(e, os)))
        });
        if !same {
            out.push((c, t0, t1));
        }
    }
    out
}

/// The regions whose outer loops share most curves with the profile's
/// outer loops (its children's, where it has any).
fn by_curves(p: &Profile, regions: &[RegionView]) -> Vec<usize> {
    let key = |r: &Piece| match &r.id {
        Some(id) => id.clone(),
        None => format!("{}:{}", r.key.0, r.key.1),
    };
    let sets: Vec<Option<HashSet<&str>>> = regions
        .iter()
        .map(|r| {
            r.outer
                .as_ref()
                .map(|o| o.iter().map(String::as_str).collect())
        })
        .collect();
    let groups: Vec<&Vec<Loop>> = if p.children.is_empty() {
        vec![&p.loops]
    } else {
        p.children.iter().collect()
    };
    let mut out = BTreeSet::new();
    for l in groups.into_iter().flatten().filter(|l| l.outer) {
        let listed: HashSet<String> = l.pieces.iter().map(key).collect();
        let mut best = 0.0;
        let mut chosen: Vec<usize> = Vec::new();
        for (i, set) in sets.iter().enumerate() {
            let Some(set) = set else { continue };
            let common = set.iter().filter(|c| listed.contains(**c)).count();
            let union = listed.len() + set.len() - common;
            let j = if union == 0 {
                0.0
            } else {
                common as f64 / union as f64
            };
            if j > best + 1e-9 {
                best = j;
                chosen = vec![i];
            } else if (j - best).abs() <= 1e-9 && j > 0.0 {
                chosen.push(i);
            }
        }
        if best >= 0.5 {
            out.insert(chosen[0]);
            // Tied regions of other curves too; of the same curves (the
            // halves of a disc cut by its diameter) the first.
            let distinct: HashSet<Vec<&str>> = chosen
                .iter()
                .filter_map(|&i| {
                    let mut v: Vec<&str> = sets[i].as_ref()?.iter().copied().collect();
                    v.sort_unstable();
                    Some(v)
                })
                .collect();
            if distinct.len() > 1 {
                out.extend(chosen);
            }
        } else if regions.len() == 1 {
            out.insert(0);
        }
    }
    out.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn line(s: [f64; 2], e: [f64; 2]) -> Geometry {
        Geometry {
            geometry_type: Some("Line3D".into()),
            start_point: Some([s[0], s[1], 0.0]),
            end_point: Some([e[0], e[1], 0.0]),
            ..Geometry::default()
        }
    }

    fn circle(c: [f64; 2], r: f64) -> Geometry {
        Geometry {
            geometry_type: Some("Circle3D".into()),
            center: Some([c[0], c[1], 0.0]),
            radius: Some(r),
            normal: Some([0.0, 0.0, 1.0]),
            ..Geometry::default()
        }
    }

    fn rec_n(id: &str, piece: u64, pieces: u64) -> Value {
        json!({"id": id, "primary": 1, "secondary": 0, "piece": piece, "pieces": pieces})
    }

    fn rec(id: &str, piece: u64) -> Value {
        json!({"id": id, "primary": 1, "secondary": 0, "piece": piece, "pieces": 1})
    }

    /// A square of 4 cm with a circle of radius 1 cm in its middle and a
    /// diagonal line through the circle: regions are the square's two
    /// triangles less the circle, and the circle's two halves.
    fn sketch() -> (HashMap<String, Geometry>, Vec<RegionView>) {
        let curves = HashMap::from([
            ("c0".to_owned(), line([0.0, 0.0], [4.0, 0.0])),
            ("c1".to_owned(), line([4.0, 0.0], [4.0, 4.0])),
            ("c2".to_owned(), line([4.0, 4.0], [0.0, 4.0])),
            ("c3".to_owned(), line([0.0, 4.0], [0.0, 0.0])),
            ("c4".to_owned(), circle([2.0, 2.0], 1.0)),
            ("c5".to_owned(), line([0.0, 0.0], [4.0, 4.0])),
        ]);
        let region = |x: f64, y: f64, outer: &[&str]| RegionView {
            inside: Some([x * 10.0, y * 10.0]),
            outer: Some(outer.iter().map(|s| s.to_string()).collect()),
            rings: Vec::new(),
        };
        let regions = vec![
            region(3.5, 0.5, &["c0", "c1", "c5", "c4"]),
            region(0.5, 3.5, &["c2", "c3", "c5", "c4"]),
            region(2.5, 1.8, &["c4", "c5"]),
            region(1.5, 2.2, &["c4", "c5"]),
        ];
        (curves, regions)
    }

    /// mitcad#3766: a square's profile whose top line the sketch shortened
    /// after it was made, leaving a gap at its left end. A region outside
    /// the square, whose ray crossed the left side and left through the
    /// gap, was taken for inside; the gap closed with a line, only the
    /// square's inside is selected.
    #[test]
    fn a_loop_whose_curve_was_shortened_since_selects_only_its_inside() {
        let curves = HashMap::from([
            ("c0".to_owned(), line([0.0, 0.0], [4.0, 0.0])),
            ("c1".to_owned(), line([4.0, 0.0], [4.0, 4.0])),
            ("c2".to_owned(), line([4.0, 4.0], [1.0, 4.0])),
            ("c3".to_owned(), line([0.0, 4.0], [0.0, 0.0])),
        ]);
        let region = |x: f64, y: f64| RegionView {
            inside: Some([x * 10.0, y * 10.0]),
            outer: None,
            rings: Vec::new(),
        };
        let regions = vec![region(2.0, 2.0), region(-1.0, 2.0)];
        let loops = json!([{"loops": [{"outer": true, "curves": [
            rec("c0", 1), rec("c1", 1), rec("c2", 1), rec("c3", 1)]}], "children": []}]);
        assert_eq!(mapped(&loops, &curves, &regions), Some((vec![0], true)));
    }

    /// mitcad#2930: a profile of the `.sldprt` import names its curves
    /// whole (one piece each), also a line from the square's bottom side
    /// into it, which cuts the bottom side into two pieces the file does
    /// not count. The pieces do not close, but no curve was shortened: the
    /// line's end and the square's corner are no gap. A line closing them
    /// (mitcad#3766) crossed the ray of the square's region and dropped it.
    #[test]
    fn a_loop_of_whole_curves_cut_by_one_another_is_not_closed_with_lines() {
        let curves = HashMap::from([
            ("c0".to_owned(), line([0.0, 0.0], [4.0, 0.0])),
            ("c1".to_owned(), line([4.0, 0.0], [4.0, 4.0])),
            ("c2".to_owned(), line([4.0, 4.0], [0.0, 4.0])),
            ("c3".to_owned(), line([0.0, 4.0], [0.0, 0.0])),
            ("c5".to_owned(), line([2.0, 0.0], [2.0, 3.0])),
        ]);
        let region = |x: f64, y: f64| RegionView {
            inside: Some([x * 10.0, y * 10.0]),
            outer: None,
            rings: Vec::new(),
        };
        // The square (the line ending in it does not split it), and a
        // region outside it.
        let regions = vec![region(3.0, 1.0), region(-1.0, 2.0)];
        let loops = json!([{"loops": [{"outer": true, "curves": [
            rec("c0", 1), rec("c1", 1), rec("c2", 1), rec("c3", 1), rec("c5", 1)]}],
            "children": []}]);
        assert_eq!(mapped(&loops, &curves, &regions), Some((vec![0], true)));
        assert!(!opened(&loops, &curves, &HashSet::new(), &HashSet::new()));
    }

    /// mitcad#5112: a loop of curves the sketch still has, whose chord was
    /// shortened after the item was made, no longer closes; the same loop
    /// with its whole chord closes, a gap within the import's tolerance is
    /// the curves' noise, and a loop that lost a curve is told by that
    /// curve ([`stale_curves`]), not so.
    #[test]
    fn a_loop_whose_curves_are_all_there_but_no_longer_meet_is_opened() {
        // The square's top line from its right end to `x` (cm).
        let to = |x: f64| {
            HashMap::from([
                ("c0".to_owned(), line([0.0, 0.0], [4.0, 0.0])),
                ("c1".to_owned(), line([4.0, 0.0], [4.0, 4.0])),
                ("c2".to_owned(), line([4.0, 4.0], [x, 4.0])),
                ("c3".to_owned(), line([0.0, 4.0], [0.0, 0.0])),
                ("c4".to_owned(), circle([2.0, 2.0], 1.0)),
            ])
        };
        let of = |curves: Value| {
            json!([{"loops": [{"outer": true, "curves": curves},
                              {"outer": false, "curves": [rec("c4", 1)]}], "children": []}])
        };
        let whole = of(json!([
            rec("c0", 1),
            rec("c1", 1),
            rec("c2", 1),
            rec("c3", 1)
        ]));
        let reads = |loops: &Value, x: f64| opened(loops, &to(x), &HashSet::new(), &HashSet::new());
        assert!(reads(&whole, 1.0));
        assert!(!reads(&whole, 0.0));
        // 0.005 mm, within the default tolerance of 0.01 mm.
        assert!(!reads(&whole, 0.0005));
        let gone = json!({"primary": 9, "secondary": 0, "piece": 1, "pieces": 1});
        let lost = of(json!([rec("c0", 1), rec("c1", 1), gone, rec("c3", 1)]));
        assert!(!reads(&lost, 1.0));
        assert!(!opened(
            &json!([]),
            &to(1.0),
            &HashSet::new(),
            &HashSet::new()
        ));
    }

    /// mitcad#4016: a loop around a slot also names the middle piece (2 of
    /// 3) of a projected edge that ran along the slot's side when the
    /// profile was made; the model changed after, and the edge now ends
    /// short of the slot, with no piece 2. Its whole curve, taken for the
    /// piece, kept the loop from closing and selected every region; left
    /// out, the loop's own curves close and select the square's regions
    /// exactly.
    #[test]
    fn a_piece_its_curve_no_longer_has_is_left_out_where_the_loop_closes() {
        let (mut curves, regions) = sketch();
        // Along the square's right side, below it.
        curves.insert("c6".to_owned(), line([4.0, -3.0], [4.0, -1.0]));
        let loops = json!([{"loops": [
            {"outer": true, "curves": [rec("c0", 1), rec("c1", 1), rec_n("c6", 2, 3),
                                       rec("c2", 1), rec("c3", 1)]},
            {"outer": false, "curves": [rec("c4", 1)]}], "children": []}]);
        assert_eq!(mapped(&loops, &curves, &regions), Some((vec![0, 1], true)));
        // Without the side it ran along the loop does not close: the whole
        // curve stands in, and nothing it selects is exact. (The side is
        // gone from the sketch too: a gap along a curve of the sketch closes
        // a loop whose records walk their pieces end to end, mitcad#5027.)
        let open = json!([{"loops": [
            {"outer": true, "curves": [rec("c0", 1), rec_n("c6", 2, 3), rec("c2", 1),
                                       rec("c3", 1)]},
            {"outer": false, "curves": [rec("c4", 1)]}], "children": []}]);
        curves.remove("c1");
        assert!(!mapped(&open, &curves, &regions).is_some_and(|(_, exact)| exact));
        // (No record of a deleted curve: not inferred either, mitcad#4267.)
        assert_ne!(mapped_inferred(&open, &curves, &regions), Some(true));
    }

    /// mitcad#4267: a plate's profile made before its outline was widened
    /// (the reported metal case's first base face): its outer loop names the
    /// top and bottom lines and two side lines the sketch no longer has, its
    /// holes four circles. The two lines alone left the loop open, and a
    /// ray from the disc in the hole near the right end left past the top
    /// line's end: the disc was taken for material. Closed with lines
    /// where the side lines were, only the plate is selected (not exactly:
    /// two records name no curve).
    #[test]
    fn a_loop_open_without_its_deleted_curves_is_closed_with_lines() {
        let curves = HashMap::from([
            ("c0".to_owned(), line([-8.1, 3.6], [8.1, 3.6])),
            ("c1".to_owned(), line([8.1, -3.6], [-8.1, -3.6])),
            ("c4".to_owned(), circle([-7.6, 3.1], 0.165)),
            ("c5".to_owned(), circle([-7.493, -3.025], 0.165)),
            ("c6".to_owned(), circle([7.495, -2.898], 0.165)),
            ("c7".to_owned(), circle([7.6, 3.1], 0.165)),
            ("c8".to_owned(), line([-8.1, -3.6], [-8.35, -3.6])),
            ("c9".to_owned(), line([-8.35, -3.6], [-8.35, 3.6])),
            ("c10".to_owned(), line([-8.35, 3.6], [-8.1, 3.6])),
            ("c11".to_owned(), line([8.1, -3.6], [8.35, -3.6])),
            ("c12".to_owned(), line([8.35, -3.6], [8.35, 3.6])),
            ("c13".to_owned(), line([8.35, 3.6], [8.1, 3.6])),
        ]);
        let region = |x: f64, y: f64| RegionView {
            inside: Some([x * 10.0, y * 10.0]),
            outer: None,
            rings: Vec::new(),
        };
        // The plate (a point near its right end), then the discs.
        let regions = vec![
            region(8.0, 0.0),
            region(-7.6, 3.1),
            region(-7.493, -3.025),
            region(7.495, -2.898),
            region(7.6, 3.1),
        ];
        let gone =
            |primary: u64| json!({"primary": primary, "secondary": 0, "piece": 1, "pieces": 1});
        let loops = json!([{"loops": [
            {"outer": true, "curves": [gone(108), rec("c1", 1), rec("c0", 1), gone(106)]},
            {"outer": false, "curves": [rec("c6", 1)]},
            {"outer": false, "curves": [rec("c7", 1)]},
            {"outer": false, "curves": [rec("c5", 1)]},
            {"outer": false, "curves": [rec("c4", 1)]}], "children": []}]);
        let (found, exact) = mapped(&loops, &curves, &regions).expect("selects");
        assert!(!exact);
        assert_eq!(found, vec![0]);
        // Not exact, but inferred: the item's inputs count as inferred, not
        // unknown (an extrusion's profile of the same kind, whose curve the
        // deleted curves had cut in two, came in parametric with its inputs
        // unknown).
        assert_eq!(mapped_inferred(&loops, &curves, &regions), Some(true));
    }

    /// mitcad#4545: a square's profile made before a line along its right
    /// side (c7) was lengthened past both ends of that side: the file
    /// numbers c7 as cut into 2 pieces and the right side (c1) as cut into
    /// 2, where the sketch now cuts c7 into 3 (its two ends stick out of
    /// the square) and c1 not at all. A line along the top (c8) overlaps
    /// it, and the loop lists their shared stretch twice. Every reading of
    /// the two disagreeing records that closes the loop selects the
    /// square's inside: exact. Without the left side no reading closes,
    /// and the selection is not exact.
    #[test]
    fn records_numbered_before_a_line_was_lengthened_select_exactly() {
        let curves = HashMap::from([
            ("c0".to_owned(), line([0.0, 0.0], [4.0, 0.0])),
            ("c1".to_owned(), line([4.0, 0.0], [4.0, 4.0])),
            ("c2".to_owned(), line([4.0, 4.0], [0.0, 4.0])),
            ("c3".to_owned(), line([0.0, 4.0], [0.0, 0.0])),
            ("c7".to_owned(), line([4.0, 5.0], [4.0, -1.0])),
            ("c8".to_owned(), line([5.0, 4.0], [1.0, 4.0])),
        ]);
        let region = |x: f64, y: f64| RegionView {
            inside: Some([x * 10.0, y * 10.0]),
            outer: None,
            rings: Vec::new(),
        };
        let regions = vec![region(2.0, 2.0), region(-1.0, 2.0), region(4.5, 2.0)];
        let loops = json!([{"loops": [{"outer": true, "curves": [
            rec("c0", 1), rec_n("c7", 1, 2), rec_n("c1", 2, 2), rec_n("c1", 1, 2),
            rec_n("c2", 1, 2), rec_n("c8", 2, 2), rec_n("c2", 2, 2), rec("c3", 1)]}],
            "children": []}]);
        assert_eq!(mapped(&loops, &curves, &regions), Some((vec![0], true)));
        // (The left side gone from the sketch too: a gap along a curve of
        // the sketch closes a loop whose records walk their pieces end to
        // end, mitcad#5027.)
        let open = json!([{"loops": [{"outer": true, "curves": [
            rec("c0", 1), rec_n("c7", 1, 2), rec_n("c1", 2, 2), rec_n("c1", 1, 2),
            rec_n("c2", 1, 2), rec_n("c8", 2, 2), rec_n("c2", 2, 2)]}], "children": []}]);
        let mut curves = curves;
        curves.remove("c3");
        assert!(!mapped(&open, &curves, &regions).is_some_and(|(_, exact)| exact));
    }

    /// mitcad#4267: a square's profile made before its left side was
    /// deleted, which also cut the top line in two (the loop names piece 2
    /// of 2 of it, which the top line no longer has): the whole top line
    /// stands in, the gap is closed with a line where the side was, and
    /// the selection is the square's inside, inferred (a join of this kind
    /// came in parametric with its inputs neither read nor inferred).
    #[test]
    fn a_loop_cut_by_its_deleted_curve_is_inferred() {
        let curves = HashMap::from([
            ("c0".to_owned(), line([0.0, 0.0], [4.0, 0.0])),
            ("c1".to_owned(), line([4.0, 0.0], [4.0, 4.0])),
            ("c2".to_owned(), line([4.0, 4.0], [0.0, 4.0])),
        ]);
        let region = |x: f64, y: f64| RegionView {
            inside: Some([x * 10.0, y * 10.0]),
            outer: None,
            rings: Vec::new(),
        };
        let regions = vec![region(2.0, 2.0), region(-1.0, 2.0)];
        let gone = json!({"primary": 9, "secondary": 0, "piece": 1, "pieces": 1});
        let loops = json!([{"loops": [{"outer": true, "curves": [
            gone, rec("c0", 1), rec("c1", 1), rec_n("c2", 2, 2)]}], "children": []}]);
        assert_eq!(mapped(&loops, &curves, &regions), Some((vec![0], false)));
        assert_eq!(mapped_inferred(&loops, &curves, &regions), Some(true));
    }

    /// mitcad#5083: a cap of a strip 0.4 cm long and a quarter disc of
    /// 0.2 cm, whose arc the sketch drew anew after the extrusion was made
    /// (the strip lengthened): the loop's record of the arc names no curve
    /// of the sketch, and the wall's line is cut in two by the strip's end,
    /// so the decoder's mapping by the loop's ends, which takes whole
    /// curves only, gave it none. The new arc is the one curve from one
    /// loose end of the loop's other pieces to the other: it stands in, and
    /// the selection is exact. With a second curve between the same ends
    /// (an arc bowed the other way), the gap is closed with a line, and the
    /// selection is not exact.
    #[test]
    fn a_loop_whose_arc_was_drawn_again_takes_the_one_curve_across_its_gap() {
        let arc = Geometry {
            geometry_type: Some("Arc3D".into()),
            center: Some([1.24, -2.6, 0.0]),
            radius: Some(0.2),
            normal: Some([0.0, 0.0, 1.0]),
            reference_vector: Some([0.0, -1.0, 0.0]),
            start_angle: Some(0.0),
            end_angle: Some(std::f64::consts::FRAC_PI_2),
            ..Geometry::default()
        };
        let mut curves = HashMap::from([
            // The wall, from its top down to the arc.
            ("c0".to_owned(), line([1.44, 2.526], [1.44, -2.6])),
            ("c1".to_owned(), line([1.24, -2.2], [1.24, 2.526])),
            ("c2".to_owned(), line([1.44, 2.526], [1.24, 2.526])),
            ("c19".to_owned(), line([1.24, -2.8], [1.24, -2.2])),
            ("c20".to_owned(), line([1.24, -2.2], [1.44, -2.2])),
            ("c23".to_owned(), arc),
        ]);
        let region = |x: f64, y: f64| RegionView {
            inside: Some([x * 10.0, y * 10.0]),
            outer: None,
            rings: Vec::new(),
        };
        // The cap, the strip above it, and outside.
        let regions = vec![region(1.34, -2.4), region(1.34, 0.0), region(1.6, -2.4)];
        let gone = json!({"primary": 998, "secondary": 0, "piece": 1, "pieces": 1});
        let loops = json!([{"loops": [{"outer": true, "curves": [
            gone, rec_n("c0", 2, 2), rec("c20", 1), rec("c19", 1)]}], "children": []}]);
        assert_eq!(mapped(&loops, &curves, &regions), Some((vec![0], true)));
        assert_eq!(mapped_inferred(&loops, &curves, &regions), Some(false));
        // A second arc between the same ends, bowed the other way: two
        // curves cross the gap, neither stands in. (Not a chord: a line
        // closing the gap along a line of the sketch keeps the selection
        // exact, mitcad#4920.) The lens between the arcs is a region of its
        // own then.
        curves.insert(
            "c9".to_owned(),
            Geometry {
                geometry_type: Some("Arc3D".into()),
                center: Some([1.44, -2.8, 0.0]),
                radius: Some(0.2),
                normal: Some([0.0, 0.0, 1.0]),
                reference_vector: Some([0.0, 1.0, 0.0]),
                start_angle: Some(0.0),
                end_angle: Some(std::f64::consts::FRAC_PI_2),
                ..Geometry::default()
            },
        );
        let regions = vec![
            region(1.34, -2.4),
            region(1.34, 0.0),
            region(1.6, -2.4),
            region(1.37, -2.72),
        ];
        let (found, exact) = mapped(&loops, &curves, &regions).expect("selects");
        assert!(!exact);
        assert_eq!(found, vec![0]);
    }

    /// mitcad#4220: a band 0.2 cm wide inside a square of 4 cm (the
    /// square's sides and their offset inwards), whose top and left sides
    /// the sketch no longer has on either loop (the offset now made of
    /// two sides only, the other two sides' curves made again under new
    /// ids). What is left of each loop is one open chain; joined at their
    /// ends they bound the band's bottom and right legs, which are selected
    /// exactly. The outer loop walks counter-clockwise, the hole clockwise
    /// (its records reversed).
    #[test]
    fn a_band_whose_loops_lost_the_same_sides_is_closed_at_its_ends() {
        let curves = HashMap::from([
            ("c0".to_owned(), line([0.0, 0.0], [4.0, 0.0])),
            ("c1".to_owned(), line([4.0, 0.0], [4.0, 4.0])),
            ("c2".to_owned(), line([0.2, 0.2], [3.8, 0.2])),
            ("c3".to_owned(), line([3.8, 0.2], [3.8, 3.8])),
            ("c4".to_owned(), line([3.8, 3.8], [0.2, 3.8])),
            ("c5".to_owned(), line([0.2, 3.8], [0.2, 0.2])),
        ]);
        let region = |x: f64, y: f64| RegionView {
            inside: Some([x * 10.0, y * 10.0]),
            outer: None,
            rings: Vec::new(),
        };
        // The bottom leg, the right leg, the inner square, outside the
        // square, where the top leg was, and the bottom leg's end beside
        // the join.
        let regions = vec![
            region(2.0, 0.1),
            region(3.9, 2.0),
            region(2.0, 2.0),
            region(2.0, -1.0),
            region(2.0, 3.9),
            region(0.15, 0.1),
        ];
        let gone = |primary: u64| json!({"primary": primary, "secondary": 0, "piece": 1, "pieces": 1, "reversed": false});
        let hole = |id: &str| {
            json!({"id": id, "primary": 1, "secondary": 0, "piece": 1, "pieces": 1,
                   "reversed": true})
        };
        // The records not in the loop's order, as the file lists them.
        let band = json!([{"loops": [
            {"outer": true, "curves": [gone(7), gone(8), rec("c1", 1), rec("c0", 1)]},
            {"outer": false, "curves": [hole("c3"), gone(9), gone(10), hole("c2")]}],
            "children": []}]);
        assert_eq!(
            mapped(&band, &curves, &regions),
            Some((vec![0, 1, 5], true))
        );
        // A hole that lost its other two sides would join into a loop
        // walking it the wrong way round: not joined, not exact.
        let opposite = json!([{"loops": [
            {"outer": true, "curves": [gone(7), gone(8), rec("c1", 1), rec("c0", 1)]},
            {"outer": false, "curves": [hole("c4"), hole("c5"), gone(9), gone(10)]}],
            "children": []}]);
        assert!(!mapped(&opposite, &curves, &regions).is_some_and(|(_, exact)| exact));
        // One loop alone that lost curves still does not close.
        let alone = json!([{"loops": [
            {"outer": true, "curves": [gone(7), gone(8), rec("c1", 1), rec("c0", 1)]}],
            "children": []}]);
        assert!(!mapped(&alone, &curves, &regions).is_some_and(|(_, exact)| exact));
    }

    /// mitcad#4220: a join that would cross a curve of the profile is no
    /// side of the band; the loops are not joined.
    #[test]
    fn open_loops_are_not_joined_across_a_curve_of_the_profile() {
        let chain =
            |pieces: &[([f64; 2], [f64; 2])]| -> Vec<(curves::P, curves::P)> { pieces.to_vec() };
        let piece = |s: [f64; 2], e: [f64; 2]| (Curve::of(&line(s, e)).unwrap(), 0.0, 1.0);
        let outer = chain(&[([0.0, 0.0], [4.0, 0.0]), ([4.0, 0.0], [4.0, 4.0])]);
        let inner = chain(&[([3.8, 3.8], [3.8, 0.2]), ([3.8, 0.2], [0.2, 0.2])]);
        let mut listed = vec![
            piece([0.0, 0.0], [4.0, 0.0]),
            piece([4.0, 0.0], [4.0, 4.0]),
            piece([3.8, 3.8], [3.8, 0.2]),
            piece([3.8, 0.2], [0.2, 0.2]),
        ];
        let lines = joins(&[outer.clone(), inner.clone()], &listed).unwrap();
        assert_eq!(lines.len(), 2);
        // A hole's circle of the same profile across the join at the
        // square's corner.
        listed.push((Curve::of(&circle([0.1, 0.1], 0.05)).unwrap(), 0.0, 1.0));
        assert_eq!(joins(&[outer.clone(), inner], &listed), None);
        // A chain walked against itself is no chain.
        let turned = chain(&[([3.8, 0.2], [3.8, 3.8]), ([3.8, 0.2], [0.2, 0.2])]);
        assert_eq!(joins(&[outer, turned], &listed[..4]), None);
    }

    #[test]
    fn pieces_follow_the_curve() {
        let c = Curve::of(&circle([0.0, 0.0], 1.0)).unwrap();
        let l = Curve::of(&line([-2.0, 0.5], [2.0, 0.5])).unwrap();
        let p = pieces(&c, &[&l]);
        // Cut at 30° and 150°: the piece holding 0° (from 150° round) first.
        assert_eq!(p.len(), 2);
        assert!((p[0].0 - 5.0 / 12.0).abs() < 1e-9 && (p[0].1 - 13.0 / 12.0).abs() < 1e-9);
        assert!((p[1].0 - 1.0 / 12.0).abs() < 1e-9 && (p[1].1 - 5.0 / 12.0).abs() < 1e-9);
        let q = pieces(&l, &[&c]);
        assert_eq!(q.len(), 3);
        assert!((q[1].0 - (2.0 - 3f64.sqrt() / 2.0) / 4.0).abs() < 1e-9);
    }

    #[test]
    fn a_face_selects_the_regions_inside_it() {
        let (curves, regions) = sketch();
        // The square less the circle: the two triangles' material, cut by
        // nothing inside the square (the diagonal is not in the loop).
        let square = json!([{"loops": [
            {"outer": true, "curves": [rec("c0", 1), rec("c1", 1), rec("c2", 1), rec("c3", 1)]},
            {"outer": false, "curves": [rec("c4", 1)]}], "children": []}]);
        assert_eq!(mapped_regions(&square, &curves, &regions), Some(vec![0, 1]));
        // The circle's lower right half: piece 1 of the circle cut by the
        // diagonal (from 225° round to 45°) and the diagonal's middle piece.
        let half = json!([{"loops": [
            {"outer": true, "curves": [rec("c4", 1), rec("c5", 2)]}], "children": []}]);
        assert_eq!(mapped_regions(&half, &curves, &regions), Some(vec![2]));
        // The whole circle and the square without its hole: everything.
        let all = json!([{"loops": [{"outer": true, "curves": [rec("c4", 1)]}], "children": []},
            {"loops": [{"outer": true,
                        "curves": [rec("c0", 1), rec("c1", 1), rec("c2", 1), rec("c3", 1)]}],
             "children": []}]);
        assert_eq!(
            mapped_regions(&all, &curves, &regions),
            Some(vec![0, 1, 2, 3])
        );
        // Every record found in the sketch: exact (mitcad#186).
        for loops in [&square, &half, &all] {
            assert!(mapped(loops, &curves, &regions).unwrap().1);
        }
        // A record naming a curve the sketch no longer has is left out
        // where the loop's other curves close up without it (the square):
        // exact. Where they do not (the square's three sides), the gap is
        // closed with a line: along the side the sketch has there (the
        // deleted curve made again under a new id, mitcad#4920) the
        // selection stays exact, along no curve of the sketch it is
        // inexact. Where a record names a piece the curve does not have,
        // the selection is inexact.
        let stale = json!([{"loops": [
            {"outer": true, "curves": [rec("c0", 1), rec("c1", 1), rec("c2", 1), rec("c3", 1),
                                       rec("c9", 1)]},
            {"outer": false, "curves": [rec("c4", 1)]}], "children": []}]);
        let (found, exact) = mapped(&stale, &curves, &regions).unwrap();
        assert_eq!(found, vec![0, 1]);
        assert!(exact);
        let open = json!([{"loops": [
            {"outer": true, "curves": [rec("c0", 1), rec("c1", 1), rec("c2", 1), rec("c9", 1)]},
            {"outer": false, "curves": [rec("c4", 1)]}], "children": []}]);
        assert!(mapped(&open, &curves, &regions).unwrap().1);
        let mut moved = curves.clone();
        moved.insert("c3".to_owned(), line([-1.0, 4.0], [-1.0, 0.0]));
        assert!(!mapped(&open, &moved, &regions).unwrap().1);
        let beyond = json!([{"loops": [
            {"outer": true, "curves": [rec("c4", 1), rec("c5", 7)]}], "children": []}]);
        assert!(!mapped(&beyond, &curves, &regions).unwrap().1);
        // A hole whose curves are all gone is dropped: the square's
        // regions, the circle's too, are inside the profile, exactly. A
        // hole of a curve the sketch has and one it does not is the
        // circle, which closes alone; an outer loop that lost a curve of
        // its square does not close by its records.
        let no_curve = json!({"primary": 9, "secondary": 0, "piece": 1, "pieces": 1});
        let outer = json!({"outer": true,
            "curves": [rec("c0", 1), rec("c1", 1), rec("c2", 1), rec("c3", 1)]});
        let gone = json!([{"loops": [outer.clone(),
            {"outer": false, "curves": [no_curve.clone()]}], "children": []}]);
        let (found, exact) = mapped(&gone, &curves, &regions).unwrap();
        assert_eq!(found, vec![0, 1, 2, 3]);
        assert!(exact);
        let partly = json!([{"loops": [outer.clone(),
            {"outer": false, "curves": [rec("c4", 1), no_curve.clone()]}], "children": []}]);
        let (found, exact) = mapped(&partly, &curves, &regions).unwrap();
        assert_eq!(found, vec![0, 1]);
        assert!(exact);
        let lost = json!([{"loops": [
            {"outer": true, "curves": [rec("c0", 1), rec("c1", 1), rec("c2", 1), no_curve]}],
            "children": []}]);
        // Its gap lies along the side the sketch has there (mitcad#4920):
        // exact; with that side moved off the gap, inexact.
        assert_eq!(
            mapped(&lost, &curves, &regions).map(|(_, exact)| exact),
            Some(true)
        );
        assert!(mapped(&lost, &moved, &regions).is_none_or(|(_, exact)| !exact));
    }

    #[test]
    fn a_profile_whose_curves_are_all_gone_counts_them() {
        let gone =
            |primary: u64| json!({"primary": primary, "secondary": 0, "piece": 1, "pieces": 1});
        let one = json!([{"loops": [{"outer": true, "curves": [gone(136)]}], "children": []}]);
        assert_eq!(gone_curves(&one), Some(1));
        let two = json!([{"loops": [{"outer": true, "curves": [gone(7), gone(8), gone(7)]}],
                          "children": []}]);
        assert_eq!(gone_curves(&two), Some(2));
        // A record of a curve the sketch has: not gone.
        let kept = json!([{"loops": [{"outer": true, "curves": [
            {"id": "c0", "primary": 1, "secondary": 0, "piece": 1, "pieces": 1}, gone(9)]}],
            "children": []}]);
        assert_eq!(gone_curves(&kept), None);
        assert_eq!(gone_curves(&json!([])), None);
    }

    #[test]
    fn the_curves_a_profile_names_that_its_sketch_no_longer_has_are_counted() {
        // mitcad#4649: each curve once by its ids in the file, gone or not,
        // over the loops and the children's loops.
        let gone =
            |primary: u64| json!({"primary": primary, "secondary": 0, "piece": 1, "pieces": 1});
        let kept = |id: &str, primary: u64| json!({"id": id, "primary": primary, "secondary": 0, "piece": 1, "pieces": 1});
        let one = json!([{"loops": [{"outer": true, "curves": [gone(228)]}], "children": []}]);
        assert_eq!(stale_curves(&one), Some((1, 1)));
        let some = json!([{"loops": [{"outer": true, "curves": [
            kept("c0", 1), gone(7), kept("c1", 2), gone(7)]}],
            "children": [[{"outer": true, "curves": [kept("c2", 3), gone(8)]}]]}]);
        assert_eq!(stale_curves(&some), Some((2, 5)));
        let none = json!([{"loops": [{"outer": true, "curves": [kept("c0", 1), kept("c1", 2)]}],
                           "children": []}]);
        assert_eq!(stale_curves(&none), None);
        assert_eq!(stale_curves(&json!([])), None);
        assert_eq!(stale_curves(&json!({"loops": 1})), None);
    }

    /// mitcad#4125: an extrusion of two profiles, the second one record of
    /// a closed curve the sketch no longer has (no curve id: deleted after
    /// the extrusion was made). The lost profile selects nothing; the first
    /// profile's regions are the selection, exactly, as they are without
    /// it.
    #[test]
    fn a_lost_profile_beside_others_is_left_out_exactly() {
        let (curves, regions) = sketch();
        let gone = json!({"primary": 656, "secondary": 0, "piece": 1, "pieces": 1});
        let square = json!({"loops": [
            {"outer": true, "curves": [rec("c0", 1), rec("c1", 1), rec("c2", 1), rec("c3", 1)]},
            {"outer": false, "curves": [rec("c4", 1)]}], "children": []});
        let lost = json!({"loops": [{"outer": true, "curves": [gone]}], "children": []});
        let alone = mapped(&json!([square.clone()]), &curves, &regions);
        assert_eq!(alone, Some((vec![0, 1], true)));
        let both = json!([square.clone(), lost.clone()]);
        assert_eq!(mapped(&both, &curves, &regions), alone);
        assert_eq!(mapped_inferred(&both, &curves, &regions), Some(false));
        // In either order.
        let both = json!([lost.clone(), square]);
        assert_eq!(mapped(&both, &curves, &regions), alone);
        // A lost profile alone is not left out (mitcad#379 counts it): it
        // reads nothing exactly.
        let only = json!([lost]);
        assert!(mapped(&only, &curves, &regions).is_none_or(|(_, exact)| !exact));
    }

    #[test]
    fn a_sketch_of_one_region_selects_it_whatever_the_records_say() {
        // A profile older than the sketch's last edit: its records name
        // curves the sketch no longer has. The one region is the choice.
        let region = |outer: &[&str]| RegionView {
            inside: Some([0.0, 0.0]),
            outer: Some(outer.iter().map(|s| s.to_string()).collect()),
            rings: Vec::new(),
        };
        let curves = HashMap::from([("c0".to_owned(), circle([0.0, 0.0], 1.0))]);
        let gone =
            |primary: u64| json!({"primary": primary, "secondary": 0, "piece": 1, "pieces": 1});
        let stale = json!([{"loops": [{"outer": true, "curves": [gone(7), gone(8)]}],
                            "children": []}]);
        assert_eq!(
            mapped(&stale, &curves, &[region(&["c0"])]),
            Some((vec![0], true))
        );
        // Two regions: nothing says which; not exact.
        let two = [region(&["c0"]), region(&["c0"])];
        assert!(mapped(&stale, &curves, &two).is_none_or(|(_, exact)| !exact));
    }

    #[test]
    fn without_geometry_the_curves_decide() {
        let (mut curves, regions) = sketch();
        // A spline stands in for the circle: the rule by geometry does not
        // apply, the outer loop's curves select the triangle.
        curves.insert(
            "c4".into(),
            Geometry {
                geometry_type: Some("NurbsCurve3D".into()),
                ..Geometry::default()
            },
        );
        let triangle = json!([{"loops": [
            {"outer": true, "curves": [rec("c0", 1), rec("c1", 1), rec("c5", 1), rec("c4", 1)]}],
            "children": []}]);
        assert_eq!(mapped_regions(&triangle, &curves, &regions), Some(vec![0]));
        // By the curves: not exact.
        assert!(!mapped(&triangle, &curves, &regions).unwrap().1);
        // Children: each piece selects its own region.
        let split = json!([{"loops": [{"outer": true, "curves": [rec("c4", 1)]}], "children": [
            [{"outer": true, "curves": [rec("c4", 1), rec("c5", 1)]}]]}]);
        assert_eq!(mapped_regions(&split, &curves, &regions), Some(vec![2]));
        // Nothing that reads, or selects nothing: none.
        assert_eq!(mapped_regions(&json!({}), &curves, &regions), None);
        let stale = json!([{"loops": [{"outer": true, "curves": [
            {"primary": 9, "secondary": 0, "piece": 1, "pieces": 1}]}], "children": []}]);
        assert_eq!(mapped_regions(&stale, &curves, &regions), None);
    }

    fn ellipse(c: [f64; 2], major: [f64; 2], a: f64, b: f64) -> Geometry {
        Geometry {
            geometry_type: Some("Ellipse3D".into()),
            center: Some([c[0], c[1], 0.0]),
            normal: Some([0.0, 0.0, 1.0]),
            major_axis: Some([major[0], major[1], 0.0]),
            major_radius: Some(a),
            minor_radius: Some(b),
            ..Geometry::default()
        }
    }

    /// The rational quadratic quarter of the unit circle from (1, 0) to
    /// (0, 1), as a sketch spline stores it.
    fn quarter_spline() -> Geometry {
        Geometry {
            geometry_type: Some("NurbsCurve3D".into()),
            nurbs: Some(json!({
                "degree": 2, "isRational": true, "isPeriodic": false,
                "controlPointCount": 3,
                "knots": [0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
                "controlPoints": [[1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]],
                "weights": [1.0, std::f64::consts::FRAC_1_SQRT_2, 1.0],
            })),
            ..Geometry::default()
        }
    }

    #[test]
    fn ellipses_are_cut_and_numbered_like_circles() {
        let e = Curve::of(&ellipse([0.0, 0.0], [1.0, 0.0], 2.0, 1.0)).unwrap();
        let l = Curve::of(&line([-3.0, 0.5], [3.0, 0.5])).unwrap();
        // The line meets the ellipse at 30° and 150° of its parameter: the
        // piece holding the start (150° round to 30°) comes first.
        let p = pieces(&e, &[&l]);
        assert_eq!(p.len(), 2);
        assert!((p[0].0 - 5.0 / 12.0).abs() < 1e-9 && (p[0].1 - 13.0 / 12.0).abs() < 1e-9);
        assert!((p[1].0 - 1.0 / 12.0).abs() < 1e-9 && (p[1].1 - 5.0 / 12.0).abs() < 1e-9);
        // The line is cut at x = ±√3 of the 6 cm.
        let q = pieces(&l, &[&e]);
        assert_eq!(q.len(), 3);
        assert!((q[1].0 - (3.0 - 3f64.sqrt()) / 6.0).abs() < 1e-9);
        // A rotated ellipse: its parameter starts at the major axis end.
        let r = Curve::of(&ellipse([1.0, 1.0], [0.0, 1.0], 2.0, 1.0)).unwrap();
        let s = r.point(0.0);
        assert!((s[0] - 1.0).abs() < 1e-9 && (s[1] - 3.0).abs() < 1e-9);
        let t = r.point(0.25);
        assert!((t[0] - 0.0).abs() < 1e-9 && (t[1] - 1.0).abs() < 1e-9);
    }

    #[test]
    fn a_spline_is_cut_where_the_curves_cross_it() {
        let s = Curve::of(&quarter_spline()).unwrap();
        for k in 0..=10 {
            let p = s.point(k as f64 / 10.0);
            assert!((p[0].hypot(p[1]) - 1.0).abs() < 1e-12);
        }
        let d = Curve::of(&line([0.0, 0.0], [2.0, 2.0])).unwrap();
        let p = pieces(&s, &[&d]);
        assert_eq!(p.len(), 2);
        assert!((p[0].1 - 0.5).abs() < 1e-9 && (p[1].0 - 0.5).abs() < 1e-9);
        // A circle that the spline lies along is cut at the ends of the
        // stretch only.
        let c = Curve::of(&circle([0.0, 0.0], 1.0)).unwrap();
        let p = pieces(&c, &[&s]);
        assert_eq!(p.len(), 2);
        assert!((p[0].1 - 0.25).abs() < 1e-6);
        // A line ending on the spline cuts it there.
        let t = Curve::of(&line([0.0, 0.0], [0.6, 0.8])).unwrap();
        let p = pieces(&s, &[&t]);
        assert_eq!(p.len(), 2);
        let want = s.param([0.6, 0.8]);
        assert!((p[0].1 - want).abs() < 1e-9);
    }

    /// A quarter disc of the unit circle (a spline for the arc) cut in two
    /// by a diagonal, and a quarter ellipse beside it.
    #[test]
    fn profiles_of_ellipses_and_splines_select_exactly() {
        let curves = HashMap::from([
            ("c0".to_owned(), line([0.0, 0.0], [1.0, 0.0])),
            ("c1".to_owned(), quarter_spline()),
            ("c2".to_owned(), line([0.0, 1.0], [0.0, 0.0])),
            ("c3".to_owned(), line([0.0, 0.0], [1.0, 1.0])),
            ("c4".to_owned(), ellipse([5.0, 0.0], [1.0, 0.0], 2.0, 1.0)),
            ("c5".to_owned(), line([3.0, 0.0], [7.0, 0.0])),
        ]);
        let region = |x: f64, y: f64| RegionView {
            inside: Some([x * 10.0, y * 10.0]),
            outer: None,
            rings: Vec::new(),
        };
        let regions = vec![
            region(0.6, 0.2),
            region(0.2, 0.6),
            region(5.0, 0.5),
            region(5.0, -0.5),
        ];
        // The lower half of the quarter disc: the first piece of the spline
        // and of the diagonal, and the line along the x axis.
        let lower = json!([{"loops": [{"outer": true, "curves": [
            rec_n("c0", 1, 1), rec_n("c1", 1, 2), rec_n("c3", 1, 2)]}], "children": []}]);
        // c1 is cut by c3 once (2 pieces): the loop lists piece 1 of the
        // spline and, the diagonal being cut by the spline's end, 1 of 1.
        let (found, exact) = mapped(&lower, &curves, &regions).unwrap();
        assert_eq!(found, vec![0]);
        assert!(exact);
        // The ellipse cut by the line along its major axis: the upper half
        // is the ellipse's first piece, from its start (0°) to 180°.
        let upper = json!([{"loops": [{"outer": true, "curves": [
            rec_n("c4", 1, 2), rec_n("c5", 1, 1)]}], "children": []}]);
        let (found, exact) = mapped(&upper, &curves, &regions).unwrap();
        assert_eq!(found, vec![2]);
        assert!(exact);
        // Pieces numbered by numeric cuts that the file's count contradicts
        // are not trusted: no exact selection.
        let miscounted = json!([{"loops": [{"outer": true, "curves": [
            rec_n("c0", 1, 1), rec_n("c1", 1, 7), rec_n("c3", 1, 2)]}], "children": []}]);
        assert!(mapped(&miscounted, &curves, &regions).is_none_or(|(_, exact)| !exact));
        // A piece the curve does not have is not exact.
        let beyond = json!([{"loops": [{"outer": true, "curves": [
            rec_n("c4", 5, 2), rec_n("c5", 1, 1)]}], "children": []}]);
        assert!(!mapped(&beyond, &curves, &regions).unwrap().1);
    }

    #[test]
    fn a_curve_cut_by_curves_outside_the_loop_is_numbered_by_the_file_count() {
        let (curves, regions) = sketch();
        let rec_of = |id: &str, piece: u64, pieces: u64| json!({"id": id, "primary": 1, "secondary": 0, "piece": piece, "pieces": pieces});
        // The circle is cut in two by the diagonal c5, which the loop does
        // not list: the file's count of two pieces says the cuts of the
        // sketch's other curves number the circle.
        let by_sketch = json!([{"loops": [{"outer": true, "curves": [rec_of("c4", 2, 2)]}],
                                "children": []}]);
        assert!(mapped(&by_sketch, &curves, &regions).unwrap().1);
        // A count that no cuts of the sketch give: the piece is not found.
        // (Nor is the loop read as one half of the circle with the other
        // half closing its gap: the record names a part of the circle, not
        // all of it; mitcad#5027.)
        let none = json!([{"loops": [{"outer": true, "curves": [rec_of("c4", 2, 5)]}],
                           "children": []}]);
        assert!(!mapped(&none, &curves, &regions).unwrap().1);
    }

    /// mitcad#5059: a sketch on a plate's face (sketch cm, the reported
    /// design's numbers) has a pointed tip of two projected lines whose
    /// point a rounding of 0.586 mm made an arc, a circle tangent to both
    /// lines and two lines of a notch crossing the circle. The extrusion's
    /// loop names the circle's piece 2 of 2 and the tip's arc whole: when
    /// the profile was made they met at two points, and a later change of
    /// the model left the arc 0.04 mm off the circle. The original
    /// application builds the circle's inside (its two regions beside the
    /// notch). The circle standing in whole beside the open arc took the
    /// sliver between them too: the ray from the sliver crossed the arc
    /// once. The arc, meeting the circle nowhere, is left out now; the
    /// selection is the circle's inside, inferred.
    #[test]
    fn a_loop_whose_curves_moved_off_its_circle_selects_the_circle() {
        let arc = |c: [f64; 2], r: f64, reference: [f64; 2], end: f64| Geometry {
            geometry_type: Some("Arc3D".into()),
            center: Some([c[0], c[1], 0.0]),
            radius: Some(r),
            normal: Some([0.0, 0.0, 1.0]),
            reference_vector: Some([reference[0], reference[1], 0.0]),
            start_angle: Some(0.0),
            end_angle: Some(end),
            ..Geometry::default()
        };
        let half = std::f64::consts::FRAC_1_SQRT_2;
        let curves = HashMap::from([
            // The tip's lower and upper lines and its rounding.
            (
                "c3".to_owned(),
                line(
                    [-0.408_578_661_643_298_5, -0.385_421_392_000_100_2],
                    [-0.038_593_762_783_520_11, -0.015_436_493_140_323_08],
                ),
            ),
            (
                "c4".to_owned(),
                arc(
                    [-0.080_030_220_161_051_71, 0.025_999_964_237_208_68],
                    0.0586,
                    [half, -half],
                    std::f64::consts::FRAC_PI_2,
                ),
            ),
            (
                "c5".to_owned(),
                line(
                    [-0.038_593_762_783_519_97, 0.067_436_421_614_740_31],
                    [-0.408_578_661_643_297_2, 0.437_421_320_474_518_9],
                ),
            ),
            // The circle tangent to both lines.
            (
                "c7".to_owned(),
                circle(
                    [-0.118_687_424_905_332_18, 0.025_999_964_237_208_73],
                    0.085_934_771_616_397_51,
                ),
            ),
            // The notch's lines, crossing the circle.
            (
                "c13".to_owned(),
                line(
                    [-0.356_814_852_622_793_4, 0.244_236_155_216_705_1],
                    [-0.138_578_661_643_297_8, 0.025_999_964_237_208_9],
                ),
            ),
            (
                "c14".to_owned(),
                line(
                    [-0.138_578_661_643_297_8, 0.025_999_964_237_208_9],
                    [-0.356_814_852_622_794, -0.192_236_226_742_286_8],
                ),
            ),
        ]);
        let region = |x: f64, y: f64| RegionView {
            inside: Some([x, y]),
            outer: None,
            rings: Vec::new(),
        };
        // Sketch mm: the circle beside the notch, the circle inside the
        // notch, the sliver between the circle and the tip (its centroid,
        // 0.0085 mm off the circle), the notch beyond the circle.
        let regions = vec![
            region(-1.1, 0.26),
            region(-1.6, 0.26),
            region(-0.318_985_4, 0.260_001_6),
            region(-2.5, 0.26),
        ];
        let loops = json!([{"loops": [{"outer": true, "curves": [
            rec_n("c7", 2, 2), rec_n("c4", 1, 1)]}], "children": []}]);
        // The sketch's curves cut the circle into four pieces, the file
        // counts two: no cuts give the file's count.
        let c7 = Curve::of(&curves["c7"]).unwrap();
        let others: Vec<Curve> = ["c3", "c4", "c5", "c13", "c14"]
            .iter()
            .map(|id| Curve::of(&curves[*id]).unwrap())
            .collect();
        assert_eq!(pieces(&c7, &others.iter().collect::<Vec<_>>()).len(), 4);
        assert_eq!(mapped(&loops, &curves, &regions), Some((vec![0, 1], false)));
        assert_eq!(mapped_inferred(&loops, &curves, &regions), Some(true));
        // An arc that still crosses the circle (a smaller rounding, its
        // ends inside the circle) keeps its place in the loop: the circle
        // is not taken alone.
        let mut crossing = curves.clone();
        crossing.insert(
            "c4".to_owned(),
            arc(
                [-0.080_030_220_161_051_71, 0.025_999_964_237_208_68],
                0.05,
                [half, -half],
                std::f64::consts::FRAC_PI_2,
            ),
        );
        assert_ne!(mapped_inferred(&loops, &crossing, &regions), Some(true));
    }

    /// mitcad#6282: two circles of 7 mm, 5 mm apart, whose lens the profile
    /// lists: piece 2 of 2 of the one and piece 1 of 2 of the other, a
    /// projected rim. A hole of 3.5 mm on the first circle's centre has
    /// opened the rim since, and its own projection is an open arc too, so
    /// that lens and hole are one region of the sketch now. The arc is cut
    /// into three pieces, and read by those the loop closed around the
    /// rim's far side; read as the circle the records count, the loop is
    /// the lens, and the region its opening runs through is taken. The same
    /// turned round, where the file numbers the pieces the other way: the
    /// rim's far side is piece 2 of the arc then, and closes the loop with
    /// the first circle's piece, so the arc's own pieces read as complete.
    #[test]
    fn a_projected_rim_opened_since_is_read_as_its_whole_circle() {
        for side in [-1.0f64, 1.0] {
            let arc = |x: f64, r: f64, reference: [f64; 2], end: f64| Geometry {
                geometry_type: Some("Arc3D".into()),
                center: Some([side * x, 0.0, 0.0]),
                radius: Some(r),
                normal: Some([0.0, 0.0, 1.0]),
                reference_vector: Some([-side * reference[0], -side * reference[1], 0.0]),
                start_angle: Some(0.0),
                end_angle: Some(end),
                ..Geometry::default()
            };
            let curves = HashMap::from([
                ("c0".to_owned(), circle([side * 2.0, 0.0], 0.35)),
                // The hole's arc and the rim, each open inside the other.
                (
                    "c1".to_owned(),
                    arc(2.0, 0.175, [-0.903_571, -0.428_437], 5.397_66),
                ),
                (
                    "c2".to_owned(),
                    arc(2.5, 0.35, [0.976_786, 0.214_219], 5.851_401),
                ),
            ]);
            let ring = |x: f64, r: f64| -> Vec<[f64; 2]> {
                (0..64)
                    .map(|k| {
                        let a = f64::from(k) * std::f64::consts::TAU / 64.0;
                        [side * x + r * a.cos(), r * a.sin()]
                    })
                    .collect()
            };
            let region = |x: f64, rings: Vec<Vec<[f64; 2]>>| RegionView {
                inside: Some([side * x, 0.0]),
                outer: None,
                rings,
            };
            let regions = vec![
                // The lens and the hole (their inside point in the hole).
                region(20.2, vec![ring(21.0, 2.4)]),
                // The rest of the first circle, and of the rim.
                region(17.5, vec![ring(17.5, 0.5)]),
                region(26.0, vec![ring(26.0, 2.0)]),
            ];
            let (first, rim) = if side < 0.0 { (2, 1) } else { (1, 2) };
            let loops = json!([{"loops": [{"outer": true, "curves": [
                rec_n("c0", first, 2), rec_n("c2", rim, 2)]}], "children": []}]);
            let linked = HashSet::from(["c1".to_owned(), "c2".to_owned()]);
            assert_eq!(
                mapped_with(&loops, &curves, &HashSet::new(), &linked, &regions),
                Some((vec![0], false, true)),
                "side {side}"
            );
            // An arc of the sketch's own is no opened circle.
            assert_ne!(
                mapped_linked(&loops, &curves, &HashSet::new(), &regions).map(|(r, _)| r),
                Some(vec![0]),
                "side {side}"
            );
        }
    }

    /// mitcad#5150: a strip between two lines 2 mm apart, from a circle of
    /// 44.5 mm up to a short line closing it under a circle of 103.7 mm,
    /// with a projected circle of 30 mm (a linked curve) crossing the
    /// lines too. The profile was made when the projection lay on the
    /// 44.5 mm circle: its loop lists the two circles' short arcs over
    /// each other, piece 2 of 2 of each line and the closing line. Now the
    /// projection cuts each line once more (three pieces where the file
    /// counts two), and numbered so the lines' second pieces ran between
    /// the circles: the 29 mm² cell between them was taken where the file
    /// extrudes the 118 mm² strip above the 44.5 mm circle. Numbered by the
    /// loop's curves less the projection, the lines' second pieces run up
    /// to the closing line, and the loop closes without the projection's
    /// arc: the strip alone, exactly.
    #[test]
    fn a_loop_cut_again_by_a_projection_that_moved_selects_its_strip() {
        let top = 10.370_875_346_629_738;
        let curves = HashMap::from([
            ("c0".to_owned(), circle([0.0, 0.0], 2.5)),
            (
                "c1".to_owned(),
                line([-0.1, 2.497_999_199_359_359_3], [-0.1, top]),
            ),
            (
                "c2".to_owned(),
                line([0.1, 2.497_999_199_359_359_3], [0.1, top]),
            ),
            ("c5".to_owned(), circle([0.0, 0.0], 10.371_357_454_804_675)),
            ("c6".to_owned(), line([-0.1, top], [0.1, top])),
            ("c7".to_owned(), circle([0.0, 0.0], 3.0)),
            ("c8".to_owned(), circle([0.0, 0.0], 4.45)),
        ]);
        let region = |x: f64, y: f64| RegionView {
            inside: Some([x, y]),
            outer: None,
            rings: Vec::new(),
        };
        // Sketch mm: the ring outside the strip, the cell between the
        // circles of 30 and 44.5 mm, the strip, the sliver above the
        // closing line.
        let regions = vec![
            region(0.0, -47.0),
            region(0.0, 37.245),
            region(0.0, 74.1),
            region(0.0, 103.711),
        ];
        let loops = json!([{"loops": [{"outer": true, "curves": [
            rec_n("c8", 2, 2), rec_n("c7", 2, 2), rec_n("c1", 2, 2),
            rec_n("c2", 2, 2), rec_n("c6", 1, 1)]}], "children": []}]);
        let linked = HashSet::from(["c0".to_owned(), "c7".to_owned()]);
        assert_eq!(
            mapped_linked(&loops, &curves, &linked, &regions),
            Some((vec![2], true))
        );
        // Without the linked flags the projection's cuts count.
        assert_ne!(mapped(&loops, &curves, &regions), Some((vec![2], true)));
        // A circle of the sketch's own (not linked) in its place is not
        // left out.
        let only_c0 = HashSet::from(["c0".to_owned()]);
        assert_ne!(
            mapped_linked(&loops, &curves, &only_c0, &regions),
            Some((vec![2], true))
        );
    }

    /// mitcad#4035: a line that ends on the square's bottom 0.1 µm from
    /// the bottom's start cuts the bottom there in the file, which counts
    /// two pieces of it (a projected edge ending a hair from a corner, as
    /// beside a sliver profile between two nearly coincident projections).
    /// The cut is closer to the end than the curves' meeting distance, so
    /// the usual cuts give one piece and the record of piece 2 named a piece
    /// the curve did not have: the whole bottom stood in and the selection
    /// was not exact. Cut near the end where the file's count says so, the
    /// loop takes the bottom's second piece and selects exactly.
    #[test]
    fn a_cut_a_hair_from_a_curves_end_is_one_where_the_file_counts_it() {
        let curves = HashMap::from([
            ("c0".to_owned(), line([0.0, 0.0], [4.0, 0.0])),
            ("c1".to_owned(), line([4.0, 0.0], [4.0, 4.0])),
            ("c2".to_owned(), line([4.0, 4.0], [0.0, 4.0])),
            ("c3".to_owned(), line([0.0, 4.0], [0.0, 0.0])),
            ("c6".to_owned(), line([2.0, 4.0], [1e-5, 0.0])),
        ]);
        let region = |x: f64, y: f64| RegionView {
            inside: Some([x * 10.0, y * 10.0]),
            outer: None,
            rings: Vec::new(),
        };
        // Right of the slanted line, and left of it.
        let regions = vec![region(3.0, 2.0), region(0.5, 2.0)];
        let loops = json!([{"loops": [{"outer": true, "curves": [
            rec_n("c0", 2, 2), rec("c1", 1), rec_n("c2", 1, 2), rec("c6", 1)]}],
            "children": []}]);
        assert_eq!(mapped(&loops, &curves, &regions), Some((vec![0], true)));
        // The usual cuts merge the cut into the bottom's start.
        let c0 = Curve::of(&curves["c0"]).unwrap();
        let c6 = Curve::of(&curves["c6"]).unwrap();
        assert_eq!(pieces(&c0, &[&c6]).len(), 1);
        assert_eq!(pieces_near_ends(&c0, &[&c6]).len(), 2);
    }

    fn arc(c: [f64; 2], r: f64, a0: f64, a1: f64) -> Geometry {
        Geometry {
            geometry_type: Some("Arc3D".into()),
            center: Some([c[0], c[1], 0.0]),
            radius: Some(r),
            normal: Some([0.0, 0.0, 1.0]),
            reference_vector: Some([1.0, 0.0, 0.0]),
            start_angle: Some(a0),
            end_angle: Some(a1),
            ..Geometry::default()
        }
    }

    /// mitcad#4920: a ring between two circles (radius 4 and 2 cm) whose
    /// inner circle has three notches cut into the disc inside it, and arcs
    /// on the inner circle between the notches (projected edges). The
    /// ring's hole loop lists every piece of the inner circle (1 to 3 of 3)
    /// and the three arcs; the sketch's notches cut the circle into 6
    /// pieces. Numbered by those, the records named pieces 1 to 3 of 6, the
    /// notch whose mouth faces the even-odd ray had no piece across it, and
    /// that notch and the disc inside were taken for material (an
    /// extrusion's profile of this kind gave 17 notches too many). All
    /// pieces listed are the whole circle, the arcs lie on it, and only the
    /// ring is selected, exactly.
    #[test]
    fn a_closed_curve_whose_every_piece_the_loop_lists_is_whole() {
        let deg = |a: f64| a.to_radians();
        let on = |r: f64, a: f64| [r * deg(a).cos(), r * deg(a).sin()];
        let mut curves = HashMap::from([
            ("c0".to_owned(), circle([0.0, 0.0], 4.0)),
            ("c1".to_owned(), circle([0.0, 0.0], 2.0)),
            ("a0".to_owned(), arc([0.0, 0.0], 2.0, deg(20.0), deg(31.4))),
            ("a1".to_owned(), arc([0.0, 0.0], 2.0, deg(61.4), deg(185.0))),
            (
                "a2".to_owned(),
                arc([0.0, 0.0], 2.0, deg(215.0), deg(370.0)),
            ),
        ]);
        // Each notch: two lines from the circle to a point inside it.
        for (k, (at, half)) in [(15.0, 5.0), (46.4, 15.0), (200.0, 15.0)]
            .into_iter()
            .enumerate()
        {
            let tip = on(1.5, at);
            curves.insert(format!("n{k}a"), line(on(2.0, at - half), tip));
            curves.insert(format!("n{k}b"), line(tip, on(2.0, at + half)));
        }
        let region = |p: [f64; 2]| RegionView {
            inside: Some([p[0] * 10.0, p[1] * 10.0]),
            outer: None,
            rings: Vec::new(),
        };
        // The ring, the three notches, the disc inside the circle.
        let regions = vec![
            region([0.0, 3.0]),
            region(on(1.8, 15.0)),
            region(on(1.75, 46.4)),
            region(on(1.75, 200.0)),
            region([0.2, -0.3]),
        ];
        let loops = json!([{"loops": [
            {"outer": true, "curves": [rec("c0", 1)]},
            {"outer": false, "curves": [rec_n("c1", 2, 3), rec("a0", 1), rec_n("c1", 1, 3),
                                        rec("a1", 1), rec_n("c1", 3, 3), rec("a2", 1)]}],
            "children": []}]);
        assert_eq!(mapped(&loops, &curves, &regions), Some((vec![0], true)));
        // The sketch's notches cut the circle into 6 pieces.
        let c1 = Curve::of(&curves["c1"]).unwrap();
        let notches: Vec<Curve> = (0..3)
            .flat_map(|k| [format!("n{k}a"), format!("n{k}b")])
            .map(|id| Curve::of(&curves[&id]).unwrap())
            .collect();
        assert_eq!(pieces(&c1, &notches.iter().collect::<Vec<_>>()).len(), 6);
    }

    /// mitcad#4920: a plate's profile whose bottom line was deleted and
    /// drawn again under a new id after it was made, and whose left side has
    /// two short lines drawn over its ends (all three listed by the loop).
    /// The short lines' ends met the side's twice, so that the loop's one
    /// gap had a single loose end and was not closed (the item's inputs
    /// unknown). The short lines lie on the side and have no ends of their
    /// own to close; the gap is closed with a line, and as that line runs
    /// along the bottom line the sketch has now, the selection is exact.
    /// Where no curve of the sketch runs along the gap it is inferred.
    #[test]
    fn a_gap_closed_along_the_sketchs_curves_selects_exactly() {
        let mut curves = HashMap::from([
            ("c8".to_owned(), line([0.0, 0.0], [0.0, 4.0])),
            ("c3".to_owned(), line([0.0, 0.0], [0.0, 1.0])),
            ("c7".to_owned(), line([0.0, 3.0], [0.0, 4.0])),
            ("c5".to_owned(), line([8.0, 4.0], [8.0, 0.0])),
            ("c4".to_owned(), line([8.0, 0.0], [3.0, 0.0])),
            ("c6".to_owned(), line([0.0, 4.0], [8.0, 4.0])),
            ("c10".to_owned(), line([3.0, 0.0], [0.0, 0.0])),
        ]);
        let region = |x: f64, y: f64| RegionView {
            inside: Some([x * 10.0, y * 10.0]),
            outer: None,
            rings: Vec::new(),
        };
        // The plate, left of it, below it.
        let regions = vec![region(4.0, 2.0), region(-1.0, 2.0), region(4.0, -1.0)];
        let gone = json!({"primary": 9, "secondary": 0, "piece": 1, "pieces": 1});
        let loops = json!([{"loops": [{"outer": true, "curves": [
            rec_n("c8", 1, 3), rec("c3", 1), rec("c5", 1), rec("c4", 1), rec_n("c8", 2, 3),
            gone, rec("c6", 1), rec_n("c8", 3, 3), rec("c7", 1)]}], "children": []}]);
        assert_eq!(mapped(&loops, &curves, &regions), Some((vec![0], true)));
        // Without the bottom line drawn again: closed where it was, inferred.
        curves.remove("c10");
        assert_eq!(mapped(&loops, &curves, &regions), Some((vec![0], false)));
        assert_eq!(mapped_inferred(&loops, &curves, &regions), Some(true));
    }

    /// mitcad#4983: a profile made before its sketch was edited (fillet-
    /// chamfer rank 151, Extrude27): a band between an arc of radius 8.2 cm
    /// (drawn twice, c17 and c18) and an arc of radius 8.5 cm, between two
    /// lines from the arcs' centre (c19, c21) at 165° and 195°. The outer arc
    /// was deleted after the profile was made and drawn again under a new id
    /// (c50); the file still names its piece 2 of 3, cut by the two lines.
    /// The loop's curves cut each line into the file's 2 pieces, piece 2 the
    /// stretch between the arcs, and those pieces left a gap a chord along no
    /// curve closed (inferred). The gap is closed by the arc drawn again:
    /// cut by the loop's curves into the 3 pieces the file counts, its piece
    /// 2 runs from one end of the gap to the other, and the band's two halves
    /// (split by c23 along the x axis) are selected exactly. A line at x =
    /// -5.3 cm (c65) across the lines, which the loop's curves also cut into
    /// 3, does not stand in for the arc: its piece 2 does not join the gap's
    /// ends. Without the arc drawn again no reading closes, and the selection
    /// is not exact.
    #[test]
    fn a_gap_a_deleted_arc_left_is_closed_by_the_arc_drawn_again() {
        let deg = |a: f64| a.to_radians();
        let on = |r: f64, a: f64| [r * deg(a).cos(), r * deg(a).sin()];
        let mut curves = HashMap::from([
            (
                "c17".to_owned(),
                arc([0.0, 0.0], 8.2, deg(19.7), deg(340.3)),
            ),
            (
                "c18".to_owned(),
                arc([0.0, 0.0], 8.2, deg(19.7), deg(340.3)),
            ),
            ("c19".to_owned(), line([0.0, 0.0], on(8.5, 165.0))),
            // Two short copies along the start of c19, as in the sketch.
            ("c20".to_owned(), line([0.0, 0.0], on(0.0525, 165.0))),
            ("c22".to_owned(), line([0.0, 0.0], on(0.0525, 165.0))),
            ("c21".to_owned(), line([0.0, 0.0], on(8.5, 195.0))),
            ("c23".to_owned(), line([-8.5, 0.0], [0.0, 0.0])),
            (
                "c50".to_owned(),
                arc([0.0, 0.0], 8.5, deg(153.1), deg(206.9)),
            ),
            ("c65".to_owned(), line([-5.3, -3.0], [-5.3, 3.0])),
        ]);
        let region = |x: f64, y: f64| RegionView {
            inside: Some([x * 10.0, y * 10.0]),
            outer: None,
            rings: Vec::new(),
        };
        // The wedge's two halves from x = -5.3 to the inner arc, the band's
        // two halves between the arcs, the wedge right of x = -5.3, beside
        // the wedge inside the arc, and outside everything.
        let regions = vec![
            region(-6.8, 0.89),
            region(-6.8, -0.89),
            region(-8.3, 1.09),
            region(-8.3, -1.09),
            region(-3.5, 0.47),
            region(-6.0, 3.0),
            region(0.0, 9.0),
        ];
        let gone = json!({"primary": 9, "secondary": 0, "piece": 2, "pieces": 3});
        let loops = json!([{"loops": [{"outer": true, "curves": [
            rec_n("c21", 2, 2), rec_n("c18", 2, 3), rec_n("c17", 2, 3), rec_n("c19", 2, 2),
            gone]}], "children": []}]);
        assert_eq!(mapped(&loops, &curves, &regions), Some((vec![2, 3], true)));
        // The loop's curves cut each line into the file's 2 pieces: its
        // piece 2 is the stretch between the arcs.
        let c19 = Curve::of(&curves["c19"]).unwrap();
        let others = [
            Curve::of(&curves["c17"]).unwrap(),
            Curve::of(&curves["c21"]).unwrap(),
        ];
        let cuts = pieces(&c19, &others.iter().collect::<Vec<_>>());
        assert_eq!(cuts.len(), 2);
        assert!((cuts[0].1 - 8.2 / 8.5).abs() < 1e-6);
        // The arc drawn twice: its copies are one piece, still exact.
        let mut twice = curves.clone();
        twice.insert("c51".to_owned(), twice["c50"].clone());
        assert_eq!(mapped(&loops, &twice, &regions), Some((vec![2, 3], true)));
        // Without the arc drawn again: no reading closes, not exact (the
        // line at x = -5.3 closes no gap of the loop).
        curves.remove("c50");
        assert!(!mapped(&loops, &curves, &regions).is_some_and(|(_, exact)| exact));
    }

    /// mitcad#4983: an extrusion of two profiles (fillet-chamfer ranks 158
    /// and 161, Extrude44): a rectangle of 2 x 3 mm, and a second one whose
    /// two sides were deleted after it was made (two records of curves the
    /// sketch no longer has). Closed where the sides were, the second encloses
    /// no region of the sketch now, and its curves bound none: it fell to the
    /// curve-overlap rule, which found nothing, and the selection was
    /// unknown. It selects nothing, and the first profile's region is the
    /// selection, exactly. Where a region of the sketch surrounds it, it is
    /// not known to select nothing, and the selection is not exact.
    #[test]
    fn a_profile_that_encloses_no_region_any_more_selects_nothing() {
        let curves = HashMap::from([
            ("r0".to_owned(), line([7.7, -3.1], [7.9, -3.1])),
            ("r1".to_owned(), line([7.9, -3.1], [7.9, -2.8])),
            ("r2".to_owned(), line([7.9, -2.8], [7.7, -2.8])),
            ("r3".to_owned(), line([7.7, -2.8], [7.7, -3.1])),
            ("c0".to_owned(), line([0.2, -2.8], [0.4, -2.8])),
            ("c1".to_owned(), line([0.4, -3.1], [0.2, -3.1])),
        ]);
        // (Sketch mm.)
        let region = |inside: [f64; 2], lo: [f64; 2], hi: [f64; 2]| RegionView {
            inside: Some(inside),
            outer: None,
            rings: vec![vec![lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]]],
        };
        // The first rectangle, and a region far from the second.
        let mut regions = vec![
            region([78.0, -29.5], [77.0, -31.0], [79.0, -28.0]),
            region([40.0, -40.0], [10.0, -45.0], [70.0, -35.0]),
        ];
        let gone =
            |primary: u64| json!({"primary": primary, "secondary": 0, "piece": 2, "pieces": 3});
        let loops = json!([
            {"loops": [{"outer": true, "curves": [
                rec("r0", 1), rec("r1", 1), rec("r2", 1), rec("r3", 1)]}], "children": []},
            {"loops": [{"outer": true, "curves": [
                gone(7), rec("c1", 1), gone(8), rec("c0", 1)]}], "children": []}]);
        assert_eq!(mapped(&loops, &curves, &regions), Some((vec![0], true)));
        // The second profile alone: an extrusion selects something, so it
        // goes by its curves, which select nothing.
        let alone = json!([{"loops": [{"outer": true, "curves": [
            gone(7), rec("c1", 1), gone(8), rec("c0", 1)]}], "children": []}]);
        assert_eq!(mapped(&alone, &curves, &regions), None);
        // A region around both rectangles: not known to select nothing.
        regions.push(region([50.0, -10.0], [-10.0, -50.0], [100.0, 0.0]));
        assert_eq!(mapped(&loops, &curves, &regions), Some((vec![0], false)));
    }

    /// A record with the way the loop walks its curve.
    fn walked(id: &str, piece: u64, pieces: u64, reversed: bool) -> Value {
        json!({"id": id, "primary": 1, "secondary": 0, "piece": piece, "pieces": pieces,
               "reversed": reversed})
    }

    /// mitcad#5027: a profile made before its sketch was edited (fillet-
    /// chamfer ranks 158 and 161, Extrude43): a pocket between two vertical
    /// lines (c39, c41) from an arc of radius 8.5 cm (c8) up to a line at y =
    /// -1.905 (c9). The lines were shortened to y = -2.059 after and joined
    /// by a new line there (c40); c9 is no longer cut (piece 2 of 1), and the
    /// lines' pieces are no longer the file's 3. No reading of one piece per
    /// record closes. Read as each of the lines' pieces, the pocket closes
    /// above the arc along c40 and below it along another line of the sketch
    /// (c44); only the one above walks the arc the way its record does (the
    /// lines up on the right and down on the left, the arc left to right):
    /// selected, exactly. With the arc's record walking it the other way
    /// the pocket below is; with every record walking its curve forward no
    /// reading walks, and the selection is not exact.
    #[test]
    fn a_pocket_whose_top_moved_is_read_the_way_its_records_walk() {
        let deg = |a: f64| a.to_radians();
        let curves = HashMap::from([
            ("c8".to_owned(), arc([0.0, 0.0], 8.5, deg(-40.0), deg(-5.0))),
            ("c39".to_owned(), line([7.7, -3.994], [7.7, -2.059])),
            ("c41".to_owned(), line([7.9, -3.994], [7.9, -2.059])),
            ("c40".to_owned(), line([7.7, -2.059], [7.9, -2.059])),
            ("c9".to_owned(), line([7.5, -1.905], [8.1, -1.905])),
            ("c44".to_owned(), line([7.57, -3.994], [8.3, -3.994])),
        ]);
        let region = |x: f64, y: f64| RegionView {
            inside: Some([x * 10.0, y * 10.0]),
            outer: None,
            rings: Vec::new(),
        };
        // The pocket above the arc, the pocket below it, inside the arc
        // beside the pocket, between c40 and c9, outside everything.
        let regions = vec![
            region(7.8, -2.5),
            region(7.85, -3.7),
            region(7.5, -3.0),
            region(7.8, -1.98),
            region(9.0, 0.0),
        ];
        let pocket = |arc_reversed: bool, left_reversed: bool, top_reversed: bool| {
            json!([{"loops": [{"outer": true, "curves": [
                walked("c41", 2, 3, false), walked("c39", 2, 3, left_reversed),
                walked("c8", 2, 3, arc_reversed), walked("c9", 2, 3, top_reversed)]}],
                "children": []}])
        };
        assert_eq!(
            mapped(&pocket(false, true, true), &curves, &regions),
            Some((vec![0], true))
        );
        assert_eq!(
            mapped(&pocket(true, true, true), &curves, &regions),
            Some((vec![1], true))
        );
        assert!(
            !mapped(&pocket(false, false, false), &curves, &regions)
                .is_some_and(|(_, exact)| exact)
        );
    }

    /// mitcad#5027: the U of a frame 0.1 cm wide (its bottom and right arm,
    /// fillet-chamfer ranks 158 and 161, Extrude43) whose outer corner an arc
    /// of the sketch (A) cut off. The arc was made smaller after the profile
    /// (radius 8.5 cm now): it crosses the inner lines too and cuts the U in
    /// two. The loop's one record of the arc (piece 2 of the 3 it was cut
    /// into then; 5 now) and its records of the inner lines (1 of 1 each; 2
    /// now) disagree with every cut of the sketch, and the loop's pieces do
    /// not close: not complete, where it counted as complete before. Read
    /// walking every piece the way its record says, the arc's record is one
    /// of the two stretches that close the bottom and the arm, the other
    /// closing its gap along the arc: the bottom and the arm inside the arc
    /// are selected, exactly, not the corner beyond the arc. With the outer
    /// right line's record walking it the other way no reading walks, and
    /// the selection is not exact.
    #[test]
    fn a_band_its_arc_now_cuts_in_two_closes_along_the_arc() {
        let deg = |a: f64| a.to_radians();
        let curves = HashMap::from([
            ("bo".to_owned(), line([0.0, -4.094], [7.62, -4.094])),
            ("bi".to_owned(), line([0.0, -3.994], [7.52, -3.994])),
            ("ro".to_owned(), line([7.62, -4.094], [7.62, 0.0])),
            ("ri".to_owned(), line([7.52, -3.994], [7.52, 0.0])),
            ("l".to_owned(), line([0.0, -3.994], [0.0, -4.094])),
            ("t".to_owned(), line([7.62, 0.0], [7.52, 0.0])),
            ("a".to_owned(), arc([0.0, 0.0], 8.5, deg(-40.0), deg(-20.0))),
        ]);
        let region = |x: f64, y: f64| RegionView {
            inside: Some([x * 10.0, y * 10.0]),
            outer: None,
            rings: Vec::new(),
        };
        // The bottom inside the arc, the arm inside it, the corner beyond it,
        // the frame's inside beyond it (between the arc and the inner
        // corner), the frame's inside, outside everything.
        let regions = vec![
            region(3.0, -4.04),
            region(7.57, -1.0),
            region(7.6, -4.05),
            region(7.515, -3.99),
            region(4.0, -2.0),
            region(9.0, -5.0),
        ];
        let band = |outer_right_reversed: bool| {
            json!([{"loops": [{"outer": true, "curves": [
                walked("bo", 1, 2, false), walked("a", 2, 3, false),
                walked("ro", 2, 2, outer_right_reversed), walked("t", 1, 1, false),
                walked("ri", 1, 1, true), walked("bi", 1, 1, true), walked("l", 1, 1, false)]}],
                "children": []}])
        };
        assert_eq!(
            mapped(&band(false), &curves, &regions),
            Some((vec![0, 1], true))
        );
        assert!(!mapped(&band(true), &curves, &regions).is_some_and(|(_, exact)| exact));
        // The arc's cuts: 5 pieces where the file counts 3.
        let a = Curve::of(&curves["a"]).unwrap();
        let others: Vec<Curve> = ["bo", "bi", "ro", "ri"]
            .iter()
            .map(|id| Curve::of(&curves[*id]).unwrap())
            .collect();
        assert_eq!(pieces(&a, &others.iter().collect::<Vec<_>>()).len(), 5);
    }

    /// mitcad#5073: a cut's profile of the ring between two circles (c2
    /// outside, c1 inside) whose hole loop also lists a smaller circle c0
    /// inside c1. The profile is the outer loop less its holes: only the
    /// ring. The even-odd rule over all the pieces took c0's disc for
    /// material again, and the cut of the ring and the disc removed far more
    /// than the file's. Holes apart from one another select as before.
    #[test]
    fn a_hole_inside_another_hole_adds_no_material() {
        let curves = HashMap::from([
            ("c0".to_owned(), circle([0.0, 0.0], 2.0)),
            ("c1".to_owned(), circle([0.0, 0.0], 3.0)),
            ("c2".to_owned(), circle([0.0, 0.0], 4.0)),
        ]);
        let region = |x: f64, y: f64| RegionView {
            inside: Some([x * 10.0, y * 10.0]),
            outer: None,
            rings: Vec::new(),
        };
        // The disc inside c0, the ring between c0 and c1, the ring between
        // c1 and c2.
        let regions = vec![region(0.0, 0.0), region(2.5, 0.0), region(3.5, 0.0)];
        let nested = json!([{"loops": [
            {"outer": true, "curves": [rec("c2", 1)]},
            {"outer": false, "curves": [rec("c1", 1), rec("c0", 1)]}], "children": []}]);
        assert_eq!(mapped(&nested, &curves, &regions), Some((vec![2], true)));
        assert_eq!(mapped_inferred(&nested, &curves, &regions), Some(false));
        // The same with the two holes as loops of their own.
        let apart = json!([{"loops": [
            {"outer": true, "curves": [rec("c2", 1)]},
            {"outer": false, "curves": [rec("c1", 1)]},
            {"outer": false, "curves": [rec("c0", 1)]}], "children": []}]);
        assert_eq!(mapped(&apart, &curves, &regions), Some((vec![2], true)));
        // A single hole: the ring between c0 and c2, as before.
        let single = json!([{"loops": [
            {"outer": true, "curves": [rec("c2", 1)]},
            {"outer": false, "curves": [rec("c0", 1)]}], "children": []}]);
        assert_eq!(mapped(&single, &curves, &regions), Some((vec![1, 2], true)));
    }

    /// mitcad#5027: the U of a frame 0.1 cm wide (fillet-chamfer ranks 158
    /// and 161, Extrude43, its sketch's curves in cm as the file has them,
    /// x within 1 µm): its bottom and right arm between two rungs (c32, c28),
    /// whose outer corner a projected arc (c8, linked) cut off where it
    /// crossed the outer bottom (c23), a short line (c44, beside the inner
    /// bottom c21) and the outer right side (c26). The arc was made smaller
    /// after the profile (radius 8.5 cm now): it no longer reaches c44 and
    /// crosses the inner bottom and the inner right side (c20), cutting the
    /// U in two; an arc of the sketch (c1) cuts the bottom near its left
    /// end. The loop's records of the arc (2 of 4; 5 now), of the inner
    /// lines (2 of 2; 3 now) and of c44 (2 of 3; 2 now) disagree with its
    /// cuts. Its records of c26 (2 and 3 of 4, walked up) agree, the arc
    /// cutting c26 above c44 as it did then: piece 3, from c44 up to the arc,
    /// is where the loop came up from c44, which the arc no longer reaches.
    /// Read as piece 2's stretch (the two one stretch), and c44's record as
    /// nothing, the walked readings close the bottom along the arc and the
    /// inner bottom and the arm along the arc: exactly the bottom (both its
    /// regions) and the arm inside the arc. Every other record numbered by
    /// the loop's own cuts is its piece: the outer bottom's piece left of c1
    /// alone would close the bottom's left end along c1 and leave the rest
    /// out. With c26's piece 3 walked down, against piece 2, the two are no
    /// one stretch, no reading walks, and the selection is not exact.
    #[test]
    fn a_frames_u_whose_arc_now_cuts_it_in_two_is_read_with_its_side_as_one_stretch() {
        let curves = HashMap::from([
            (
                "c1".to_owned(),
                arc(
                    [-2.2, -3.0],
                    3.1,
                    std::f64::consts::PI,
                    std::f64::consts::TAU,
                ),
            ),
            (
                "c8".to_owned(),
                arc([0.0, 0.0], 8.5, 0.22603755776846746, 6.057147749411116),
            ),
            ("c19".to_owned(), line([0.62, -2.0938], [7.52, -2.0938])),
            ("c20".to_owned(), line([7.52, -2.0938], [7.52, -3.9938])),
            ("c21".to_owned(), line([7.57, -3.9938], [0.62, -3.9938])),
            ("c22".to_owned(), line([0.62, -3.9938], [0.62, -2.0938])),
            ("c23".to_owned(), line([7.62, -4.0938], [0.52, -4.0938])),
            ("c24".to_owned(), line([0.52, -4.0938], [0.52, -1.9938])),
            ("c25".to_owned(), line([0.52, -1.9938], [7.62, -1.9938])),
            ("c26".to_owned(), line([7.62, -1.9938], [7.62, -4.0938])),
            ("c27".to_owned(), line([7.52, -2.6938], [7.62, -2.6938])),
            ("c28".to_owned(), line([7.52, -3.3938], [7.62, -3.3938])),
            ("c29".to_owned(), line([7.57, -2.6938], [7.57, -3.3938])),
            ("c30".to_owned(), line([7.62, -3.0438], [7.57, -3.0438])),
            ("c31".to_owned(), line([0.62, -2.6938], [0.52, -2.6938])),
            ("c32".to_owned(), line([0.62, -3.3938], [0.52, -3.3938])),
            ("c38".to_owned(), line([7.62, -4.0938], [7.72, -4.0938])),
            ("c39".to_owned(), line([7.72, -4.0938], [7.72, -2.059])),
            ("c40".to_owned(), line([7.72, -2.059], [7.92, -2.059])),
            ("c41".to_owned(), line([7.92, -2.059], [7.92, -4.0938])),
            ("c42".to_owned(), line([7.92, -4.0938], [7.72, -4.0938])),
            ("c44".to_owned(), line([7.57, -3.9938], [7.92, -3.9938])),
        ]);
        let linked = HashSet::from(["c8".to_owned()]);
        let region = |x: f64, y: f64| RegionView {
            inside: Some([x * 10.0, y * 10.0]),
            outer: None,
            rings: Vec::new(),
        };
        // The bottom inside the arc, the bottom's left end with the right
        // arm's foot (beyond c1), the arm inside the arc; beyond the arc: the
        // arm's corner down to c44, the frame's inside, the bottom's corner;
        // the square beside the corner, the frame's inside, the arm between
        // the rungs c27 and c28, outside everything.
        let regions = vec![
            region(4.0976, -4.0438),
            region(0.5824, -3.7806),
            region(7.5666, -3.6329),
            region(7.5828, -3.9171),
            region(7.5145, -3.9833),
            region(7.5474, -4.0470),
            region(7.6701, -4.0438),
            region(4.1957, -3.0468),
            region(7.545, -3.0),
            region(9.0, -5.0),
        ];
        let u = |piece_3_reversed: bool| {
            json!([{"loops": [{"outer": true, "curves": [
                walked("c23", 2, 2, true), walked("c8", 2, 4, false),
                walked("c24", 1, 2, true), walked("c21", 2, 2, false),
                walked("c44", 2, 3, false), walked("c26", 3, 4, piece_3_reversed),
                walked("c26", 2, 4, true), walked("c28", 1, 1, true),
                walked("c20", 2, 2, false), walked("c22", 1, 2, false),
                walked("c32", 1, 1, false)]}],
                "children": []}])
        };
        assert_eq!(
            mapped_linked(&u(true), &curves, &linked, &regions),
            Some((vec![0, 1, 2], true))
        );
        assert!(
            !mapped_linked(&u(false), &curves, &linked, &regions).is_some_and(|(_, exact)| exact)
        );
        // The cuts the records disagree with: the arc in 5 pieces, the inner
        // bottom and the inner right side in 3, c44 in 2.
        let of = |id: &str| Curve::of(&curves[id]).unwrap();
        let loop_curves = [
            "c23", "c8", "c24", "c21", "c44", "c26", "c28", "c20", "c22", "c32",
        ];
        let cuts = |id: &str| {
            let others: Vec<Curve> = loop_curves
                .iter()
                .filter(|o| **o != id)
                .map(|&o| of(o))
                .collect();
            pieces(&of(id), &others.iter().collect::<Vec<_>>()).len()
        };
        assert_eq!(
            ["c8", "c21", "c20", "c44", "c26", "c23"].map(cuts),
            [5, 3, 3, 2, 4, 2]
        );
    }
}
