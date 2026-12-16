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
//! against the listed curve pieces. A record names piece `piece` of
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
//! A loop that names a circle in pieces where nothing cuts it any more,
//! beside curves that meet the circle nowhere now (mitcad#5059: a circle
//! tangent to a pointed tip's lines, whose loop names the tip's rounding,
//! which a later change of the model moved off the circle), is the
//! circle alone: the curves apart from it are left out, and the selection
//! is inferred ([`curves::closed_apart`]).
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
    Curve, along_curves, bridges, closes, inside, joins, pieces, pieces_near_ends, uncovered,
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

/// A region of Mitcad's sketch as [`mapped_regions`] sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct RegionView {
    /// A point inside it (sketch mm).
    pub inside: Option<[f64; 2]>,
    /// The file's ids of the curves of its outer loop; None when one is
    /// Mitcad's own.
    pub outer: Option<Vec<String>>,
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
    mapped_with(loops, curves, &HashSet::new(), regions).map(|(found, exact, _)| (found, exact))
}

/// Whether [`mapped`]'s selection is *inferred* (the third value of
/// [`mapped_with`]), for the tests.
#[cfg(test)]
pub(crate) fn mapped_inferred(
    loops: &Value,
    curves: &HashMap<String, Geometry>,
    regions: &[RegionView],
) -> Option<bool> {
    mapped_with(loops, curves, &HashSet::new(), regions).map(|(_, _, inferred)| inferred)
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
/// curves were, and its regions were taken by the even-odd rule.
pub(crate) fn mapped_with(
    loops: &Value,
    curves: &HashMap<String, Geometry>,
    construction: &HashSet<String>,
    regions: &[RegionView],
) -> Option<(Vec<usize>, bool, bool)> {
    let profiles = profiles_of(loops)?;
    let mut out = BTreeSet::new();
    let mut exact = true;
    // Every profile not complete was closed where its deleted curves were.
    let mut inferred = true;
    for p in &profiles {
        let geometric =
            by_geometry(p, curves, construction, regions).filter(|(f, ..)| !f.is_empty());
        // Records numbered as the sketch was cut before a later edit: exact
        // where every reading of them that closes the loops selects the
        // same regions (mitcad#4545; a piece sticking out of the loop can
        // leave the rule above selecting nothing).
        let read = (!geometric.as_ref().is_some_and(|(_, complete, _)| *complete))
            .then(|| readings(p, curves, construction, regions))
            .flatten();
        if let Some(read) = read {
            out.extend(read);
            continue;
        }
        match geometric {
            Some((found, complete, bridged)) => {
                exact &= complete;
                inferred &= complete || bridged;
                out.extend(found);
            }
            None => {
                exact = false;
                inferred = false;
                out.extend(by_curves(p, regions));
            }
        }
    }
    // A sketch with one region has one choice: whatever the profile's
    // records say (a profile older than the sketch's last edit lists curves
    // the sketch has since replaced), the selection is that region.
    let exact = exact || (regions.len() == 1 && !out.is_empty());
    let inferred = inferred && !exact;
    (!out.is_empty()).then(|| (out.into_iter().collect(), exact, inferred))
}

/// The regions inside a profile's loops, whether every record of its
/// loops took part (found in the sketch, its piece numbered), and whether
/// the loops that did not are each one closed with lines where its records
/// of curves the sketch no longer has were (inferred, mitcad#4267); None
/// when a curve it lists that the sketch has is no line, arc or circle.
fn by_geometry(
    p: &Profile,
    curves: &HashMap<String, Geometry>,
    construction: &HashSet<String>,
    regions: &[RegionView],
) -> Option<(Vec<usize>, bool, bool)> {
    // The curves of the whole profile, and of the whole sketch, for the
    // records whose curve the other curves of their loop do not cut into
    // as many pieces as the file counts (built when one needs them).
    let mut profile_cutters: Option<Vec<(String, Curve)>> = None;
    let mut sketch_cutters: Option<Vec<(String, Curve)>> = None;
    let mut listed = Vec::new();
    let mut complete = true;
    // Loops not complete that were closed with lines in place of the
    // curves the sketch no longer has, and loops not complete otherwise.
    let mut inferred = false;
    let mut unknown = false;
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
                    format!(
                        "{} {}/{}",
                        r.id.as_deref().unwrap_or("?"),
                        r.piece,
                        r.pieces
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
        // Curves the loop lists every piece of (see `whole_curves`), each
        // taken once as the whole curve.
        let whole = whole_curves(&l.pieces);
        let mut whole_taken: HashSet<&str> = HashSet::new();
        // Whether a record names a closed curve (a circle) that the file
        // counts in pieces and that nothing cuts now: neither the loop's
        // curves nor any other set (mitcad#5059, see below).
        let mut stale_whole = false;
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
                    walk.push(if r.reversed { (b, a) } else { (a, b) });
                    listed.push((c.clone(), 0.0, 1.0));
                }
                continue;
            }
            let others: Vec<&Curve> = known
                .iter()
                .filter(|(o, _)| o.id != r.id)
                .map(|(_, c)| c)
                .collect();
            let mut all = pieces(c, &others);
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
                stale_whole |= matched == "no cuts" && c.is_closed() && all.len() == 1;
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
            listed.extend(lines);
            bridged = true;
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
        return Some((Vec::new(), false, false));
    }
    Some((
        regions
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                r.inside
                    .is_some_and(|q| inside(&listed, [q[0] / 10.0, q[1] / 10.0]))
            })
            .map(|(i, _)| i)
            .collect(),
        complete,
        inferred && !unknown,
    ))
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
    type Option3 = Option<(Curve, f64, f64)>;
    // Per loop, per record of a curve the sketch has: its readings.
    let mut loops: Vec<Vec<Vec<Option3>>> = Vec::new();
    for l in &p.loops {
        // A hole whose curves are all gone is no hole (as in
        // [`by_geometry`]).
        if !l.outer && !l.pieces.is_empty() && l.pieces.iter().all(|r| r.id.is_none()) {
            continue;
        }
        // (A curve of a kind the rule does not follow refuses the readings;
        // a record of a curve the sketch no longer has is left out.)
        let mut known: Vec<(&Piece, Curve)> = Vec::new();
        for r in &l.pieces {
            if let Some(g) = r.id.as_deref().and_then(|id| curves.get(id)) {
                known.push((r, Curve::of(g)?));
            }
        }
        let mut records = Vec::new();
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
                }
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
            let numbered = [&others, &in_profile, &in_sketch]
                .into_iter()
                .flat_map(|set| [pieces(c, set), pieces_near_ends(c, set)])
                .find(|cuts| cuts.len() == r.pieces);
            let options: Vec<Option3> = match numbered {
                Some(cuts) => {
                    let &(t0, t1) = cuts.get(r.piece.checked_sub(1)?)?;
                    vec![Some((c.clone(), t0, t1))]
                }
                None => {
                    if c.is_numeric() || in_sketch.iter().any(|o| o.is_numeric()) {
                        return None;
                    }
                    pieces(c, &in_sketch)
                        .into_iter()
                        .map(|(t0, t1)| Some((c.clone(), t0, t1)))
                        .chain([None])
                        .collect()
                }
            };
            records.push(options);
        }
        loops.push(records);
    }
    let count = loops
        .iter()
        .flatten()
        .try_fold(1usize, |n, o| n.checked_mul(o.len()))?;
    if count > MAX_READINGS || loops.iter().all(Vec::is_empty) {
        return None;
    }
    let mut chosen: Option<Vec<usize>> = None;
    let mut choice = vec![0usize; loops.iter().map(Vec::len).sum()];
    for _ in 0..count {
        let mut k = 0;
        let mut all: Vec<(Curve, f64, f64)> = Vec::new();
        let mut closed = true;
        for l in &loops {
            let mut listed: Vec<(Curve, f64, f64)> = Vec::new();
            for options in l {
                if let Some(piece) = &options[choice[k]] {
                    listed.push(piece.clone());
                }
                k += 1;
            }
            let listed = once(listed);
            closed &= closes_once(&listed);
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
                    return None;
                }
                _ => chosen = Some(found),
            }
        }
        // The next reading.
        let sizes = loops.iter().flatten().map(Vec::len);
        for (digit, size) in choice.iter_mut().zip(sizes) {
            *digit += 1;
            if *digit < size {
                break;
            }
            *digit = 0;
        }
    }
    if crate::tracing() {
        eprintln!("import: profile readings ({count}) that close its loops select {chosen:?}");
    }
    chosen.filter(|c| !c.is_empty())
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
        };
        // The square (the line ending in it does not split it), and a
        // region outside it.
        let regions = vec![region(3.0, 1.0), region(-1.0, 2.0)];
        let loops = json!([{"loops": [{"outer": true, "curves": [
            rec("c0", 1), rec("c1", 1), rec("c2", 1), rec("c3", 1), rec("c5", 1)]}],
            "children": []}]);
        assert_eq!(mapped(&loops, &curves, &regions), Some((vec![0], true)));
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
        // curve stands in, and nothing it selects is exact.
        let open = json!([{"loops": [
            {"outer": true, "curves": [rec("c0", 1), rec_n("c6", 2, 3), rec("c2", 1),
                                       rec("c3", 1)]},
            {"outer": false, "curves": [rec("c4", 1)]}], "children": []}]);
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
        };
        let regions = vec![region(2.0, 2.0), region(-1.0, 2.0), region(4.5, 2.0)];
        let loops = json!([{"loops": [{"outer": true, "curves": [
            rec("c0", 1), rec_n("c7", 1, 2), rec_n("c1", 2, 2), rec_n("c1", 1, 2),
            rec_n("c2", 1, 2), rec_n("c8", 2, 2), rec_n("c2", 2, 2), rec("c3", 1)]}],
            "children": []}]);
        assert_eq!(mapped(&loops, &curves, &regions), Some((vec![0], true)));
        let open = json!([{"loops": [{"outer": true, "curves": [
            rec("c0", 1), rec_n("c7", 1, 2), rec_n("c1", 2, 2), rec_n("c1", 1, 2),
            rec_n("c2", 1, 2), rec_n("c8", 2, 2), rec_n("c2", 2, 2)]}], "children": []}]);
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
        };
        let regions = vec![region(2.0, 2.0), region(-1.0, 2.0)];
        let gone = json!({"primary": 9, "secondary": 0, "piece": 1, "pieces": 1});
        let loops = json!([{"loops": [{"outer": true, "curves": [
            gone, rec("c0", 1), rec("c1", 1), rec_n("c2", 2, 2)]}], "children": []}]);
        assert_eq!(mapped(&loops, &curves, &regions), Some((vec![0], false)));
        assert_eq!(mapped_inferred(&loops, &curves, &regions), Some(true));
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

    #[test]
    fn a_sketch_of_one_region_selects_it_whatever_the_records_say() {
        // A profile older than the sketch's last edit: its records name
        // curves the sketch no longer has. The one region is the choice.
        let region = |outer: &[&str]| RegionView {
            inside: Some([0.0, 0.0]),
            outer: Some(outer.iter().map(|s| s.to_string()).collect()),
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
}
