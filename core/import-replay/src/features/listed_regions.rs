// SPDX-License-Identifier: MIT
//! The regions an extrusion's file lists, taken as its own choice where the
//! stored bodies agree with them (the `.sldprt` import's
//! `_profile_listed_check`, mitcad#5499).
//!
//! The part reader reads the regions or contours a `.sldprt` extrusion's
//! chooser lists (`core/sldprt`'s `history::contours`): a first use's in its
//! sketch's span, a later use's contours after its instance node, regions
//! whose edges are pieces of the sketch's curves (a point inside each), and
//! the regions' boxes (fitted within the sketch's plane, mitcad#5733; a
//! box that fits none says whether it shares a corner with the nearest
//! region's, a region grown or shrunk from that corner since, mitcad#5774); a
//! chooser that lists regions and contours too comes as both
//! (`regions_and_contours`, mitcad#5733). A list may be stale (a later edit
//! of the sketch), so it is taken only where the stored bodies agree with
//! it, region by region, at the points and depths the choice by the stored bodies
//! ([`Importer::filled_set`]) looks at (an addition's across its own reach
//! where nothing is new near its sketch, mitcad#7117):
//!
//! - an addition: every listed region holds new material (the stored
//!   bodies' material where there was none before it) at a quarter of its
//!   points, unless something after it may have emptied it (a later cut
//!   that lists that region of the same sketch, a wall of a later cut or
//!   hole in it, an item whose reach is not known, or new material beneath
//!   the deepest later cut where every later cut's reach is told); no
//!   region it does not list has new material;
//! - a cut: every listed region is emptied (fewer than half of its points
//!   with material before it keep material in the stored bodies) or had no
//!   material before it; no region it does not list is emptied, unless
//!   something after it may have emptied it and none of the cut's own walls
//!   lies in it (a wall the stored faces name after this cut shows that it
//!   emptied the region, whatever comes later; the list is then one the
//!   file kept from before an edit, mitcad#6526). Where a region box the
//!   file lists fits no region of the sketch, the list is known to be short
//!   of a region, and nothing after the cut excuses one it does not list;
//!   nor may one it does not list, without material at the tested points,
//!   hold a wall of the cut's own on the stored bodies (corner pieces beside
//!   a bore, all of them one region of the sketch with the open bore;
//!   mitcad#6490).
//!
//! A later addition that takes regions of the same sketch as its file lists
//! them (`_profile_listed`) accounts for the new material in those, where
//! this one's list reads by its edges too (mitcad#2930: two bosses of one
//! sketch, 8 mm and 4 mm high, each listing its own outline; the first was
//! given both). So does one whose list is checked as this one's is
//! (`_profile_listed_check`), read by its edges or by a point inside each
//! region, not by boxes (mitcad#6526: a mount's two bosses of one sketch, the
//! second's regions named by points: the first's list was refused for the
//! material the second adds, and it was given the whole sketch). A list that
//! names some regions by points and the others by boxes
//! (`points_and_boxes`, mitcad#7117) counts as read by its edges there where
//! each of its boxes fits a region.
//!
//! The file's regions are closed by the edges of the face the sketch lies on
//! too; MitCad's sketch keeps one region whatever face edges cross it, and
//! the pieces they cut it into beside it. Where a box the file keeps fits no
//! region but such a piece, the region is looked at as its pieces, and the
//! piece is the one listed (mitcad#7117: a circle through a block's four
//! corners, of whose disc the file lists the segment past one side; the
//! whole disc covered the faces two later holes start on). A region the file
//! closes by such an edge comes with a point beside one of its curves and its
//! box both (mitcad#7130): the point tells the sketch's region, which the
//! box cannot where an edit of the sketch left it stale, and the box the
//! piece of that region, which the point cannot, as it may lie past the
//! face's edge.
//!
//! Any other later addition does not excuse a region: new material in a region it
//! does not list, or a listed one the stored bodies keep, may be that
//! later item's or a stale list's, which the stored bodies do not tell
//! apart; the choice by the stored bodies stays (three parts whose first
//! extrusion's list, a point or a box, picked one region while a later
//! extrusion or pattern hid the rest, replayed to another body).
//!
//! Where they agree, the listed regions are the extrusion's first set
//! (exact: the file's own choice; an addition's listed region that the
//! edges of the face its sketch lies on cut into pieces, one empty in the
//! stored bodies, comes in as its filled pieces where nothing after it
//! empties material, as the choice by the stored bodies takes it, and the
//! set is then not exact), its extent going the way the file reads
//! it (as the decoded loops' set does: a boss joined to an imported body,
//! its new material on one side only, turned to that side replayed to
//! another body); where they do not, why (the first region that disagrees,
//! its area and its points), and the extrusion is chosen by the stored
//! bodies as before.
//!
//! A later use's cut whose listed regions are taken as they are
//! (`_profile_listed`, mitcad#5199), after which nothing empties or adds
//! material, goes through the same check: the regions of its sketch it
//! does not list that the stored bodies show emptied, with material before
//! it, are added to it (nothing else can empty them), and the set is not
//! exact; where it adds none, the listed set stays as it was.
//!
//! A later use whose chooser lists contours besides the regions it takes
//! as they are (`_profile_listed_contours`, mitcad#5769) has the regions
//! those contours bound checked alone (`as_is` in the list: the regions
//! taken as they are, which are not checked, nor are the regions it does
//! not list): each must agree as above. Where they do, they are added to
//! its regions as the file's own choice (exact; the sign's letters cut,
//! whose three contours are the three regions it empties besides its
//! letters); where one does not (the sign's band and logo cuts, whose
//! contours bound regions the stored bodies keep full), its regions are
//! taken alone, as before.

use serde_json::Value;

use super::{
    CUT_DEPTHS, FILLED_DEPTHS, LaterRemovals, Region, RegionSet, SketchFrame,
    beyond_what_was_there, depths_across, fine_loops, in_loops, in_polygon, inside_both_ways,
    interior_points, region_samples, rounded_corner, with_face_pieces,
};
use crate::{Importer, geom};

/// How near a region's box (its centre, and its diagonal's length) lies to
/// a box the file keeps for a listed region: this share of the file's
/// diagonal and [`BOX_MM`] more. The part reader found the file's boxes
/// within 1 % of the regions' face boxes.
const BOX_SHARE: f64 = 0.02;
/// See [`BOX_SHARE`] (mm).
const BOX_MM: f64 = 0.05;

/// One side's material test over every region (indices into the sampled
/// regions): an addition's filled and new regions, a cut's emptied and
/// vacant ones, and each region's points (those with material, those
/// kept or filled).
struct SideTest {
    evidence: usize,
    /// An addition: the stored bodies fill it; a cut: it was emptied.
    changed: Vec<bool>,
    /// An addition: new material in it; a cut: as `changed`.
    new: Vec<bool>,
    /// A cut: no material before it at any point.
    vacant: Vec<bool>,
    /// Per region: how many of its points tell (an addition: all; a cut:
    /// those with material before it) and how many of those keep the
    /// stored bodies' material (a cut) or hold new material (an addition).
    counts: Vec<(usize, usize)>,
}

/// A point the part reader keeps in sketch space (cm), in the regions' mm.
fn sketch_point(p: &Value) -> Option<[f64; 2]> {
    Some([p[0].as_f64()? * 10.0, p[1].as_f64()? * 10.0])
}

/// A region box as the part reader keeps it (its centre in the part's space
/// and its diagonal, cm), in mm.
fn file_box(b: &Value) -> Option<([f64; 3], f64)> {
    let centre: Vec<f64> = b["centre"]
        .as_array()?
        .iter()
        .filter_map(Value::as_f64)
        .map(|v| v * 10.0)
        .collect();
    Some((centre.try_into().ok()?, b["diagonal"].as_f64()? * 10.0))
}

/// Which of a region's pieces an entry of a list stands for that tells the
/// region by a point and its piece by a box (`listed`: the box's centre and
/// diagonal, mm; mitcad#7130): of the regions looked at (`boxes`, and in
/// `parents` the key of the region each is a piece of), the one with the
/// point is `held`; the piece of the same region whose box fits, else `held`
/// itself.
fn piece_told(
    held: usize,
    parents: &[Option<String>],
    boxes: &[([f64; 3], f64)],
    listed: Option<([f64; 3], f64)>,
    normal: [f64; 3],
) -> usize {
    let (Some((centre, diagonal)), Some(_)) = (listed, &parents[held]) else {
        return held;
    };
    let pieces: Vec<usize> = (0..boxes.len())
        .filter(|&i| parents[i] == parents[held])
        .collect();
    let theirs: Vec<([f64; 3], f64)> = pieces.iter().map(|&i| boxes[i]).collect();
    fitting_box(&theirs, centre, diagonal, normal).map_or(held, |k| pieces[k])
}

/// The points inside regions a list names regions by (mm): those of a list
/// of `points`, and of one of `points_and_boxes` where a region has one.
fn listed_points(list: &Value) -> Vec<[f64; 2]> {
    let entries = list["value"].as_array().map_or(&[][..], Vec::as_slice);
    match list["kind"].as_str() {
        Some("points") => entries.iter().filter_map(sketch_point).collect(),
        Some("points_and_boxes") => entries
            .iter()
            .filter_map(|e| sketch_point(&e["point"]))
            .collect(),
        _ => Vec::new(),
    }
}

/// Whether the point `p` (sketch space, mm) lies in a region.
fn holds_point(r: &Region, p: [f64; 2]) -> bool {
    in_polygon(&r.outline, p) && !r.holes.iter().any(|h| in_polygon(h, p))
}

/// A region's lowest and highest corner on a sketch at `frame` (mm).
fn extent(r: &Region, frame: &SketchFrame) -> ([f64; 3], [f64; 3]) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for &p in &r.outline {
        let q = frame.point(p);
        lo = std::array::from_fn(|k| lo[k].min(q[k]));
        hi = std::array::from_fn(|k| hi[k].max(q[k]));
    }
    (lo, hi)
}

/// The centre and the diagonal of the box between two corners.
fn centre_and_diagonal((lo, hi): ([f64; 3], [f64; 3])) -> ([f64; 3], f64) {
    (geom::scale(geom::add(lo, hi), 0.5), geom::distance(lo, hi))
}

/// The pieces (indices into `pieces`, each its box's centre and diagonal)
/// that boxes the file lists (`listed`) fit where they fit no whole region
/// (`whole`), on a sketch plane of unit normal `normal` ([`fitting_box`]).
/// The file's regions are closed by the edges of the face the sketch lies on,
/// where MitCad's sketch keeps one region whatever face edges cross it
/// *(mitcad#7117: a circle through a block's four corners, the file listing
/// the one segment of its disc past the block's side)*.
fn pieces_listed(
    whole: &[([f64; 3], f64)],
    pieces: &[([f64; 3], f64)],
    listed: &[([f64; 3], f64)],
    normal: [f64; 3],
) -> Vec<usize> {
    listed
        .iter()
        .filter(|(centre, diagonal)| fitting_box(whole, *centre, *diagonal, normal).is_none())
        .filter_map(|(centre, diagonal)| fitting_box(pieces, *centre, *diagonal, normal))
        .collect()
}

/// Each region's box (index into `boxes`: each region's box centre and
/// diagonal, mm) against the box the file keeps (`centre`, `diagonal`,
/// mm): how far its centre lies from the file's within the sketch's plane
/// (`normal`, a unit vector) and how far their diagonals differ. Along the
/// normal the centres are not compared: a part copied from another whose
/// sketch's plane moved since keeps its regions' boxes on the old plane
/// (mitcad#5733: three sprocket parts' boxes 11 mm off along the normal,
/// their regions where the boxes are within the plane), and a region's
/// box on a plane that moved along its normal keeps its diagonal.
fn box_offsets(
    boxes: &[([f64; 3], f64)],
    centre: [f64; 3],
    diagonal: f64,
    normal: [f64; 3],
) -> impl Iterator<Item = (usize, f64, f64)> + '_ {
    boxes.iter().enumerate().map(move |(i, (c, d))| {
        let apart = geom::sub(*c, centre);
        let within = geom::sub(apart, geom::scale(normal, geom::dot(apart, normal)));
        (i, geom::norm(within), (d - diagonal).abs())
    })
}

/// The region (index into `boxes`, see [`box_offsets`]) whose box fits the
/// box the file keeps (`centre`, `diagonal`, mm) best within the sketch's
/// plane (`normal`), within [`BOX_SHARE`] and [`BOX_MM`]; None where none
/// fits (a box a later edit of the sketch left stale).
fn fitting_box(
    boxes: &[([f64; 3], f64)],
    centre: [f64; 3],
    diagonal: f64,
    normal: [f64; 3],
) -> Option<usize> {
    let near = BOX_SHARE * diagonal + BOX_MM;
    box_offsets(boxes, centre, diagonal, normal)
        .filter(|&(_, off, longer)| off <= near && longer <= near)
        .min_by(|a, b| (a.1 + a.2).total_cmp(&(b.1 + b.2)))
        .map(|(i, ..)| i)
}

/// Where a box the file keeps fits no region (see [`fitting_box`]): by how
/// much the nearest region's box misses it, in words (its centre's
/// distance within the sketch's plane and the diagonals' difference, mm),
/// and whether the two boxes share a corner ([`shares_corner`], with the
/// regions' boxes' corners `extents`, each region's lowest and highest
/// corner in mm; none told where `extents` does not have the region);
/// None where the sketch has no region.
fn box_miss(
    boxes: &[([f64; 3], f64)],
    centre: [f64; 3],
    diagonal: f64,
    normal: [f64; 3],
    extents: &[([f64; 3], [f64; 3])],
) -> Option<String> {
    let (i, off, longer) = box_offsets(boxes, centre, diagonal, normal)
        .min_by(|a, b| (a.1 + a.2).total_cmp(&(b.1 + b.2)))?;
    let corner = extents
        .get(i)
        .is_some_and(|&(lo, hi)| shares_corner(lo, hi, centre, diagonal, normal));
    let allowed = BOX_SHARE * diagonal + BOX_MM;
    Some(if corner {
        format!(
            "the nearest region's box is {off:.2} mm off it within the sketch's plane, its diagonal {longer:.2} mm apart, more than the {allowed:.2} mm allowed; the two boxes share a corner: the region grew or shrank from that corner after the file kept its box"
        )
    } else {
        format!(
            "the nearest region's box is {off:.2} mm off it within the sketch's plane, its diagonal {longer:.2} mm apart, more than the {allowed:.2} mm allowed"
        )
    })
}

/// Whether the box the file keeps (`centre`, `diagonal`, mm) and a region's
/// box (its lowest and highest corner `lo` and `hi`, mm) share a corner
/// within the sketch's plane (`normal`), within [`BOX_SHARE`] and
/// [`BOX_MM`]: a box with that corner and the file's centre, on the
/// region's side of the corner, has the file's diagonal. So a region whose
/// side moved while the opposite corner stayed (a length edited from the
/// sketch's origin) after the file kept its box: the centres are then half
/// the change apart, and the diagonals at most the change (mitcad#5774:
/// 162 of the corpus' 335 boxes that fit no region are half their
/// diagonals' difference off, 154 of them a first extrusion's box 498.5 mm
/// across). Along the normal the centres are not compared, as in
/// [`box_offsets`].
fn shares_corner(
    lo: [f64; 3],
    hi: [f64; 3],
    centre: [f64; 3],
    diagonal: f64,
    normal: [f64; 3],
) -> bool {
    let near = BOX_SHARE * diagonal + BOX_MM;
    let mid = geom::scale(geom::add(lo, hi), 0.5);
    // The file's centre moved onto the region box's plane along the normal.
    let apart = geom::sub(centre, mid);
    let centre = geom::sub(centre, geom::scale(normal, geom::dot(apart, normal)));
    (0..8).any(|k: usize| {
        let corner: [f64; 3] =
            std::array::from_fn(|a| if (k >> a) & 1 == 1 { hi[a] } else { lo[a] });
        // The file's box lies on the same side of the corner as the
        // region's, along every axis it spans.
        let same_side = (0..3).all(|a| {
            let f = centre[a] - corner[a];
            f.abs() <= near || f * (mid[a] - corner[a]) > 0.0
        });
        same_side && (2.0 * geom::distance(corner, centre) - diagonal).abs() <= near
    })
}

/// One sampled region of the sketch in [`disagreement`]: its area (mm²),
/// whether the file lists it, its side's material test ([`SideTest`]),
/// whether a later item may have emptied it, whether it is checked (a
/// later use's region taken as it is, or a region it does not list where
/// only its contours' regions are checked, is not; mitcad#5769), and
/// whether the list is short of a region (a box it lists fits none,
/// mitcad#6490).
#[derive(Debug, Clone, Copy)]
struct Seen {
    area: f64,
    listed: bool,
    changed: bool,
    new: bool,
    vacant: bool,
    counts: (usize, usize),
    emptied_later: bool,
    /// An addition: a later one takes the region by its file's list.
    filled_later: bool,
    checked: bool,
    short_list: bool,
    /// A cut: one of its own walls on the stored bodies lies in the region
    /// (mitcad#6490, mitcad#6526).
    own_wall: bool,
}

impl Default for Seen {
    fn default() -> Self {
        Seen {
            area: 0.0,
            listed: false,
            changed: false,
            new: false,
            vacant: false,
            counts: (0, 0),
            emptied_later: false,
            filled_later: false,
            checked: true,
            short_list: false,
            own_wall: false,
        }
    }
}

/// The first region whose material in the stored bodies disagrees with the
/// file's list (see the module docs), in words: what the region is, by
/// its area, and at how many of its points; None where all agree. `cut`
/// tells a cut from an addition; a region not `checked` never disagrees.
fn disagreement(cut: bool, seen: &[Seen]) -> Option<String> {
    seen.iter().filter(|r| r.checked).find_map(|r| {
        let (area, (with, hits)) = (r.area, r.counts);
        if cut {
            if r.listed && !r.changed && !r.vacant {
                Some(format!(
                    "a region of {area:.1} mm2 it lists keeps its material in the stored bodies at {hits} of its {with} points with material before it"
                ))
            } else if !r.listed && r.changed && r.own_wall {
                Some(format!(
                    "a region of {area:.1} mm2 it does not list is emptied in the stored bodies at {} of its {with} points with material before it, and a wall of this cut lies in it",
                    with - hits
                ))
            } else if !r.listed && r.changed && r.emptied_later && r.short_list {
                Some(format!(
                    "a region of {area:.1} mm2 it does not list is emptied in the stored bodies at {} of its {with} points with material before it, and a region it lists is not found in the sketch",
                    with - hits
                ))
            } else if !r.listed && r.vacant && r.own_wall && r.short_list {
                Some(format!(
                    "a region of {area:.1} mm2 it does not list holds a wall of this cut in the stored bodies, and a region it lists is not found in the sketch"
                ))
            } else if !r.listed && r.changed && !r.emptied_later {
                Some(format!(
                    "a region of {area:.1} mm2 it does not list is emptied in the stored bodies at {} of its {with} points with material before it, and nothing after it empties material there",
                    with - hits
                ))
            } else {
                None
            }
        } else if r.listed && !r.new && !r.emptied_later {
            Some(format!(
                "a region of {area:.1} mm2 it lists holds new material in the stored bodies at {hits} of its {with} points only, and nothing after it empties material there"
            ))
        } else if !r.listed && r.new && !r.filled_later {
            Some(format!(
                "a region of {area:.1} mm2 it does not list holds new material in the stored bodies at {hits} of its {with} points"
            ))
        } else {
            None
        }
    })
}

impl<K: crate::ImportKernel> Importer<'_, K> {
    /// The regions the file lists for the extrusion of sketch `sketch`
    /// (`listed`: the part reader's `_profile_listed_check`, its `kind` and
    /// `value`), as its first set where the stored bodies agree with them
    /// (see the module docs); else why not. `reach` is a cut's one-side
    /// distance (mm), `walls` points beside its own walls on the stored
    /// bodies (mm), `later` what the items after it may change. `rest`:
    /// a later use's cut whose listed regions are taken as they are; where
    /// nothing after it empties or adds material, the regions the stored
    /// bodies show it emptied besides them are added (the set is then not
    /// exact). `listed["as_is"]`, where given, holds the loops of the
    /// regions a later use takes as they are, which `value` lists too: only
    /// the other regions it lists are checked (mitcad#5769).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn listed_set(
        &mut self,
        listed: &Value,
        sketch: i64,
        operation: &str,
        reach: Option<f64>,
        walls: &[[f64; 3]],
        later: &LaterRemovals,
        rest: bool,
    ) -> Result<RegionSet, String> {
        self.cut_both_sides = false;
        let cut = operation == "cut";
        if !matches!(operation, "join" | "new_body" | "cut") {
            return Err("only an extrusion that adds or cuts material is checked".to_owned());
        }
        if self.oracle.enabled && !self.past_states {
            return Err("the history's states settle its regions".to_owned());
        }
        let kind = listed["kind"].as_str().unwrap_or_default();
        let value = &listed["value"];
        // A later use's regions taken as they are, listed in `value` with
        // the regions its contours bound (`as_is`, mitcad#5769): only those
        // other regions are checked.
        let as_is: Option<Vec<String>> = match listed.get("as_is") {
            Some(loops) => Some(
                self.mapped_set_of(loops, sketch)
                    .filter(|s| s.exact)
                    .ok_or("the regions it takes as they are do not map exactly onto the sketch's regions")?
                    .keys,
            ),
            None => None,
        };
        let by_loops = match kind {
            "regions" | "contours" | "regions_and_contours" => {
                let set = self
                    .mapped_set_of(value, sketch)
                    .ok_or("the regions it lists select none of the sketch's regions")?;
                if !set.exact {
                    return Err(
                        "the regions it lists do not map exactly onto the sketch's regions"
                            .to_owned(),
                    );
                }
                Some(set.keys)
            }
            "points" | "boxes" | "points_and_boxes" => None,
            _ => return Err("the kind of list it keeps is not known".to_owned()),
        };
        // The regions later cuts of this sketch list (each its keys).
        let later_listed: Vec<String> = later
            .listed
            .iter()
            .filter(|(s, _)| *s == sketch)
            .filter_map(|(_, loops)| self.mapped_set_of(loops, sketch))
            .flat_map(|s| s.keys)
            .collect();
        // Those later additions take as their file lists them, where this
        // one's list reads by its edges too (a point or a box may stand for
        // one piece of a region only).
        let later_filled: Vec<String> = later
            .filled
            .iter()
            .filter(|(s, _)| *s == sketch && !cut && kind == "regions")
            .filter_map(|(_, loops)| self.mapped_set_of(loops, sketch))
            .filter(|s| s.exact)
            .flat_map(|s| s.keys)
            .collect();
        let later_checked: Vec<&Value> = later
            .filled_checked
            .iter()
            .filter(|(s, _)| *s == sketch && !cut && kind != "boxes")
            .map(|(_, listed)| listed)
            .collect();
        let later_filled: Vec<String> = later_filled
            .into_iter()
            .chain(
                later_checked
                    .iter()
                    .filter(|l| {
                        matches!(
                            l["kind"].as_str(),
                            Some("regions" | "contours" | "regions_and_contours")
                        )
                    })
                    .filter_map(|l| self.mapped_set_of(&l["value"], sketch))
                    .filter(|s| s.exact)
                    .flat_map(|s| s.keys),
            )
            .collect();
        let filled_points: Vec<[f64; 2]> = later_checked
            .iter()
            .flat_map(|l| listed_points(l))
            .collect();
        // A later cut listing regions of another sketch, its walls not read:
        // where it reached is not told here.
        let elsewhere = later.listed_unwalled.iter().any(|s| *s != sketch);
        let info = self
            .sketches
            .get(&sketch)
            .ok_or("its sketch was not imported")?;
        let output = self
            .doc
            .sketch_output(info.uid)
            .ok_or("its sketch has no regions")?;
        let mut regions = output.region_info.clone();
        // The pieces the edges of the face the sketch lies on cut out of
        // its regions (see [`Importer::filled_set`]).
        let mut earlier = output.own.earlier().to_vec();
        // (Looked at from where the extrusion starts.)
        let frame = self.at_region_start(output.frame);
        // (The frame's axes are unit vectors; unit again so that a frame of
        // a scaled sketch measures within its plane too.)
        let plane = geom::unit(geom::normal(&frame)).unwrap_or([0.0, 0.0, 0.0]);
        // A region box the file keeps that fits none of the sketch's regions
        // but one of those pieces lists that piece: its region is looked at
        // as its pieces (mitcad#7117). Each piece's region's key.
        let mut parents: Vec<Option<String>> = vec![None; regions.len()];
        if matches!(kind, "boxes" | "points_and_boxes") && !earlier.is_empty() {
            let whole = regions.len();
            let (all, parent) = with_face_pieces(&regions, &earlier);
            let boxes: Vec<([f64; 3], f64)> = all
                .iter()
                .map(|r| centre_and_diagonal(extent(r, &frame)))
                .collect();
            let split: Vec<usize> = value
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|entry| {
                    let listed = [file_box(entry)?];
                    let piece =
                        *pieces_listed(&boxes[..whole], &boxes[whole..], &listed, plane).first()?;
                    let of = parent[whole + piece]?;
                    // (With a point inside it too, a piece of the region
                    // that holds the point only.)
                    sketch_point(&entry["point"])
                        .is_none_or(|p| holds_point(&all[of], p))
                        .then_some(of)
                })
                .collect();
            if !split.is_empty() {
                if crate::tracing() {
                    eprintln!(
                        "import:   region boxes the file lists fit pieces the face's edges cut out of regions of {:?} mm2: looked at as their pieces",
                        split.iter().map(|&i| all[i].area).collect::<Vec<_>>()
                    );
                }
                let taken: Vec<usize> = (0..all.len())
                    .filter(|&i| match parent[i] {
                        None => !split.contains(&i),
                        Some(of) => split.contains(&of),
                    })
                    .collect();
                parents = taken
                    .iter()
                    .map(|&i| parent[i].map(|of| all[of].profile.key.to_string()))
                    .collect();
                earlier = (whole..all.len())
                    .filter(|&i| parent[i].is_some_and(|of| !split.contains(&of)))
                    .map(|i| all[i].clone())
                    .collect();
                regions = taken.iter().map(|&i| all[i].clone()).collect();
            }
        }
        let (regions, earlier, parents) = (regions, earlier, parents);
        let key = |i: usize| regions[i].profile.key.to_string();
        // Whether a later item's list names the region, or the region its
        // piece lies in.
        let named_in = |keys: &[String], i: usize| {
            keys.contains(&key(i)) || parents[i].as_ref().is_some_and(|k| keys.contains(k))
        };
        let holds = |i: usize, p: [f64; 2]| holds_point(&regions[i], p);
        // Whether a box the file lists fits no region.
        let mut short_list = false;
        let mut chosen: Vec<usize> = match (kind, &by_loops) {
            (_, Some(keys)) => (0..regions.len())
                .filter(|&i| keys.contains(&key(i)))
                .collect(),
            ("points", None) => value
                .as_array()
                .ok_or("its regions' points were not read")?
                .iter()
                .map(|p| {
                    // Sketch cm to the regions' mm.
                    let p = [p[0].as_f64()? * 10.0, p[1].as_f64()? * 10.0];
                    (0..regions.len()).find(|&i| holds(i, p))
                })
                .collect::<Option<Vec<usize>>>()
                .ok_or("a region it lists by a point inside it is none of the sketch's regions")?,
            _ => {
                // Boxes: the region whose box fits each; a box that fits
                // none (left stale by a later edit of the sketch) is not
                // used. A region read by a point inside it (among boxes,
                // `points_and_boxes`): the region that holds it, or the piece
                // of it that its box fits where the region is looked at as
                // its pieces.
                let boxes = value.as_array().ok_or("its regions' boxes were not read")?;
                let extents: Vec<([f64; 3], [f64; 3])> =
                    regions.iter().map(|r| extent(r, &frame)).collect();
                let region_boxes: Vec<([f64; 3], f64)> =
                    extents.iter().map(|&e| centre_and_diagonal(e)).collect();
                let mut fitting = Vec::new();
                let mut missed: Option<String> = None;
                for b in boxes {
                    if let Some(p) = sketch_point(&b["point"]) {
                        let held = (0..regions.len()).find(|&i| holds(i, p)).ok_or(
                            "a region it lists by a point inside it is none of the sketch's regions",
                        )?;
                        fitting.push(piece_told(
                            held,
                            &parents,
                            &region_boxes,
                            file_box(b),
                            plane,
                        ));
                        continue;
                    }
                    let Some((centre, diagonal)) = file_box(b) else {
                        continue;
                    };
                    match fitting_box(&region_boxes, centre, diagonal, plane) {
                        Some(i) => fitting.push(i),
                        None => {
                            short_list = true;
                            let miss = box_miss(&region_boxes, centre, diagonal, plane, &extents);
                            if crate::tracing() {
                                eprintln!(
                                    "import:   a region box the file lists fits none of the sketch's regions (diagonal {diagonal:.2} mm{}): not used",
                                    miss.as_ref().map_or(String::new(), |m| format!("; {m}"))
                                );
                            }
                            missed = missed.or(miss);
                        }
                    }
                }
                if fitting.is_empty()
                    && let Some(miss) = missed
                {
                    return Err(format!(
                        "none of the region boxes it lists fits a region of the sketch ({miss})"
                    ));
                }
                fitting
            }
        };
        chosen.sort_unstable();
        chosen.dedup();
        if chosen.is_empty() {
            return Err("it lists none of the sketch's regions".to_owned());
        }
        // A later use's regions taken as they are (`as_is`, mitcad#5769):
        // only the regions its contours add are checked, and there must be
        // some.
        let fixed: Vec<usize> = as_is.as_ref().map_or_else(Vec::new, |keys| {
            (0..regions.len())
                .filter(|&i| keys.contains(&key(i)))
                .collect()
        });
        let only_contours = as_is.is_some();
        if only_contours && chosen.iter().all(|i| fixed.contains(i)) {
            return Err("its contours add no region to those it takes as they are".to_owned());
        }
        let mut depths: Vec<f64> = match (cut, reach) {
            (false, _) => FILLED_DEPTHS.to_vec(),
            (true, Some(d)) if d > 1e-6 => depths_across(d),
            (true, _) => CUT_DEPTHS.to_vec(),
        };
        let inner = interior_points(&regions);
        let at: Vec<usize> = (0..regions.len()).filter(|&i| inner[i].is_some()).collect();
        let samples: Vec<Vec<[f64; 2]>> = at
            .iter()
            .map(|&i| region_samples(&regions[i], inner[i]))
            .collect();
        let flat: Vec<(usize, [f64; 2])> = samples
            .iter()
            .enumerate()
            .flat_map(|(k, s)| s.iter().map(move |&p| (k, p)))
            .collect();
        let starts: Vec<[f64; 3]> = flat.iter().map(|&(_, p)| frame.point(p)).collect();
        let moved = self.region_moved;
        let finals = super::stored_shapes(&mut self.oracle, self.doc.kernel(), moved)
            .ok_or("the stored bodies were not read")?;
        if finals.is_empty() {
            return Err("the file stores no body".to_owned());
        }
        let kernel = self.doc.kernel();
        let current: Vec<&K::Shape> = crate::body_scope::bodies(self.doc)
            .iter()
            .map(|b| b.shape)
            .collect();
        let normal = self.region_along.unwrap_or_else(|| geom::normal(&frame));
        // As in [`Importer::filled_set`]: body by body until the item's time
        // is over.
        let inside_at =
            |shapes: &[&K::Shape], starts: &[[f64; 3]], depths: &[f64]| -> Option<[Vec<bool>; 2]> {
                let size = starts.len() * depths.len();
                let mut out = [vec![false; size], vec![false; size]];
                for shape in shapes {
                    if self.past_deadline() {
                        return None;
                    }
                    let found = inside_both_ways(kernel, shape, starts, normal, depths)?;
                    for (way, found) in found.into_iter().enumerate() {
                        out[way].iter_mut().zip(found).for_each(|(a, b)| *a |= b);
                    }
                }
                Some(out)
            };
        let finals: Vec<&K::Shape> = finals.iter().collect();
        if crate::tracing() {
            eprintln!(
                "import: [{:.2}] the regions the file lists ({kind}): {} of {}, checked at {} points at {} depths",
                crate::trace_clock(),
                chosen.len(),
                regions.len(),
                starts.len(),
                depths.len()
            );
        }
        // The second set of bodies only at the samples the first has
        // material at (as in [`Importer::filled_set`]).
        let (first, second) = if cut {
            (&current, &finals)
        } else {
            (&finals, &current)
        };
        let over = "the item's time was over before the stored bodies were read";
        // The bodies before the item and the stored ones at `depths`.
        type Inside = [Vec<bool>; 2];
        let look = |depths: &[f64]| -> Option<(Inside, Inside)> {
            let first_in = crate::timed_step("the listed regions' bodies crossed", || {
                inside_at(first, &starts, depths)
            })?;
            let n = starts.len();
            let size = n * depths.len();
            let wanted: Vec<usize> = (0..n)
                .filter(|&j| {
                    (0..depths.len()).any(|d| first_in[0][d * n + j] || first_in[1][d * n + j])
                })
                .collect();
            let mut second_in = [vec![false; size], vec![false; size]];
            if !wanted.is_empty() {
                let some: Vec<[f64; 3]> = wanted.iter().map(|&j| starts[j]).collect();
                let found = crate::timed_step("the listed regions' other bodies crossed", || {
                    inside_at(second, &some, depths)
                })?;
                let m = some.len();
                for way in 0..2 {
                    for d in 0..depths.len() {
                        for (k, &j) in wanted.iter().enumerate() {
                            second_in[way][d * n + j] = found[way][d * m + k];
                        }
                    }
                }
            }
            Some(if cut {
                (first_in, second_in)
            } else {
                (second_in, first_in)
            })
        };
        let (mut before, mut stored) = look(&depths).ok_or(over)?;
        // (An addition that starts inside material that was there before it:
        // across its own reach, as in [`Importer::filled_set`].)
        if let Some(across) = beyond_what_was_there(cut, reach, &before, &stored) {
            (before, stored) = look(&across).ok_or(over)?;
            depths = across;
        }
        let sides: Vec<SideTest> = (0..2)
            .map(|way| {
                let mut test = SideTest {
                    evidence: 0,
                    changed: vec![false; at.len()],
                    new: vec![false; at.len()],
                    vacant: vec![false; at.len()],
                    counts: vec![(0, 0); at.len()],
                };
                // Per sample: material before at any depth, stored at any
                // depth, new (stored, not before) at any, and a cut's
                // kept (stored where there was material before).
                let mut had = vec![false; flat.len()];
                let mut held = vec![false; flat.len()];
                let mut fresh = vec![false; flat.len()];
                let mut kept = vec![false; flat.len()];
                for d in 0..depths.len() {
                    for j in 0..flat.len() {
                        let p = d * flat.len() + j;
                        let (b, s) = (before[way][p], stored[way][p]);
                        had[j] |= b;
                        held[j] |= s;
                        fresh[j] |= s && !b;
                        kept[j] |= b && s;
                    }
                }
                for k in 0..at.len() {
                    let mine: Vec<usize> = (0..flat.len()).filter(|&j| flat[j].0 == k).collect();
                    if cut {
                        let with = mine.iter().filter(|&&j| had[j]).count();
                        let left = mine.iter().filter(|&&j| had[j] && kept[j]).count();
                        test.changed[k] = with > 0 && left * 2 < with;
                        test.new[k] = test.changed[k];
                        test.vacant[k] = with == 0;
                        test.counts[k] = (with, left);
                    } else {
                        let quarter = |hits: usize| hits * 4 >= mine.len().max(1);
                        let made = mine.iter().filter(|&&j| fresh[j]).count();
                        test.changed[k] = quarter(mine.iter().filter(|&&j| held[j]).count());
                        test.new[k] = quarter(made);
                        test.counts[k] = (mine.len(), made);
                    }
                }
                test.evidence = test.new.iter().filter(|n| **n).count();
                test
            })
            .collect();
        // The side with more evidence (along the normal where both have as
        // much).
        let (way, side) = if sides[1].evidence > sides[0].evidence {
            (1, -1.0)
        } else {
            (0, 1.0)
        };
        let test = &sides[way];
        if test.evidence == 0 {
            return Err(
                "the stored bodies show no material it adds or removes on either side of its sketch"
                    .to_owned(),
            );
        }
        // A later item may have emptied the region: a later cut of this
        // sketch that lists it, a wall of a later cut or hole in it, or an
        // item whose reach is not told.
        // (By the regions' true arcs: a wall point lies 0.1 mm off its wall,
        // where a chord of the sampled outline strays further, mitcad#7117.)
        let walled = !walls.is_empty()
            || !later.hole_walls.is_empty()
            || later.cuts.iter().any(|(walls, _)| !walls.is_empty());
        let fine: Vec<Vec<Vec<[f64; 2]>>> = if walled {
            regions.iter().map(fine_loops).collect()
        } else {
            Vec::new()
        };
        let walls_in = |i: usize, walls: &[[f64; 3]]| {
            walls.iter().any(|w| {
                let d: [f64; 3] = std::array::from_fn(|k| w[k] - frame.origin[k]);
                let along = |a: [f64; 3]| d[0] * a[0] + d[1] * a[1] + d[2] * a[2];
                in_loops(&fine[i], [along(frame.x_axis), along(frame.y_axis)])
            })
        };
        let emptied_later = |i: usize| {
            later.unknown_reach
                || elsewhere
                || named_in(&later_listed, i)
                || later.cuts.iter().any(|(walls, _)| walls_in(i, walls))
                || later.hole_walls.iter().any(|walls| walls_in(i, walls))
        };
        // An addition's listed region empty where it was tested, which no
        // later cut is known to list or wall (its list not read onto the
        // sketch's regions as they are): emptied later where it holds new
        // material beneath the deepest later cut of told reach, on the
        // side the material test found (the sign's plate, 40 mm, whose
        // logo pieces and a letter its 10 mm cuts take; mitcad#5499).
        let beneath = later
            .cuts
            .iter()
            .map(|(_, reach)| *reach)
            .collect::<Option<Vec<f64>>>()
            .filter(|reaches| !cut && !reaches.is_empty())
            .map(|reaches| reaches.into_iter().fold(0.0, f64::max));
        let unexplained: Vec<usize> = (0..at.len())
            .filter(|&k| chosen.contains(&at[k]) && !test.new[k] && !emptied_later(at[k]))
            .collect();
        let mut deeper = vec![false; at.len()];
        if let Some(reach) = beneath.filter(|_| !unexplained.is_empty()) {
            let below = [reach + 0.5, reach + 1.5, reach + 3.0];
            let picked: Vec<usize> = (0..flat.len())
                .filter(|&j| unexplained.contains(&flat[j].0))
                .collect();
            let points: Vec<[f64; 3]> = picked.iter().map(|&j| starts[j]).collect();
            let stored = crate::timed_step("the listed regions beneath later cuts", || {
                inside_at(&finals, &points, &below)
            })
            .ok_or(over)?;
            let before =
                crate::timed_step("the listed regions beneath later cuts before it", || {
                    inside_at(&current, &points, &below)
                })
                .ok_or(over)?;
            let m = points.len();
            for &k in &unexplained {
                let mine: Vec<usize> = (0..m).filter(|&q| flat[picked[q]].0 == k).collect();
                let made = mine
                    .iter()
                    .filter(|&&q| {
                        (0..below.len()).any(|d| stored[way][d * m + q] && !before[way][d * m + q])
                    })
                    .count();
                deeper[k] = made * 4 >= mine.len().max(1);
            }
            if crate::tracing() {
                eprintln!(
                    "import:   listed check beneath the later cuts ({reach:.2} mm deep): {:?}",
                    unexplained
                        .iter()
                        .map(|&k| (regions[at[k]].area, deeper[k]))
                        .collect::<Vec<_>>()
                );
            }
        }
        // Where a later use's regions are taken as they are (`as_is`), only
        // the regions its contours add are checked (mitcad#5769).
        let checked = |i: usize| !only_contours || (chosen.contains(&i) && !fixed.contains(&i));
        let mut seen: Vec<Seen> = at
            .iter()
            .enumerate()
            .map(|(k, &i)| Seen {
                area: regions[i].area,
                listed: chosen.contains(&i),
                changed: test.changed[k],
                new: test.new[k],
                vacant: test.vacant[k],
                counts: test.counts[k],
                emptied_later: emptied_later(i) || deeper[k],
                // (Where a box of a list read by points and boxes fits no
                // region, the region it stood for may be this one.)
                filled_later: (kind != "points_and_boxes" || !short_list)
                    && (named_in(&later_filled, i) || filled_points.iter().any(|&p| holds(i, p))),
                checked: checked(i),
                short_list,
                own_wall: cut && walls_in(i, walls),
            })
            .collect();
        // A later use's cut taken as the file lists it (`rest`), after
        // which nothing empties or adds material: the regions of its sketch
        // it does not list that the stored bodies show emptied, with
        // material before it, which nothing else can empty, are its too,
        // by the stored bodies (the sign's letters cut, three of whose
        // regions no cut's listed loops select, left 351,450 mm3 the
        // stored body has not; mitcad#5499).
        let mut extended = Vec::new();
        if rest && cut && later.none() && !later.adds && !later.unknown_reach {
            for (k, s) in seen.iter_mut().enumerate() {
                if !s.listed && s.changed && !s.emptied_later {
                    s.listed = true;
                    extended.push(at[k]);
                }
            }
            if crate::tracing() {
                eprintln!(
                    "import:   listed check: regions it does not list that the stored bodies show it emptied, taken by them: {:?}",
                    extended
                        .iter()
                        .map(|&i| regions[i].area)
                        .collect::<Vec<_>>()
                );
            }
            chosen.extend(extended.iter().copied());
            chosen.sort_unstable();
        }
        // An addition's corner beyond a line across its outline, which a
        // later fillet rounded away: the list tells a region the sketch's
        // curves cut in two by a point in one of them (mitcad#7117: a boss'
        // 0.8 mm2 corner left out, and with it the edge the fillet rounded).
        if !cut && !only_contours {
            let corners = later.rounded_along(&frame, normal);
            let taken: Vec<&Region> = chosen.iter().map(|&i| &regions[i]).collect();
            let rounded: Vec<usize> = at
                .iter()
                .zip(&seen)
                .filter(|(_, s)| !s.listed && !s.new)
                .map(|(&i, _)| i)
                .filter(|&i| rounded_corner(&regions[i], &taken, &corners, None))
                .collect();
            if crate::tracing() && !rounded.is_empty() {
                eprintln!(
                    "import:   listed check: corners a later fillet rounded away, taken too: {:?}",
                    rounded.iter().map(|&i| regions[i].area).collect::<Vec<_>>()
                );
            }
            extended.extend(rounded.iter().copied());
            chosen.extend(rounded);
            chosen.sort_unstable();
        }
        if crate::tracing() {
            eprintln!(
                "import:   listed check side {side} (evidence {} against {}), later adds {}, unknown reach {}, elsewhere {elsewhere}",
                test.evidence,
                sides[1 - way].evidence,
                later.adds,
                later.unknown_reach
            );
            for s in &seen {
                eprintln!("import:   listed check region {s:?}");
            }
        }
        if let Some(why) = disagreement(cut, &seen) {
            return Err(why);
        }
        // Each region taken: its key, centroid and area.
        let mut taken: Vec<(String, [f64; 2], f64)> = chosen
            .iter()
            .map(|&i| (key(i), regions[i].centroid, regions[i].area))
            .collect();
        let mut pieces_taken = false;
        // An addition's listed region that the edges of the face its sketch
        // lies on cut into pieces, one of which the stored bodies leave
        // empty on both sides while another holds their material on the
        // extrusion's side, where nothing after it empties material: its
        // filled pieces, as the choice by the stored bodies takes them
        // (mitcad#2929; a boss joined to an imported body whose listed
        // region reached over the body's slot, the piece over the slot
        // empty in the stored bodies, replayed to another body as a whole;
        // mitcad#5499).
        if !cut && later.none() && !earlier.is_empty() {
            let (all, parent) = with_face_pieces(&regions, &earlier);
            let inner = interior_points(&all);
            let sampled: Vec<(usize, Vec<[f64; 2]>)> = (regions.len()..all.len())
                // (A region taken as it is stays whole, mitcad#5769.)
                .filter(|&p| parent[p].is_some_and(|i| chosen.contains(&i) && !fixed.contains(&i)))
                .filter_map(|p| inner[p].map(|at| (p, region_samples(&all[p], Some(at)))))
                .collect();
            let points: Vec<[f64; 3]> = sampled
                .iter()
                .flat_map(|(_, s)| s.iter().map(|&q| frame.point(q)))
                .collect();
            if !points.is_empty() {
                let stored = crate::timed_step("the listed regions' face pieces", || {
                    inside_at(&finals, &points, &depths)
                })
                .ok_or(over)?;
                let before = crate::timed_step("the listed regions' face pieces before it", || {
                    inside_at(&current, &points, &depths)
                })
                .ok_or(over)?;
                let m = points.len();
                let mut empty = Vec::new();
                let mut filled = Vec::new();
                let mut first = 0;
                for (p, s) in &sampled {
                    let mine = first..first + s.len();
                    first += s.len();
                    let quarter = |hits: usize| hits * 4 >= s.len().max(1);
                    let held = |w: usize| {
                        mine.clone()
                            .filter(|&q| (0..depths.len()).any(|d| stored[w][d * m + q]))
                            .count()
                    };
                    let made = mine
                        .clone()
                        .filter(|&q| {
                            (0..depths.len())
                                .any(|d| stored[way][d * m + q] && !before[way][d * m + q])
                        })
                        .count();
                    if !quarter(held(0)) && !quarter(held(1)) {
                        empty.push(*p);
                    } else if quarter(held(way)) && quarter(made) {
                        filled.push(*p);
                    }
                }
                let split: Vec<usize> = chosen
                    .iter()
                    .copied()
                    .filter(|&i| {
                        empty.iter().any(|&p| parent[p] == Some(i))
                            && filled.iter().any(|&p| parent[p] == Some(i))
                    })
                    .collect();
                if crate::tracing() {
                    eprintln!(
                        "import:   listed check face pieces: {} empty, {} filled; listed regions taken as their filled pieces: {:?}",
                        empty.len(),
                        filled.len(),
                        split.iter().map(|&i| regions[i].area).collect::<Vec<_>>()
                    );
                }
                if !split.is_empty() {
                    pieces_taken = true;
                    taken = chosen
                        .iter()
                        .copied()
                        .filter(|i| !split.contains(i))
                        .map(|i| (key(i), regions[i].centroid, regions[i].area))
                        .chain(
                            filled
                                .iter()
                                .copied()
                                .filter(|&p| parent[p].is_some_and(|i| split.contains(&i)))
                                .map(|p| {
                                    (all[p].profile.key.to_string(), all[p].centroid, all[p].area)
                                }),
                        )
                        .collect();
                }
            }
        }
        if crate::tracing() {
            eprintln!(
                "import: [{:.2}] the regions the file lists agree with the stored bodies: {:?}, side {side}",
                crate::trace_clock(),
                taken.iter().map(|t| t.2).collect::<Vec<_>>()
            );
        }
        // Both sides emptied alike: the cut went both ways.
        self.cut_both_sides =
            cut && sides[0].evidence == sides[1].evidence && sides[0].changed == sides[1].changed;
        // No side: the extent goes the way the file reads it, as the
        // decoded loops' set does (a joined boss on an imported body whose
        // new material showed on one side only went the other way when
        // turned round, and replayed to another body).
        Ok(RegionSet {
            side: None,
            keys: taken.iter().map(|t| t.0.clone()).collect(),
            guess: false,
            area: taken.iter().map(|t| t.2).sum(),
            parts: taken.iter().map(|t| (t.1, t.2)).collect(),
            probe: None,
            measured: false,
            // (Pieces the stored bodies chose are not the file's own list.)
            exact: !pieces_taken && extended.is_empty(),
            inferred: false,
            slivers: Vec::new(),
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// A region box the file keeps that fits no whole region but the piece
    /// a block's side cuts off a circle through its corners lists the piece
    /// (mitcad#7117); one that fits a whole region, or neither, none.
    #[test]
    fn a_box_that_fits_a_piece_only_lists_the_piece() {
        let z = [0.0, 0.0, 1.0];
        let boxed = |lo: [f64; 3], hi: [f64; 3]| centre_and_diagonal((lo, hi));
        // The disc of 46.755 mm round a block of 70 by 62 mm, the block's
        // rectangle and the segments past its right and left sides.
        let r = 46.755;
        let disc = [boxed([-r, -r, 0.0], [r, r, 0.0])];
        let pieces = [
            boxed([-35.0, -31.0, 0.0], [35.0, 31.0, 0.0]),
            boxed([35.0, -31.0, 0.0], [r, 31.0, 0.0]),
            boxed([-r, -31.0, 0.0], [-35.0, 31.0, 0.0]),
        ];
        let right = ([40.877, 0.0, 0.0], 63.104);
        assert_eq!(pieces_listed(&disc, &pieces, &[right], z), [1]);
        assert_eq!(pieces_listed(&disc, &pieces, &[disc[0]], z), [0usize; 0]);
        let stale = ([60.0, 0.0, 0.0], 20.0);
        assert_eq!(pieces_listed(&disc, &pieces, &[stale, right], z), [1]);
    }

    /// A region told by a point beside its curve and by its box
    /// (mitcad#7130): the piece of the region with the point whose box fits,
    /// though the point lies in another piece of it past the face's edge; a
    /// box that fits none of its pieces, or only another region's, leaves
    /// the region with the point.
    #[test]
    fn a_point_and_a_box_tell_a_region_s_piece() {
        let z = [0.0, 0.0, 1.0];
        let boxed = |lo: [f64; 3], hi: [f64; 3]| centre_and_diagonal((lo, hi));
        // A slot of 60 by 10 mm across a block's side at x = 20, its two
        // pieces, and a region of its own beside it.
        let on = boxed([0.0, 0.0, 0.0], [20.0, 10.0, 0.0]);
        let past = boxed([20.0, 0.0, 0.0], [60.0, 10.0, 0.0]);
        let beside = boxed([0.0, 30.0, 0.0], [15.0, 45.0, 0.0]);
        let boxes = [beside, on, past];
        let slot = Some("slot".to_owned());
        let parents = [None, slot.clone(), slot];
        let told = |held: usize, listed| piece_told(held, &parents, &boxes, listed, z);
        assert_eq!(told(2, Some(on)), 1);
        assert_eq!(told(2, Some(past)), 2);
        assert_eq!(told(2, Some(beside)), 2);
        assert_eq!(told(2, Some(([90.0, 5.0, 0.0], 12.0))), 2);
        assert_eq!(told(2, None), 2);
        assert_eq!(told(0, Some(on)), 0);
    }

    /// The points of a list of points, and of one that names some regions by
    /// their boxes (mitcad#7117), in mm; a box is read from cm too.
    #[test]
    fn a_list_s_points_and_boxes_are_read_in_mm() {
        let points = json!({"kind": "points", "value": [[1.0, 2.0], [3.0, -4.0]]});
        assert_eq!(listed_points(&points), [[10.0, 20.0], [30.0, -40.0]]);
        let mixed = json!({"kind": "points_and_boxes", "value": [
            {"point": [1.0, 2.0]}, {"centre": [1.0, 0.0, 2.0], "diagonal": 3.0},
            {"point": [5.0, 6.0], "centre": [5.0, 0.0, 6.0], "diagonal": 2.0}]});
        assert_eq!(listed_points(&mixed), [[10.0, 20.0], [50.0, 60.0]]);
        assert_eq!(
            file_box(&mixed["value"][2]),
            Some(([50.0, 0.0, 60.0], 20.0))
        );
        assert_eq!(file_box(&mixed["value"][0]), None);
        assert_eq!(
            file_box(&mixed["value"][1]),
            Some(([10.0, 0.0, 20.0], 30.0))
        );
        let boxes = json!({"kind": "boxes", "value": [mixed["value"][1]]});
        assert!(listed_points(&boxes).is_empty());
    }

    fn region(area: f64, listed: bool) -> Seen {
        Seen {
            area,
            listed,
            counts: (81, 81),
            ..Seen::default()
        }
    }

    #[test]
    fn an_addition_s_listed_regions_agree_where_later_cuts_empty_them() {
        // A plate's one outline (mitcad#5499): its field and islands filled
        // with new material, its band and letters empty in the stored
        // bodies, which later cuts of the sketch list.
        let filled = Seen {
            changed: true,
            new: true,
            ..region(5000.0, true)
        };
        let band = Seen {
            counts: (81, 0),
            emptied_later: true,
            ..region(800.0, true)
        };
        assert_eq!(disagreement(false, &[filled, band, filled]), None);
        // Nothing after it empties the band: the list is not the file's
        // result.
        let kept = Seen {
            emptied_later: false,
            ..band
        };
        let why = disagreement(false, &[filled, kept]).expect("it disagrees");
        assert!(why.contains("800.0 mm2 it lists"), "{why}");
        assert!(why.contains("at 0 of its 81 points"), "{why}");
        // A listed region whose material was there before it (an earlier
        // body's) is not the addition's.
        let old = Seen {
            changed: true,
            new: false,
            counts: (81, 0),
            ..region(600.0, true)
        };
        let why = disagreement(false, &[filled, old]).expect("it disagrees");
        assert!(
            why.contains("600.0 mm2 it lists holds new material"),
            "{why}"
        );
        // A region it does not list with new material (a list left stale by
        // a later edit of the sketch, or the rest of a region a point
        // picked one piece of): also where a later item adds material,
        // which the stored bodies do not tell from this one's.
        let other = Seen {
            listed: false,
            ..filled
        };
        let why = disagreement(false, &[filled, other]).expect("it disagrees");
        assert!(why.contains("does not list holds new material"), "{why}");
        assert!(why.contains("at 81 of its 81 points"), "{why}");
        // Unless that later one's own list names the region (two bosses of
        // one sketch, mitcad#2930); a listed region stays the item's own.
        let next = Seen {
            filled_later: true,
            ..other
        };
        assert_eq!(disagreement(false, &[filled, next]), None);
        let missing = Seen {
            filled_later: true,
            ..kept
        };
        assert!(disagreement(false, &[filled, missing]).is_some());
    }

    #[test]
    fn a_cut_s_listed_regions_must_be_emptied_or_empty_before_it() {
        let emptied = Seen {
            changed: true,
            new: true,
            counts: (40, 2),
            ..region(300.0, true)
        };
        let vacant = Seen {
            vacant: true,
            counts: (0, 0),
            ..region(20.0, true)
        };
        assert_eq!(disagreement(true, &[emptied, vacant]), None);
        // A listed region the stored bodies keep (a round end's circle
        // whose pockets were cut instead, mitcad#5200).
        let kept = Seen {
            counts: (40, 40),
            ..region(150.0, true)
        };
        let why = disagreement(true, &[emptied, kept]).expect("it disagrees");
        assert!(
            why.contains("150.0 mm2 it lists keeps its material"),
            "{why}"
        );
        assert!(why.contains("40 of its 40 points"), "{why}");
        // A region it does not list emptied, where nothing after it empties
        // material there; and where something may.
        let unlisted = Seen {
            listed: false,
            ..emptied
        };
        let why = disagreement(true, &[emptied, unlisted]).expect("it disagrees");
        assert!(why.contains("does not list is emptied"), "{why}");
        assert!(why.contains("at 38 of its 40 points"), "{why}");
        let reached = Seen {
            emptied_later: true,
            ..unlisted
        };
        assert_eq!(disagreement(true, &[emptied, reached]), None);
        // Something later may have emptied it, but a wall of this cut lies
        // in it: the cut emptied it, and the list is a stale one
        // (mitcad#6526: bars whose next fillet rounds that wall's edge).
        let walled = Seen {
            own_wall: true,
            ..reached
        };
        let why = disagreement(true, &[emptied, walled]).expect("it disagrees");
        assert!(why.contains("300.0 mm2 it does not list"), "{why}");
        assert!(why.contains("a wall of this cut lies in it"), "{why}");
        // A wall in a region it lists, or in one that keeps its material,
        // says nothing against the list.
        let listed_wall = Seen {
            own_wall: true,
            ..emptied
        };
        let kept_wall = Seen {
            listed: false,
            own_wall: true,
            ..kept
        };
        assert_eq!(disagreement(true, &[listed_wall, kept_wall]), None);
        // Where a box the file lists fits no region, the unlisted region may
        // be the one it stood for: a later cut does not excuse it.
        let short = Seen {
            short_list: true,
            ..reached
        };
        let why = disagreement(true, &[emptied, short]).expect("it disagrees");
        assert!(
            why.contains("a region it lists is not found in the sketch"),
            "{why}"
        );
        // Nor may the missing one be a region the samples show no material
        // in, where a wall of this cut lies in it (corner pieces beside a
        // bore, one region of the sketch with the open bore, mitcad#6490);
        // without that wall, or where every box fits, the list stands.
        let bore = Seen {
            listed: false,
            short_list: true,
            own_wall: true,
            ..vacant
        };
        let why = disagreement(true, &[emptied, bore]).expect("it disagrees");
        assert!(why.contains("holds a wall of this cut"), "{why}");
        let unwalled = Seen {
            own_wall: false,
            ..bore
        };
        let whole = Seen {
            short_list: false,
            ..bore
        };
        assert_eq!(disagreement(true, &[emptied, unwalled, whole]), None);
    }

    #[test]
    fn a_later_use_s_contours_are_checked_alone() {
        // A later use's cut whose regions are taken as they are and whose
        // chooser lists contours besides them (mitcad#5769): its regions,
        // and the regions it does not list, are not checked.
        let letter = Seen {
            counts: (40, 40),
            checked: false,
            ..region(150.0, true)
        };
        let elsewhere = Seen {
            listed: false,
            changed: true,
            new: true,
            counts: (40, 0),
            checked: false,
            ..region(800.0, false)
        };
        // The sign's letters cut: the regions its contours bound are
        // emptied.
        let contour = Seen {
            changed: true,
            new: true,
            counts: (40, 1),
            ..region(2375.8, true)
        };
        assert_eq!(disagreement(true, &[letter, elsewhere, contour]), None);
        // The band cut: a region its contour bounds keeps its material, so
        // its contours are not added.
        let full = Seen {
            counts: (40, 40),
            ..region(535.7, true)
        };
        let why = disagreement(true, &[letter, elsewhere, contour, full]).expect("it disagrees");
        assert!(
            why.contains("535.7 mm2 it lists keeps its material"),
            "{why}"
        );
    }

    #[test]
    fn a_box_fits_the_region_of_its_centre_and_size_or_none() {
        // Regions of a sketch on the plane z = 0.
        let z = [0.0, 0.0, 1.0];
        let boxes = [([0.0, 0.0, 0.0], 100.0), ([50.0, 0.0, 0.0], 10.0)];
        assert_eq!(fitting_box(&boxes, [0.5, -0.5, 0.0], 100.8, z), Some(0));
        assert_eq!(fitting_box(&boxes, [50.05, 0.0, 0.0], 10.1, z), Some(1));
        // A box kept on the sketch's old plane, 11 mm off along its normal
        // (a part copied from another whose sketch's plane moved since,
        // mitcad#5733), fits the region it lies over.
        assert_eq!(fitting_box(&boxes, [50.0, 0.0, 11.0], 10.0, z), Some(1));
        assert_eq!(fitting_box(&boxes, [0.4, 0.3, -11.0], 100.0, z), Some(0));
        // One the sketch's edit moved 11 mm within its plane fits none, and
        // the nearest region's box tells by how much.
        assert_eq!(fitting_box(&boxes, [61.0, 0.0, 0.0], 10.0, z), None);
        let miss = box_miss(&boxes, [61.0, 0.0, 0.0], 10.0, z, &[]).expect("a region");
        assert!(miss.contains("11.00 mm off it"), "{miss}");
        assert!(miss.contains("0.00 mm apart"), "{miss}");
        assert!(miss.contains("the 0.25 mm allowed"), "{miss}");
        // Nor does one of another size.
        assert_eq!(fitting_box(&boxes, [0.0, 0.0, 0.0], 80.0, z), None);
        // A sketch on a tilted plane: off along its normal fits, across it
        // not.
        let n = [0.0, 0.6, 0.8];
        let tilted = [([10.0, 0.0, 0.0], 20.0)];
        assert_eq!(fitting_box(&tilted, [10.0, 6.6, 8.8], 20.0, n), Some(0));
        assert_eq!(fitting_box(&tilted, [10.0, 8.0, -6.0], 20.0, n), None);
        assert_eq!(box_miss(&[], [0.0; 3], 1.0, z, &[]), None);
    }
}
