// SPDX-License-Identifier: MIT
//! The loops of the profiles an extrusion or revolution selected
//! (mitcad#96) *(read from the learning dump of the private corpora: the
//! grammar parses every extrusion and revolution that has the object to
//! its end)*.
//!
//! A profile source ([`PROFILE_SOURCE`]) refers to a loop list
//! ([`PROFILE_LOOPS`]), whose data, after its root part and the reference
//! back to the source, up to its sub-chunk, is
//!
//! ```text
//! u32 n | n × profile
//! profile = u32 m | m × loop | u32 k | k × child
//! child   = u32 m | m × loop            (no children of its own)
//! loop    = u32 c | c × record | u8 outer (1 the outer loop, 0 a hole)
//! record  = u32 tag (2 or 3) | u64 crv_primary_id | u64 crv_secondary_id
//!         | u32 reversed | u32 piece | u32 pieces | u64 0
//! ```
//!
//! A record names a sketch curve by the ids the curve carries as root-part
//! attributes (as the entity inputs of sweeps do, [`super::sweeps`]); a
//! curve split by others is listed piece by piece (`piece` of `pieces`).
//! A profile's children are the pieces curves inside it split it into:
//! the regions it selects are then the children's, not its own loop's.
//! Records can name curves the sketch no longer has (a profile older than
//! the sketch's last edit). The stream keeps no geometry of such a curve:
//! its object was deleted with it, and its ids remain only in the loop
//! list and in the keys of the item's side face names
//! ([`super::side_faces`]), which hold ids only (mitcad#4608).
//!
//! A sketch whose curves were made again after the profile (linked curves
//! projected anew, mitcad#4210) gives the new curves new ids; nothing in
//! the stream ties the old ids to the new ones (the old curves and their
//! links are gone; only the loop list and the item's side face names keep
//! the old ids). Such a record gets the curve by the loop's geometry
//! ([`ids_by_ends`]): the sketch's curves that close the loop with the
//! curves its other records name, where only one set of them does. Its
//! curve then carries `by_ends`.

use std::collections::HashMap;

use serde_json::{Value, json};

use super::super::classes::*;
use super::super::sketch::SketchInfo;
use super::super::stream::{u32_at, u64_at};
use super::{Builder, inputs_of, source_sketch};

/// Ends closer than this are one place (sketch space, cm: 1 µm, as the
/// import's profile loops close).
const END_TOL: f64 = 1e-4;

/// The most curves of a loop filled by its geometry, and the most steps
/// tried per loop (the search gives up beyond them).
const MAX_FILLED: usize = 16;
const MAX_STEPS: usize = 20_000;

/// An open sketch curve: its sketch-local id and its two ends (sketch
/// space, cm).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct CurveEnds {
    pub id: String,
    pub start: [f64; 3],
    pub end: [f64; 3],
}

impl CurveEnds {
    /// The other end of the curve where one of its ends is at `at`.
    fn from(&self, at: [f64; 3]) -> Option<[f64; 3]> {
        if near(self.start, at) {
            Some(self.end)
        } else if near(self.end, at) {
            Some(self.start)
        } else {
            None
        }
    }
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() <= END_TOL
}

/// The open curves of each sketch (by its object id) with both their end
/// points, construction curves left out (they bound no profile).
pub(super) fn curve_ends(sketches: &[SketchInfo]) -> HashMap<u64, Vec<CurveEnds>> {
    let mut out = HashMap::new();
    for s in sketches {
        let points: HashMap<&str, [f64; 3]> = s
            .detail
            .points
            .iter()
            .flatten()
            .filter_map(|p| Some((p.id.as_deref()?, p.xyz?)))
            .collect();
        let at = |p: &Option<Option<String>>| points.get(p.as_ref()?.as_deref()?).copied();
        let ends: Vec<CurveEnds> = s
            .detail
            .curves
            .iter()
            .flatten()
            .filter(|c| c.is_construction != Some(true))
            .filter_map(|c| {
                let (start, end) = (at(&c.start_sketch_point)?, at(&c.end_sketch_point)?);
                let id = c.id.clone()?;
                (!near(start, end)).then_some(CurveEnds { id, start, end })
            })
            .collect();
        if !ends.is_empty() {
            out.insert(s.id, ends);
        }
    }
    out
}

/// A loop record's curve ids (`crv_primary_id`, `crv_secondary_id`).
pub(super) type Key = (u64, u64);

/// A loop record's ids and the sketch-local id of the curve the sketch has
/// by them.
pub(super) type Record = (Key, Option<String>);

/// The sketch curves of loop records whose ids name no curve of the sketch
/// (`loops`: per loop its records' ids and the curve the sketch has by
/// them, each record a whole curve), by the loops' geometry: the open
/// curves of `curves` that, with the curves the other records name, close
/// the loop. A loop gives its records their curves where one set of curves
/// closes it and the records, in their order, walk it one way only; a loop
/// whose records are not in the loop's order takes the curves the other
/// loops gave the same records, if they are its set. Records given two
/// curves are left out.
pub(super) fn ids_by_ends(loops: &[Vec<Record>], curves: &[CurveEnds]) -> HashMap<Key, String> {
    // A record given another curve already is given none.
    fn give(found: &mut HashMap<Key, Option<String>>, key: Key, id: &String) {
        let e = found.entry(key).or_insert_with(|| Some(id.clone()));
        if e.as_ref() != Some(id) {
            *e = None;
        }
    }
    let mut found: HashMap<Key, Option<String>> = HashMap::new();
    // The records of loops not in their order, with their loop's set.
    let mut unordered: Vec<(Vec<Key>, Vec<String>)> = Vec::new();
    for l in loops {
        let ids: Vec<Option<String>> = l.iter().map(|(_, id)| id.clone()).collect();
        let Some(set) = closing_set(&ids, curves) else {
            continue;
        };
        let missing: Vec<Key> = l
            .iter()
            .filter(|(_, id)| id.is_none())
            .map(|(k, _)| *k)
            .collect();
        if let Some(walked) = in_order(&ids, &set, curves) {
            for (key, id) in missing.iter().zip(&walked) {
                give(&mut found, *key, id);
            }
        } else if let [key] = missing[..] {
            give(&mut found, key, &set[0]);
        } else {
            unordered.push((missing, set));
        }
    }
    // A loop whose records do not follow it: the curves the other loops
    // gave its records must be its set.
    for (keys, set) in unordered {
        let mut given: Vec<String> = Vec::new();
        for k in &keys {
            if let Some(Some(id)) = found.get(k) {
                given.push(id.clone());
            }
        }
        given.sort();
        let fits =
            given.iter().all(|id| set.contains(id)) && (given.len() < keys.len() || given == set);
        if !fits {
            for k in keys {
                found.insert(k, None);
            }
        }
    }
    found
        .into_iter()
        .filter_map(|(k, id)| Some((k, id?)))
        .collect()
}

/// The curves of `curves` (sorted ids) that close a loop with the curves
/// `ids` names, where one set of them does: a single closed chain through
/// every named curve and as many others as the loop has records without a
/// curve. None where none or several do, or a named curve is not an open
/// curve of `curves`.
fn closing_set(ids: &[Option<String>], curves: &[CurveEnds]) -> Option<Vec<String>> {
    let missing = ids.iter().filter(|id| id.is_none()).count();
    if missing == 0 || missing > MAX_FILLED {
        return None;
    }
    let mut known: Vec<&CurveEnds> = Vec::new();
    for id in ids.iter().flatten() {
        let c = curves.iter().find(|c| &c.id == id)?;
        if known.iter().any(|k| k.id == c.id) {
            return None;
        }
        known.push(c);
    }
    let first = *known.first()?;
    let free: Vec<&CurveEnds> = curves
        .iter()
        .filter(|c| !known.iter().any(|k| k.id == c.id))
        .collect();
    let mut s = Closing {
        used: vec![false; known.len()],
        known,
        free,
        chosen: Vec::new(),
        missing,
        home: first.start,
        found: Vec::new(),
        steps: 0,
    };
    s.used[0] = true;
    if !s.go(first.end) || s.found.len() != 1 {
        return None;
    }
    let mut set: Vec<String> = s.found[0].iter().map(|&j| s.free[j].id.clone()).collect();
    set.sort();
    Some(set)
}

/// The search of [`closing_set`].
struct Closing<'a> {
    known: Vec<&'a CurveEnds>,
    used: Vec<bool>,
    free: Vec<&'a CurveEnds>,
    chosen: Vec<usize>,
    missing: usize,
    home: [f64; 3],
    /// The sets found (sorted indices into `free`).
    found: Vec<Vec<usize>>,
    steps: usize,
}

impl Closing<'_> {
    /// Goes on from `at`; false when the search is to stop (two sets
    /// found, or too many steps).
    fn go(&mut self, at: [f64; 3]) -> bool {
        self.steps += 1;
        if self.steps > MAX_STEPS {
            return false;
        }
        if near(at, self.home) {
            if self.used.iter().all(|&u| u) && self.chosen.len() == self.missing {
                let mut set = self.chosen.clone();
                set.sort_unstable();
                if !self.found.contains(&set) {
                    self.found.push(set);
                }
            }
            return self.found.len() < 2;
        }
        let touching: Vec<(usize, [f64; 3])> = (0..self.known.len())
            .filter(|&k| !self.used[k])
            .filter_map(|k| Some((k, self.known[k].from(at)?)))
            .collect();
        match touching[..] {
            // A named curve that ends here is the loop's next curve.
            [(k, next)] => {
                self.used[k] = true;
                let go_on = self.go(next);
                self.used[k] = false;
                go_on
            }
            [] if self.chosen.len() < self.missing => {
                for j in 0..self.free.len() {
                    if self.chosen.contains(&j) {
                        continue;
                    }
                    let Some(next) = self.free[j].from(at) else {
                        continue;
                    };
                    self.chosen.push(j);
                    let go_on = self.go(next);
                    self.chosen.pop();
                    if !go_on {
                        return false;
                    }
                }
                true
            }
            // No way on, or a place where the named curves branch.
            _ => true,
        }
    }
}

/// The curves of `set` for the records without a curve, in the records'
/// order, where the records walk the loop in their order (each record's
/// curve joining the next one's, the last the first's) one way only. None
/// otherwise.
fn in_order(ids: &[Option<String>], set: &[String], curves: &[CurveEnds]) -> Option<Vec<String>> {
    let by_id = |id: &str| curves.iter().find(|c| c.id == id);
    // Each record's curve (None: to be chosen), from the first named one.
    let first = ids.iter().position(Option::is_some)?;
    let records: Vec<(usize, Option<&CurveEnds>)> = (0..ids.len())
        .map(|i| (first + i) % ids.len())
        .map(|i| match ids[i].as_deref() {
            Some(id) => by_id(id).map(|c| (i, Some(c))),
            None => Some((i, None)),
        })
        .collect::<Option<_>>()?;
    let candidates: Vec<&CurveEnds> = set.iter().filter_map(|id| by_id(id)).collect();
    let start = records[0].1?;
    let mut w = Ordered {
        records: &records[1..],
        candidates: &candidates,
        home: start.start,
        chosen: Vec::new(),
        walks: Vec::new(),
        steps: 0,
    };
    w.go(0, start.end);
    w.home = start.end;
    w.go(0, start.start);
    if w.steps > MAX_STEPS {
        return None;
    }
    let [walk] = &w.walks[..] else {
        return None;
    };
    // Back into the records' order.
    let mut given: Vec<(usize, &str)> = records[1..]
        .iter()
        .filter(|(_, c)| c.is_none())
        .map(|(i, _)| *i)
        .zip(walk.iter().map(|&j| candidates[j].id.as_str()))
        .collect();
    given.sort_unstable();
    Some(given.into_iter().map(|(_, id)| id.to_owned()).collect())
}

/// The walk of [`in_order`].
struct Ordered<'a, 'b> {
    /// The records after the first (record index, its curve if named).
    records: &'b [(usize, Option<&'a CurveEnds>)],
    candidates: &'b [&'a CurveEnds],
    home: [f64; 3],
    chosen: Vec<usize>,
    /// The walks found (indices into `candidates`, in walking order).
    walks: Vec<Vec<usize>>,
    steps: usize,
}

impl Ordered<'_, '_> {
    fn go(&mut self, k: usize, at: [f64; 3]) {
        self.steps += 1;
        if self.steps > MAX_STEPS || self.walks.len() > 1 {
            return;
        }
        let Some(&(_, named)) = self.records.get(k) else {
            if near(at, self.home)
                && self.chosen.len() == self.candidates.len()
                && !self.walks.contains(&self.chosen)
            {
                self.walks.push(self.chosen.clone());
            }
            return;
        };
        match named {
            Some(c) => {
                if let Some(next) = c.from(at) {
                    self.go(k + 1, next);
                }
            }
            None => {
                for j in 0..self.candidates.len() {
                    if self.chosen.contains(&j) {
                        continue;
                    }
                    let Some(next) = self.candidates[j].from(at) else {
                        continue;
                    };
                    self.chosen.push(j);
                    self.go(k + 1, next);
                    self.chosen.pop();
                }
            }
        }
    }
}

/// The most records, loops and profiles read per list (the corpus' largest
/// are far below).
const MAX_RECORDS: u32 = 5000;
const MAX_LOOPS: u32 = 500;

/// One curve (or piece of one) of a loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LoopCurve {
    pub tag: u32,
    pub primary: u64,
    pub secondary: u64,
    pub reversed: bool,
    pub piece: u32,
    pub pieces: u32,
}

/// A closed loop of curves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProfileLoop {
    pub curves: Vec<LoopCurve>,
    /// The outer loop (else a hole).
    pub outer: bool,
}

/// A selected profile: its loops and the pieces curves inside it split it
/// into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Profile {
    pub loops: Vec<ProfileLoop>,
    pub children: Vec<Vec<ProfileLoop>>,
}

/// A cursor over the list's bytes.
struct Reader<'a> {
    d: &'a [u8],
    p: usize,
    end: usize,
}

impl Reader<'_> {
    fn u32(&mut self) -> Option<u32> {
        if self.p + 4 > self.end {
            return None;
        }
        let v = u32_at(self.d, self.p)?;
        self.p += 4;
        Some(v)
    }

    fn one_loop(&mut self) -> Option<ProfileLoop> {
        let n = self.u32().filter(|&n| n <= MAX_RECORDS)?;
        let mut curves = Vec::with_capacity(n as usize);
        for _ in 0..n {
            let p = self.p;
            if p + 40 > self.end {
                return None;
            }
            let d = self.d;
            curves.push(LoopCurve {
                tag: u32_at(d, p)?,
                primary: u64_at(d, p + 4)?,
                secondary: u64_at(d, p + 12)?,
                reversed: u32_at(d, p + 20)? != 0,
                piece: u32_at(d, p + 24)?,
                pieces: u32_at(d, p + 28)?,
            });
            self.p += 40;
        }
        if self.p >= self.end {
            return None;
        }
        let outer = match self.d[self.p] {
            0 => false,
            1 => true,
            _ => return None,
        };
        self.p += 1;
        Some(ProfileLoop { curves, outer })
    }

    fn loops(&mut self) -> Option<Vec<ProfileLoop>> {
        let n = self.u32().filter(|&n| n <= MAX_LOOPS)?;
        (0..n).map(|_| self.one_loop()).collect()
    }
}

/// The profiles of a loop list's data `d[start..end]`; `None` unless the
/// grammar reads it to its end exactly.
pub(crate) fn parse_loop_list(d: &[u8], start: usize, end: usize) -> Option<Vec<Profile>> {
    let mut r = Reader {
        d,
        p: start,
        end: end.min(d.len()),
    };
    let n = r.u32().filter(|&n| n <= MAX_LOOPS)?;
    let mut out = Vec::with_capacity(n as usize);
    for _ in 0..n {
        let loops = r.loops()?;
        let k = r.u32().filter(|&k| k <= MAX_LOOPS)?;
        let children = (0..k).map(|_| r.loops()).collect::<Option<Vec<_>>>()?;
        out.push(Profile { loops, children });
    }
    (r.p == r.end).then_some(out)
}

impl Builder<'_> {
    /// The sketch texts an item's text profiles name ([`PROFILE_SOURCE_2`],
    /// whose target object holds the text's object id) that the design no
    /// longer has (mitcad#332: texts deleted from their sketch after the
    /// extrusions that use them were made; the history keeps their results).
    pub(super) fn missing_text_profiles(&self, fid: u64) -> Vec<u64> {
        let seg = self.seg;
        inputs_of(seg, fid, PROFILE_SOURCE_2)
            .into_iter()
            .filter_map(|src| super::super::decode::target_id(seg, src))
            .filter(|&text| seg.guid_of(text) != Some(SKETCH_TEXT))
            .collect()
    }

    /// The sketch texts an item's text profiles name that the sketch has,
    /// by their sketch-local ids (`t0`; mitcad#1177: an extrusion of a
    /// text's letters, whose profiles have no loops of sketch curves).
    pub(super) fn text_profiles(&self, fid: u64) -> Vec<String> {
        let seg = self.seg;
        let mut out = Vec::new();
        for src in inputs_of(seg, fid, PROFILE_SOURCE_2) {
            let Some(text) = super::super::decode::target_id(seg, src)
                .filter(|&t| seg.guid_of(t) == Some(SKETCH_TEXT))
            else {
                continue;
            };
            if let Some((_, id)) = self.local_ids.get(&text)
                && !out.contains(id)
            {
                out.push(id.clone());
            }
        }
        out
    }

    /// The loops of the profiles an item selected, in the dump's terms
    /// (`_f3d_profile_loops`): per profile its `loops` and `children` (lists
    /// of loops), each loop `outer` and its `curves`, each curve its ids
    /// and, where the sketch has it, its sketch-local `id` (`c5`; with
    /// `by_ends` where the loop's geometry gives it, [`ids_by_ends`]).
    ///
    /// The profiles of every source of the first source's sketch, in their
    /// order (mitcad#4267: base flanges whose profiles each come in a
    /// source of their own, a plate and the bars across its cutouts; only
    /// the first source's plate was read).
    pub(super) fn profile_loops(&self, fid: u64) -> Option<Value> {
        let seg = self.seg;
        let sources: Vec<(u64, u64)> = inputs_of(seg, fid, PROFILE_SOURCE)
            .into_iter()
            .filter_map(|s| Some((s, *inputs_of(seg, s, PROFILE_LOOPS).first()?)))
            .collect();
        let (&(src, list), rest) = sources.split_first()?;
        let mut loops = self.source_loops(src, list)?;
        let sketch = source_sketch(seg, src);
        if sketch.is_some() {
            let mut seen = vec![src];
            for &(s, l) in rest {
                if seen.contains(&s) || source_sketch(seg, s) != sketch {
                    continue;
                }
                seen.push(s);
                if let (Some(Value::Array(more)), Value::Array(all)) =
                    (self.source_loops(s, l), &mut loops)
                {
                    all.extend(more);
                }
            }
        }
        Some(loops)
    }

    /// The loops of each profile source of an item whose profiles come
    /// from more than one sketch (`_f3d_profile_sources`, mitcad#3770: a
    /// cut of the regions of two sketches on one face): per source its
    /// sketch's `sketch` name and `sketch_timeline_index`, and its `loops`
    /// as [`Self::profile_loops`] gives them. None when the sources name
    /// one sketch or fewer, or a source's sketch or loops do not read (a
    /// part of them would leave the others' regions out).
    pub(super) fn profile_sources(&self, fid: u64) -> Option<Value> {
        let seg = self.seg;
        let mut out: Vec<(u64, Value)> = Vec::new();
        for src in inputs_of(seg, fid, PROFILE_SOURCE) {
            let sketch = source_sketch(seg, src)?;
            let list = *inputs_of(seg, src, PROFILE_LOOPS).first()?;
            let loops = self.source_loops(src, list)?;
            match out.iter_mut().find(|(s, _)| *s == sketch) {
                // Two sources of one sketch: their profiles together.
                Some((_, v)) => {
                    let all = v["loops"].as_array_mut()?;
                    all.extend(loops.as_array()?.iter().cloned());
                }
                None => {
                    let f = self.feat_of_sk.get(&sketch).copied();
                    out.push((
                        sketch,
                        json!({"sketch": self.name(f), "sketch_timeline_index": self.pos(f),
                               "loops": loops}),
                    ));
                }
            }
        }
        (out.len() > 1).then(|| Value::Array(out.into_iter().map(|(_, v)| v).collect()))
    }

    /// The loops of the loop list `list` of the profile source `src`, as
    /// [`Self::profile_loops`] gives them.
    fn source_loops(&self, src: u64, list: u64) -> Option<Value> {
        let seg = self.seg;
        let sketch = source_sketch(seg, src);
        let o = seg.object(list)?;
        let d = seg.data(o);
        // The reference back to the source follows the root part.
        let start = seg.ref_at(d, seg.root_part(d)?.end)?.end;
        let profiles = parse_loop_list(d, start, seg.main_end(o))?;
        let tagged = |c: &LoopCurve| {
            sketch
                .and_then(|s| self.tags.curve(s, c.primary, c.secondary))
                .and_then(|e| self.local_ids.get(&e))
                .map(|(_, id)| id.clone())
        };
        // The records of curves the sketch made again since (mitcad#4210),
        // by the loops' own geometry.
        let by_ends = match sketch.and_then(|s| self.curve_ends.get(&s)) {
            Some(ends) => {
                let loops: Vec<Vec<Record>> = profiles
                    .iter()
                    .flat_map(|p| p.loops.iter().chain(p.children.iter().flatten()))
                    .filter(|l| l.curves.iter().all(|c| c.piece == 1 && c.pieces == 1))
                    .map(|l| {
                        l.curves
                            .iter()
                            .map(|c| ((c.primary, c.secondary), tagged(c)))
                            .collect::<Vec<_>>()
                    })
                    .filter(|l| l.iter().any(|(_, id)| id.is_none()))
                    .collect();
                ids_by_ends(&loops, ends)
            }
            None => HashMap::new(),
        };
        let curve = |c: &LoopCurve| {
            let mut v = json!({"primary": c.primary, "secondary": c.secondary, "tag": c.tag,
                               "reversed": c.reversed, "piece": c.piece, "pieces": c.pieces});
            if let Some(id) = tagged(c) {
                v["id"] = json!(id);
            } else if let Some(id) = by_ends.get(&(c.primary, c.secondary)) {
                v["id"] = json!(id);
                v["by_ends"] = json!(true);
            }
            v
        };
        let loops = |ls: &[ProfileLoop]| -> Value {
            ls.iter()
                .map(|l| {
                    json!({"outer": l.outer,
                           "curves": l.curves.iter().map(curve).collect::<Vec<_>>()})
                })
                .collect()
        };
        Some(
            profiles
                .iter()
                .map(|p| {
                    json!({"loops": loops(&p.loops),
                           "children": p.children.iter().map(|c| loops(c)).collect::<Vec<_>>()})
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(primary: u64, piece: u32, pieces: u32) -> Vec<u8> {
        let mut v = 2u32.to_le_bytes().to_vec();
        v.extend(primary.to_le_bytes());
        v.extend(0u64.to_le_bytes());
        v.extend(1u32.to_le_bytes());
        v.extend(piece.to_le_bytes());
        v.extend(pieces.to_le_bytes());
        v.extend(0u64.to_le_bytes());
        v
    }

    fn one_loop(primaries: &[u64], outer: bool) -> Vec<u8> {
        let mut v = (primaries.len() as u32).to_le_bytes().to_vec();
        for &p in primaries {
            v.extend(record(p, 1, 1));
        }
        v.push(u8::from(outer));
        v
    }

    fn loops(ls: &[Vec<u8>]) -> Vec<u8> {
        let mut v = (ls.len() as u32).to_le_bytes().to_vec();
        for l in ls {
            v.extend(l);
        }
        v
    }

    #[test]
    fn profiles_with_holes_and_children() {
        // Two profiles: a square with a round hole, and a rectangle that a
        // line inside it splits into two children.
        let mut d = vec![9, 9, 9];
        d.extend(2u32.to_le_bytes());
        d.extend(loops(&[
            one_loop(&[10, 12, 14, 16], true),
            one_loop(&[20], false),
        ]));
        d.extend(0u32.to_le_bytes());
        d.extend(loops(&[one_loop(&[30, 32, 34, 36], true)]));
        d.extend(2u32.to_le_bytes());
        d.extend(loops(&[one_loop(&[30, 38, 36], true)]));
        d.extend(loops(&[one_loop(&[32, 34, 38], true)]));
        let end = d.len();
        d.extend([7, 7]);
        let p = parse_loop_list(&d, 3, end).unwrap();
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].loops.len(), 2);
        assert!(p[0].loops[0].outer && !p[0].loops[1].outer);
        assert_eq!(p[0].loops[1].curves[0].primary, 20);
        assert!(p[0].children.is_empty());
        assert_eq!(p[1].children.len(), 2);
        let c = p[1].children[1][0].curves[2];
        assert_eq!((c.tag, c.primary, c.secondary), (2, 38, 0));
        assert!(c.reversed);
        assert_eq!((c.piece, c.pieces), (1, 1));
        // Not to the end, past it, or with a bad outer byte: nothing.
        assert!(parse_loop_list(&d, 3, end + 1).is_none());
        assert!(parse_loop_list(&d, 3, end - 1).is_none());
        let mut bad = d.clone();
        bad[3 + 4 + 4 + 4 + 4 * 40] = 2;
        assert!(parse_loop_list(&bad, 3, end).is_none());
    }

    #[test]
    fn empty_and_damaged_lists() {
        assert_eq!(parse_loop_list(&0u32.to_le_bytes(), 0, 4), Some(vec![]));
        assert!(parse_loop_list(&[1, 0, 0], 0, 3).is_none());
        let mut huge = 1u32.to_le_bytes().to_vec();
        huge.extend(1u32.to_le_bytes());
        huge.extend(u32::MAX.to_le_bytes());
        assert!(parse_loop_list(&huge, 0, huge.len()).is_none());
    }

    fn ends(id: &str, s: [f64; 2], e: [f64; 2]) -> CurveEnds {
        CurveEnds {
            id: id.to_owned(),
            start: [s[0], s[1], 0.0],
            end: [e[0], e[1], 0.0],
        }
    }

    /// A ring of two squares (cm): the outer one c2, c4, c5, c3 (c5
    /// starting at its own point a hair from c4's end, as two linked
    /// curves do), the inner one c1, c0, c7, c6; a diagonal c8 across.
    fn ring() -> Vec<CurveEnds> {
        vec![
            ends("c0", [1.0, 1.0], [3.0, 1.0]),
            ends("c1", [1.0, 3.0], [1.0, 1.0]),
            ends("c2", [0.0, 0.0], [4.0, 0.0]),
            ends("c3", [0.0, 4.0], [0.0, 0.0]),
            ends("c4", [4.0, 0.0], [4.0, 4.0]),
            ends("c5", [4.0, 4.0 + 1e-9], [0.0, 4.0]),
            ends("c6", [3.0, 3.0], [1.0, 3.0]),
            ends("c7", [3.0, 1.0], [3.0, 3.0]),
            ends("c8", [4.0, 4.0], [0.0, 0.0]),
        ]
    }

    /// A loop's records: a sketch-local id, or a record whose ids no curve
    /// carries (its primary id).
    fn records(rs: &[Result<&str, u64>]) -> Vec<Record> {
        rs.iter()
            .enumerate()
            .map(|(i, r)| match r {
                Ok(id) => ((1000 + i as u64, 0), Some((*id).to_owned())),
                Err(primary) => ((*primary, 0), None),
            })
            .collect()
    }

    #[test]
    fn loop_records_of_curves_made_again_get_them_by_the_loops_geometry() {
        // The loops of an extrusion of the ring and its inside (mitcad#4210:
        // linked curves projected again, with new ids): the outer loop and
        // the hole in the records' walking order, the profile's two
        // children not (their records' order skips a corner).
        let loops = [
            records(&[Ok("c2"), Err(315), Err(317), Ok("c3")]),
            records(&[Err(308), Ok("c1"), Ok("c0"), Err(310)]),
            records(&[Ok("c3"), Err(317), Ok("c2"), Err(315)]),
            records(&[Err(308), Ok("c0"), Err(310), Ok("c1")]),
        ];
        let got = ids_by_ends(&loops, &ring());
        let want: HashMap<Key, String> = [
            ((315, 0), "c4"),
            ((317, 0), "c5"),
            ((308, 0), "c6"),
            ((310, 0), "c7"),
        ]
        .into_iter()
        .map(|(k, id)| (k, id.to_owned()))
        .collect();
        assert_eq!(got, want);
        // A loop out of order that misses one curve takes it.
        let one = [records(&[Ok("c2"), Ok("c5"), Ok("c3"), Err(40)])];
        assert_eq!(
            ids_by_ends(&one, &ring()),
            HashMap::from([((40, 0), "c4".to_owned())])
        );
    }

    #[test]
    fn loop_records_two_sets_of_curves_could_close_get_none() {
        // A second way round the ring's corner (c9, c10): two sets close
        // the outer loop.
        let mut curves = ring();
        curves.push(ends("c9", [4.0, 0.0], [5.0, 5.0]));
        curves.push(ends("c10", [5.0, 5.0], [0.0, 4.0]));
        let loops = [records(&[Ok("c2"), Err(315), Err(317), Ok("c3")])];
        assert!(ids_by_ends(&loops, &curves).is_empty());
        // No curve of the sketch where the records' curves were.
        let gone: Vec<CurveEnds> = ring().into_iter().filter(|c| c.id != "c5").collect();
        assert!(ids_by_ends(&loops, &gone).is_empty());
        // The hole's sets agree, but its children give its records other
        // curves than the hole does: none.
        let swapped = [
            records(&[Err(308), Ok("c1"), Ok("c0"), Err(310)]),
            records(&[Err(310), Ok("c0"), Err(308), Ok("c1")]),
            records(&[Ok("c2"), Err(308), Err(310), Ok("c3")]),
        ];
        assert!(ids_by_ends(&swapped, &ring()).is_empty());
        // Every record named: nothing to find.
        let named = [records(&[Ok("c2"), Ok("c4"), Ok("c5"), Ok("c3")])];
        assert!(ids_by_ends(&named, &ring()).is_empty());
    }

    #[test]
    fn curve_ends_are_the_open_curves_with_both_points() {
        use super::super::super::ir::{SketchCurve, SketchDetail, SketchPoint};
        let point = |id: &str, x: f64| SketchPoint {
            id: Some(id.to_owned()),
            xyz: Some([x, 0.0, 0.0]),
            ..SketchPoint::default()
        };
        let curve = |id: &str, s: &str, e: &str, construction: bool| SketchCurve {
            id: Some(id.to_owned()),
            start_sketch_point: Some(Some(s.to_owned())),
            end_sketch_point: Some(Some(e.to_owned())),
            is_construction: Some(construction),
            ..SketchCurve::default()
        };
        let detail = SketchDetail {
            points: Some(vec![point("p0", 0.0), point("p1", 2.0)]),
            curves: Some(vec![
                curve("c0", "p0", "p1", false),
                // A construction line, a curve closed on one point, one
                // whose point is missing, and a circle.
                curve("c1", "p0", "p1", true),
                curve("c2", "p1", "p1", false),
                curve("c3", "p0", "p9", false),
                SketchCurve {
                    id: Some("c4".to_owned()),
                    ..SketchCurve::default()
                },
            ]),
            ..SketchDetail::default()
        };
        let info = SketchInfo {
            id: 77,
            detail,
            holders: Vec::new(),
            constraint_holders: Vec::new(),
        };
        let got = curve_ends(&[info]);
        assert_eq!(got.len(), 1);
        assert_eq!(got[&77], vec![ends("c0", [0.0, 0.0], [2.0, 0.0])]);
    }
}
