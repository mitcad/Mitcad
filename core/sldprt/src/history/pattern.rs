// SPDX-License-Identifier: MIT
//! Linear and circular patterns of features (`moLPattern_c`,
//! `moCirPattern_c`, mitcad#2930): their counts, spacings, directions or
//! axis as the dump's `RectangularPatternFeature` and
//! `CircularPatternFeature` details. What they copy (their seeds) is read
//! by [`super::archive::feature_ids_after`] in [`super::design`].
//!
//! *Seen on NIST's models (the 21 linear and the circular pattern of the
//! 2018 files, each checked against the bodies the part stores):*
//!
//! - The counts are integer parameters `D1` (first direction) and `D2`
//!   (second), the spacings lengths `D3` and `D4`; a circular pattern's
//!   count is `D1`, its spacing the angle `D2` (`D3` is the count times
//!   the spacing: a full turn when it is 2π; a pattern spaced equally keeps
//!   only `D3`).
//! - Each direction (a linear pattern's edge, a circular pattern's axis) is
//!   a reference object in the pattern's span ending in a block of the
//!   line it names: `c7 cf ff ff c7 cf ff ff`, u32 0, u32 (a version),
//!   two zero doubles (one in older files; a u32 0 more before them in the
//!   newest, whose version u32 is 12000), the line's length, its start
//!   and its unit direction (metres) ([`lines`]); the first direction's
//!   comes first.
//! - Two bytes before the first reference object, then four zero bytes,
//!   are the directions' reverse flags ([`reversed`]): a linear pattern
//!   copies along a direction's line, against it where its flag is set; a
//!   circular pattern turns the negative way about its axis line unless
//!   its flag is set *(one circular pattern: the stored bodies' copies)*;
//!   a full turn needs no sense (the flags are not found before most of
//!   the private corpus's circular patterns, nearly all full turns).
//!   On the private corpus the linear patterns' flags and lines agree with
//!   the spacing dimension's witness points in all 83 patterns where those
//!   lie along the line, but in the newest saves (version 12000) the copies
//!   of three lab parts went the other way: the stored bodies decide
//!   first. A copy's stored face names the face it copies
//!   ([`stored_copies`]); a face copied to the first place along a
//!   direction lies one spacing along or against its line, and a circular
//!   pattern's first copy one spacing about its axis one way or the
//!   other. The flags only decide where no such pair of faces is stored.
//! - A direction's reference to a sketch line (no edge record in its
//!   object) keeps the line in its sketch's coordinates *(a corpus
//!   circular pattern whose stored copies turn about a line 60 mm from
//!   the block's)*: where the stored copies do not move along or about
//!   the block's line, a linear pattern's direction is the way its first
//!   copies move, a circular pattern's axis the circle through a face's
//!   centre and its first two copies'.
//! - The copies the user left out stand in an array of places
//!   ([`skipped`]): they come in as the pattern's suppressed elements
//!   (mitcad#7117).

use serde_json::{Value, json};

use super::archive::{self, Node};
use super::faces::StoredFace;

/// The start of a direction reference's line block.
const LINE_BLOCK: [u8; 8] = [0xc7, 0xcf, 0xff, 0xff, 0xc7, 0xcf, 0xff, 0xff];

const CM: f64 = 100.0;

/// A line a direction or axis reference keeps (metres, a unit direction).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line {
    pub start: [f64; 3],
    pub direction: [f64; 3],
}

/// The line blocks in `d[from..to]`: where each starts and its line.
pub fn lines(d: &[u8], from: usize, to: usize) -> Vec<(usize, Line)> {
    let mut out = Vec::new();
    let mut at = from;
    while let Some(q) = archive::find(d, &LINE_BLOCK, at) {
        if q >= to {
            break;
        }
        at = q + 1;
        if let Some(line) = line_at(d, q) {
            out.push((q, line));
        }
    }
    out
}

/// The line of the block at `q` (see the module docs): after the u32s two
/// zero doubles in the newer files, one in the older ones; the newest
/// (the u32 12000) have a u32 0 more before them.
fn line_at(d: &[u8], q: usize) -> Option<Line> {
    if archive::u32_at(d, q + 8)? != 0 {
        return None;
    }
    line_from(d, q + 16).or_else(|| line_from(d, q + 20))
}

/// A line block's doubles from `at` on: one or two zero doubles, the
/// length, the start and the unit direction.
fn line_from(d: &[u8], at: usize) -> Option<Line> {
    let f = |k: usize| archive::f64_at(d, at + 8 * k).filter(|v| v.is_finite());
    if f(0)? != 0.0 {
        return None;
    }
    let skip = if f(1)? == 0.0 { 2 } else { 1 };
    let g = |k: usize| f(skip + k);
    if g(0)? <= 0.0 {
        return None;
    }
    let start = [g(1)?, g(2)?, g(3)?];
    let direction = [g(4)?, g(5)?, g(6)?];
    let n = (direction[0].powi(2) + direction[1].powi(2) + direction[2].powi(2)).sqrt();
    if (n - 1.0).abs() > 1e-6 {
        return None;
    }
    Some(Line {
        start,
        direction: direction.map(|v| v / n),
    })
}

/// Whether an object's content starts at `c` as a reference object's
/// does: a reference, a reference `xx 80`, then u32 2.
fn reference_object(d: &[u8], c: usize) -> bool {
    d.get(c + 1).is_some_and(|b| b & 0x80 != 0)
        && d.get(c + 3) == Some(&0x80)
        && d.get(c + 4..c + 8) == Some(&[2, 0, 0, 0][..])
}

/// The reverse flags of a pattern's two directions: the two bytes six
/// before the class tag of the reference object whose line block is at
/// `q` (its first), four zero bytes between; searched back from `q` to
/// `from`. None where the bytes there are not two flags and four zeros.
pub fn reversed(d: &[u8], from: usize, q: usize) -> Option<[bool; 2]> {
    let mut t = q.checked_sub(2)?;
    while t >= from + 6 {
        let content = if d.get(t..t + 4) == Some(&[0xff, 0xff, 0x01, 0x00][..]) {
            // A class declaration: its name, then the object.
            let n = usize::from(archive::u16_at(d, t + 4)?);
            let name = d.get(t + 6..t + 6 + n)?;
            (n > 2 && name.iter().all(u8::is_ascii_graphic)).then_some(t + 6 + n)
        } else if d[t + 1] & 0x80 != 0 {
            Some(t + 2)
        } else {
            None
        };
        if content.is_some_and(|c| reference_object(d, c)) {
            let (a, b) = (d[t - 6], d[t - 5]);
            let zeros = d[t - 4..t].iter().all(|&x| x == 0);
            return (zeros && a <= 1 && b <= 1).then_some([a == 1, b == 1]);
        }
        t -= 1;
    }
    None
}

fn find<'a>(dims: &[&'a Node], name: &str) -> Option<&'a Node> {
    dims.iter().find(|n| n.name == name).copied()
}

fn count(d: &[u8], dims: &[&Node], name: &str) -> Option<u32> {
    find(dims, name)
        .and_then(|n| archive::integer_value(d, n))
        .filter(|c| (1..=100_000).contains(c))
}

fn value(d: &[u8], dims: &[&Node], name: &str) -> Option<f64> {
    find(dims, name)
        .and_then(|n| archive::dimension_value(d, n))
        .filter(|v| *v > 0.0)
}

fn quantity(n: u32) -> Value {
    json!({"kind": "parameter", "value": f64::from(n), "unit": ""})
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// A face's copy in the stored bodies: its place in the pattern (a number
/// per direction), the centre of the face it copies and the copy's
/// (metres).
#[derive(Debug, Clone, PartialEq)]
pub struct StoredCopy {
    pub place: Vec<i64>,
    pub from: [f64; 3],
    pub to: [f64; 3],
}

impl StoredCopy {
    /// Whether it is the first place along direction `k` (`1` there,
    /// zeros elsewhere).
    fn first_along(&self, k: usize) -> bool {
        self.place.get(k) == Some(&1) && self.place.iter().filter(|&&x| x != 0).count() == 1
    }
}

/// A pattern's copies in the stored bodies. A copy's face id is `kind,
/// pattern id, stamp, 0`, its place in the pattern (one number per
/// direction; `1` and zeros at the first place along a direction), then
/// the id of the face it copies *(NIST FTC 9: `57, 75, stamp, 0, 1, 0, 49,
/// 70, stamp, 0, 2, 0` for a copy of its first hole's face 2 at the first
/// place along its first direction)*. A centre is the mean of the face's
/// boundary points, which a copy moves with it.
pub fn stored_copies(id: u32, faces: &[StoredFace]) -> Vec<StoredCopy> {
    let centre = |f: &StoredFace| {
        let points: Vec<&[f64; 3]> = f.loops.iter().flatten().collect();
        (!points.is_empty()).then(|| {
            let n = points.len() as f64;
            std::array::from_fn(|i| points.iter().map(|p| p[i]).sum::<f64>() / n)
        })
    };
    let mut out = Vec::new();
    for (f, v) in faces.iter().flat_map(|f| f.ids.iter().map(move |v| (f, v))) {
        let Some((place, name)) = copy_name(id, v) else {
            continue;
        };
        let Some(copied) = faces.iter().find(|g| g.ids.iter().any(|n| n[..] == *name)) else {
            continue;
        };
        if let (Some(from), Some(to)) = (centre(copied), centre(f)) {
            out.push(StoredCopy {
                place: place.to_vec(),
                from,
                to,
            });
        }
    }
    out
}

/// A stored face name `v` of a copy pattern `id` made ([`stored_copies`]):
/// its place in the pattern (not all zeros) and the name of the face it
/// copies.
fn copy_name(id: u32, v: &[i64]) -> Option<(&[i64], &[i64])> {
    if v.len() < 8 || v[1] != i64::from(id) || v[3] != 0 {
        return None;
    }
    // Where the name of the face it copies starts.
    let m = (4..v.len() - 3)
        .find(|&m| (1..1000).contains(&v[m]) && v[m + 2] > 0xffff && v[m + 3] == 0)?;
    let place = &v[4..m];
    (!place.iter().all(|&x| x == 0)).then_some((place, &v[m..]))
}

/// The faces a pattern `id` copies where it copies only some of a hole's
/// cylinders, as the dump's face references: each named face of feature
/// `seed` the stored copies copy at every place of the pattern, where
/// another cylinder of the seed is copied at none *(the private corpus: a
/// hole with two centres, one copied by a circular pattern of eight, the
/// other by one of four)*. None otherwise: the pattern copies the whole
/// feature.
pub fn copied_cylinders(id: u32, seed: u32, faces: &[StoredFace]) -> Option<Vec<Value>> {
    let mut places: Vec<&[i64]> = Vec::new();
    // Each copied face name of the seed and the places it is copied to.
    let mut copied: Vec<(&[i64], Vec<&[i64]>)> = Vec::new();
    for v in faces.iter().flat_map(|f| &f.ids) {
        let Some((place, name)) = copy_name(id, v) else {
            continue;
        };
        if !places.contains(&place) {
            places.push(place);
        }
        if name[1] != i64::from(seed) {
            continue;
        }
        match copied.iter_mut().find(|(n, _)| *n == name) {
            Some((_, at)) if !at.contains(&place) => at.push(place),
            Some(_) => {}
            None => copied.push((name, vec![place])),
        }
    }
    let own = |f: &&StoredFace| {
        f.ids
            .iter()
            .any(|v| v.len() >= 4 && v[1] == i64::from(seed) && v[3] == 0)
    };
    let cylinders: Vec<&StoredFace> = faces
        .iter()
        .filter(own)
        .filter(|f| f.cone.is_some_and(|c| c.half_angle == 0.0))
        .collect();
    let named = |f: &StoredFace, names: &[&[i64]]| f.ids.iter().any(|v| names.contains(&&v[..]));
    let everywhere: Vec<&[i64]> = copied
        .iter()
        .filter(|(_, at)| at.len() == places.len())
        .map(|(n, _)| *n)
        .collect();
    let anywhere: Vec<&[i64]> = copied.iter().map(|(n, _)| *n).collect();
    let chosen: Vec<&StoredFace> = cylinders
        .iter()
        .copied()
        .filter(|f| named(f, &everywhere))
        .collect();
    let left_out = cylinders.iter().any(|f| !named(f, &anywhere));
    if chosen.is_empty() || !left_out || copied.len() != everywhere.len() {
        return None;
    }
    chosen
        .iter()
        .map(|f| {
            let point = on_cylinder(f)?;
            Some(json!({"kind": "face", "objectType": "BRepFace",
                "geometry": {"type": "Cylinder"}, "point_on_face": point.map(|x| x * CM)}))
        })
        .collect()
}

/// The faces a pattern `id` copies where the user picked the walls of holes
/// drawn in an extrusion's outline and not the extrusion, as the dump's face
/// references ([`copied_cylinders`]): every face the stored copies copy is a
/// hole's cylinder of feature `seed`, copied at every place, while another
/// cylinder of it is copied at none *(the private corpus: a plate drawn with
/// one hole near its round rim, a circular pattern of four of the hole; of the
/// 27 patterns that copy cylinders of one extrusion alone, the only one that
/// leaves faces of it out)* (mitcad#7117: the whole plate was copied).
pub fn copied_holes(id: u32, seed: u32, faces: &[StoredFace]) -> Option<Vec<Value>> {
    let holes: Vec<&[i64]> = faces
        .iter()
        .filter(|f| {
            f.cone
                .is_some_and(|c| c.half_angle == 0.0 && !c.material_inside)
        })
        .flat_map(|f| f.ids.iter().map(Vec::as_slice))
        .collect();
    let only_holes = faces
        .iter()
        .flat_map(|f| &f.ids)
        .filter_map(|v| copy_name(id, v))
        .all(|(_, name)| holes.contains(&name));
    copied_cylinders(id, seed, faces).filter(|_| only_holes)
}

/// A point inside a cylindrical face: on its surface at the middle of its
/// boundary along the axis, towards its first boundary point.
fn on_cylinder(f: &StoredFace) -> Option<[f64; 3]> {
    let c = f.cone?;
    let points: Vec<&[f64; 3]> = f.loops.iter().flatten().collect();
    let first = **points.first()?;
    let n = points.len() as f64;
    let mean: [f64; 3] = std::array::from_fn(|i| points.iter().map(|p| p[i]).sum::<f64>() / n);
    let axis_at = |p: [f64; 3]| {
        let t = dot(sub(p, c.origin), c.axis);
        std::array::from_fn::<f64, 3, _>(|i| c.origin[i] + t * c.axis[i])
    };
    let middle = axis_at(mean);
    let out = sub(first, axis_at(first));
    let r = dot(out, out).sqrt();
    (r > 0.0).then(|| std::array::from_fn(|i| middle[i] + out[i] / r * c.radius))
}

/// Whether the stored first copies along direction `k` go along `line`
/// at `spacing` (true) or against it (false); None where none moves along
/// it by the spacing (within 1 %).
fn sense_along(line: [f64; 3], spacing: f64, copies: &[StoredCopy], k: usize) -> Option<bool> {
    copies.iter().filter(|c| c.first_along(k)).find_map(|c| {
        let t = sub(c.to, c.from);
        let n = dot(t, t).sqrt();
        ((n - spacing).abs() <= 0.01 * spacing && dot(t, line).abs() > 0.999 * n)
            .then(|| dot(t, line) > 0.0)
    })
}

/// Direction `k` as the stored first copies along it move (a unit
/// vector), where one moves by the spacing (within 1 %): for a direction
/// whose line block is not in model coordinates (a sketch line's, kept in
/// its sketch's).
fn step_along(spacing: f64, copies: &[StoredCopy], k: usize) -> Option<[f64; 3]> {
    copies.iter().filter(|c| c.first_along(k)).find_map(|c| {
        let t = sub(c.to, c.from);
        let n = dot(t, t).sqrt();
        ((n - spacing).abs() <= 0.01 * spacing).then(|| t.map(|x| x / n))
    })
}

/// A circular pattern's axis as its stored copies turn about it: the
/// circle through a face's centre and its copies' at the first two
/// places, its normal the way they turn (they turn the positive way about
/// it); None where those are not stored or do not turn by the spacing
/// (within 1 %).
fn turned_axis(spacing: f64, copies: &[StoredCopy]) -> Option<Line> {
    let second = |c: &StoredCopy| {
        c.place.first() == Some(&2) && c.place.iter().filter(|&&x| x != 0).count() == 1
    };
    copies.iter().filter(|c| c.first_along(0)).find_map(|c1| {
        let c2 = copies.iter().find(|c| {
            let w = sub(c.from, c1.from);
            second(c) && dot(w, w) < 1e-18
        })?;
        let (p0, p1, p2) = (c1.from, c1.to, c2.to);
        let n = cross(sub(p1, p0), sub(p2, p1));
        let nn = dot(n, n);
        if nn < 1e-24 {
            return None;
        }
        // The circumcentre of p0, p1, p2.
        let (u, w) = (sub(p0, p2), sub(p1, p2));
        let uxw = cross(u, w);
        let k = 2.0 * dot(uxw, uxw);
        let t = cross(sub(w.map(|x| x * dot(u, u)), u.map(|x| x * dot(w, w))), uxw);
        let line = Line {
            start: std::array::from_fn(|i| p2[i] + t[i] / k),
            direction: n.map(|x| x / nn.sqrt()),
        };
        (sense_about(line, spacing, std::slice::from_ref(c1)) == Some(true)).then_some(line)
    })
}

/// Whether the stored first copies turn the positive way about `axis` by
/// `spacing` (within 1 %); None where none does either way.
fn sense_about(axis: Line, spacing: f64, copies: &[StoredCopy]) -> Option<bool> {
    let a = axis.direction;
    let off = |p: [f64; 3]| {
        let w = sub(p, axis.start);
        let along = dot(w, a);
        [
            w[0] - along * a[0],
            w[1] - along * a[1],
            w[2] - along * a[2],
        ]
    };
    copies.iter().filter(|c| c.first_along(0)).find_map(|c| {
        let (r0, r1) = (off(c.from), off(c.to));
        let (n0, n1) = (dot(r0, r0).sqrt(), dot(r1, r1).sqrt());
        if n0 < 1e-9 || (n0 - n1).abs() > 0.01 * n0 {
            return None;
        }
        let s = dot(cross(r0, r1), a);
        let angle = s.abs().atan2(dot(r0, r1));
        ((angle - spacing).abs() <= 0.01 * spacing).then_some(s > 0.0)
    })
}

/// A sketch-driven pattern's detail without its inputs (`moSketchPattern_c`,
/// the dump's `PointPatternFeature`): its copies sit at a sketch's points,
/// each the original moved without turning. From its stored copies
/// ([`stored_copies`]): each place's move (the one most of the faces
/// copied there share, within 1 µm: a later feature may have changed a
/// copied face), `anchor` a point on the original (the centre of the faces
/// copied to the first place) and `points` where it goes at each place, in
/// the places' order (centimetres) *(the private corpus: two parts'
/// patterns of a cut at a sketch's points, copies named by place 1, 2,
/// …)*. The driving sketch and the reference point the file keeps are not
/// read.
pub fn at_points(copies: &[StoredCopy]) -> Result<Value, String> {
    let alike = |a: [f64; 3], b: [f64; 3]| (0..3).all(|i| (a[i] - b[i]).abs() <= 1e-6);
    let mut places: Vec<&[i64]> = copies.iter().map(|c| c.place.as_slice()).collect();
    places.sort();
    places.dedup();
    let Some(&first) = places.first() else {
        return Err("its copies are not in the stored bodies".to_owned());
    };
    let moves: Vec<[f64; 3]> = places
        .iter()
        .map(|&place| {
            let at: Vec<[f64; 3]> = copies
                .iter()
                .filter(|c| c.place == place)
                .map(|c| sub(c.to, c.from))
                .collect();
            *at.iter()
                .max_by_key(|m| at.iter().filter(|o| alike(**m, **o)).count())
                .expect("a copy at its place")
        })
        .collect();
    // The faces copied to the first place by its move: their centre.
    let froms: Vec<[f64; 3]> = copies
        .iter()
        .filter(|c| c.place == first && alike(sub(c.to, c.from), moves[0]))
        .map(|c| c.from)
        .collect();
    let n = froms.len() as f64;
    let anchor: [f64; 3] = std::array::from_fn(|i| froms.iter().map(|f| f[i]).sum::<f64>() / n);
    let points: Vec<[f64; 3]> = moves
        .iter()
        .map(|moved| std::array::from_fn(|i| (anchor[i] + moved[i]) * CM))
        .collect();
    Ok(json!({"anchor": anchor.map(|v| v * CM), "points": points}))
}

/// A linear pattern's detail without its inputs: its counts, spacings and
/// directions (model coordinates, unit vectors) from the pattern's span
/// `d[node.end..to]` and its dimensions. Each direction goes the way the
/// stored bodies' first copies along it (`copies`, [`stored_copies`]) go
/// along its line; where they move by the spacing but not along the line
/// (a sketch line's block, in its sketch's coordinates), the way they
/// move; where none tells, along its line as its reverse flag says.
pub fn linear(
    d: &[u8],
    node: &Node,
    to: usize,
    dims: &[&Node],
    copies: &[StoredCopy],
) -> Result<Value, String> {
    let one = count(d, dims, "D1").ok_or("its count was not read")?;
    let two = match find(dims, "D2") {
        Some(_) => count(d, dims, "D2").ok_or("its second count was not read")?,
        None => 1,
    };
    let lines = lines(d, node.end, to);
    let spacings = [
        value(d, dims, "D3").ok_or("its spacing was not read")?,
        if two > 1 {
            value(d, dims, "D4").ok_or("the spacing of its second direction was not read")?
        } else {
            0.0
        },
    ];
    let flags = lines.first().and_then(|(q, _)| reversed(d, node.end, *q));
    let direction = |k: usize| -> Result<[f64; 3], String> {
        let line = lines.get(k).map(|(_, l)| l.direction);
        if let Some(v) = line
            && let Some(along) = sense_along(v, spacings[k], copies, k)
        {
            return Ok(if along { v } else { v.map(|x| -x) });
        }
        if let Some(step) = step_along(spacings[k], copies, k) {
            return Ok(step);
        }
        let v = line.ok_or("its directions were not read")?;
        let along = !flags.ok_or("the sense of its directions was not read")?[k];
        Ok(if along { v } else { v.map(|x| -x) })
    };
    let length = |v: f64| json!({"kind": "parameter", "value": v * CM, "unit": "cm"});
    let mut detail = json!({
        "quantityOne": quantity(one),
        "distanceOne": length(spacings[0]),
        "directionOne": direction(0)?,
        "patternDistanceType": "SpacingPatternDistanceType",
        // Whether the file rebuilds each copy in its place or moves the
        // original's tool is not decoded: the replay moves the tool first
        // (a copy of an extrusion keeps the profile moved, which rebuilt
        // in place a profile bounded by the body's edges may not find:
        // three lab parts), then rebuilds in place where that fails.
        "_ipt_compute": "undecoded",
    });
    if two > 1 {
        detail["quantityTwo"] = quantity(two);
        detail["distanceTwo"] = length(spacings[1]);
        detail["directionTwo"] = json!(direction(1)?);
    }
    // The copies it leaves out, by the model's numbers: along the first
    // direction first (one past its counts is from before they changed).
    let mut left_out: Vec<u32> = skipped::<2>(d, node.end, to, LINEAR_ITEM)?
        .into_iter()
        .filter(|&[a, b]| a < one && b < two)
        .map(|[a, b]| a + one * b)
        .filter(|&k| k > 0)
        .collect();
    left_out.sort_unstable();
    left_out.dedup();
    if !left_out.is_empty() {
        detail["suppressedElementsIds"] = json!(left_out);
    }
    Ok(detail)
}

/// The classes of the places a linear and a circular pattern leave out.
const LINEAR_ITEM: &[u8] = b"moLPatternItemId_c";
const CIRCULAR_ITEM: &[u8] = b"moCirPatternItemId_c";
/// The bytes after a left-out place's numbers.
const ITEM_TAIL: usize = 9;

/// The places a pattern leaves out, its span `d[from..to]` (mitcad#7117): an
/// array of objects of `class` (a u16 count, then each behind its class, the
/// first one's declared, the others' a tag), each the place's `N` numbers
/// (u32: one per direction, from 0 at the original) and [`ITEM_TAIL`] bytes
/// *(the private corpus: a linear pattern of 14 rows, five places listed,
/// one of them past its counts, the four others just those with no copy in
/// the stored bodies; six parts' circular patterns, theirs likewise)*. Empty
/// where the span declares no such object; an error where one is laid out
/// otherwise. (An array whose class another pattern of the part declared
/// before it is not read; the corpus has none.)
fn skipped<const N: usize>(
    d: &[u8],
    from: usize,
    to: usize,
    class: &[u8],
) -> Result<Vec<[u32; N]>, String> {
    let to = to.min(d.len());
    let Some(name) = archive::find(d, class, from).filter(|&q| q < to) else {
        return Ok(Vec::new());
    };
    let read = || -> Option<Vec<[u32; N]>> {
        // The declaration: `ff ff`, a u16, the name's length and the name.
        let start = name.checked_sub(6).filter(|&s| d[s..s + 2] == [0xff; 2])?;
        let count = usize::from(archive::u16_at(d, start.checked_sub(2)?)?);
        let mut at = name + class.len();
        let mut tag = None;
        let mut out = Vec::with_capacity(count);
        for k in 0..count {
            if k > 0 {
                let own = archive::u16_at(d, at).filter(|t| t & 0x8000 != 0 && *t != 0xffff)?;
                if *tag.get_or_insert(own) != own {
                    return None;
                }
                at += 2;
            }
            let mut place = [0; N];
            for (i, number) in place.iter_mut().enumerate() {
                *number = archive::u32_at(d, at + 4 * i)?;
            }
            out.push(place);
            at += 4 * N + ITEM_TAIL;
        }
        (count > 0 && at <= to).then_some(out)
    };
    read().ok_or_else(|| "its record was not read".to_owned())
}

/// A circular pattern's detail without its inputs: its count, total angle
/// (a full turn, or the spacing times one less than the count) and axis
/// (a fixed line, cm, turned so that the copies go the positive way about
/// it: the way the stored bodies' first copies turn, else as its reverse
/// flag says).
pub fn circular(
    d: &[u8],
    node: &Node,
    to: usize,
    dims: &[&Node],
    copies: &[StoredCopy],
) -> Result<Value, String> {
    let n = count(d, dims, "D1").ok_or("its count was not read")?;
    let tau = std::f64::consts::TAU;
    // Its spacing `D2`; a pattern spaced equally keeps only `D3`: 2π for a
    // full turn of `n` copies, else its total angle, the spacing `D3 / n`
    // or `D3 / (n - 1)` (both seen; the stored copies tell which).
    let spacings: Vec<f64> = match find(dims, "D2") {
        Some(_) => value(d, dims, "D2").into_iter().collect(),
        None => match value(d, dims, "D3") {
            Some(total) if (total - tau).abs() < 1e-6 || n < 2 => vec![total / f64::from(n)],
            Some(total) => vec![total / f64::from(n), total / f64::from(n - 1)],
            None => Vec::new(),
        },
    }
    .into_iter()
    .filter(|v| *v <= tau + 1e-9)
    .collect();
    if spacings.is_empty() {
        return Err("its angle was not read".to_owned());
    }
    let block = lines(d, node.end, to).first().copied();
    // The line block's axis where the stored copies turn about it by a
    // spacing; else the axis they turn about (a sketch line's block is in
    // its sketch's coordinates); else the block's with the first spacing,
    // its sense by its flag.
    let told = spacings.iter().find_map(|&s| {
        block
            .and_then(|(_, a)| sense_about(a, s, copies).map(|p| (s, a, p)))
            .or_else(|| turned_axis(s, copies).map(|t| (s, t, true)))
    });
    let spacing = told.map_or(spacings[0], |(s, _, _)| s);
    let full = (f64::from(n) * spacing - tau).abs() < 1e-6;
    // The copies it leaves out (the number of steps to each; one past its
    // count is from before that changed).
    let mut left_out: Vec<u32> = skipped::<1>(d, node.end, to, CIRCULAR_ITEM)?
        .into_iter()
        .map(|[k]| k)
        .filter(|&k| k > 0 && k < n)
        .collect();
    left_out.sort_unstable();
    left_out.dedup();
    let either_way = left_out.iter().all(|k| left_out.contains(&(n - k)));
    let (axis, positive) = match told {
        Some((_, a, positive)) => (a, positive),
        None => match block {
            Some((q, a)) => match reversed(d, node.end, q) {
                // Unflagged, the copies turn the negative way about the line.
                Some(flags) => (a, flags[0]),
                // A full turn's copies are the same either way round, where
                // those it leaves out are.
                None if full && either_way => (a, true),
                None => return Err("the sense of its turn was not read".to_owned()),
            },
            None => return Err("its axis was not read".to_owned()),
        },
    };
    let direction = if positive {
        axis.direction
    } else {
        axis.direction.map(|v| -v)
    };
    let total = if full {
        tau
    } else {
        f64::from(n.saturating_sub(1)) * spacing
    };
    let mut detail = json!({
        "quantity": quantity(n),
        "totalAngle": {"kind": "parameter", "value": total, "unit": "rad"},
        // The compute option is not decoded: the original's tool moved to
        // each copy, which gives the copies of the features translated
        // (holes, blind and through-all extrusions) as rebuilding them in
        // place does, and cuts them all at once (60 copies rebuilt one by
        // one took more than a minute on a lab part).
        "patternComputeOption": "IdenticalPatternCompute",
        "axis": {"kind": "construction_axis", "origin": null, "timeline_index": null,
                 "geometry": {"type": "InfiniteLine3D",
                              "origin": axis.start.map(|v| v * CM), "direction": direction}},
    });
    if !left_out.is_empty() {
        detail["suppressedElementsIds"] = json!(left_out);
    }
    Ok(detail)
}

#[cfg(test)]
mod left_out_tests {
    use super::{CIRCULAR_ITEM, LINEAR_ITEM, skipped};

    /// An array of the places a pattern leaves out, as the corpus keeps it:
    /// its count, then each place behind its class.
    fn array(class: &[u8], places: &[&[u32]]) -> Vec<u8> {
        let mut d = vec![0x8c, 0x84];
        d.extend((places.len() as u16).to_le_bytes());
        for (k, place) in places.iter().enumerate() {
            if k == 0 {
                d.extend([0xff, 0xff, 1, 0]);
                d.extend((class.len() as u16).to_le_bytes());
                d.extend(class);
            } else {
                d.extend([0xd0, 0x84]);
            }
            for n in *place {
                d.extend(n.to_le_bytes());
            }
            d.extend([0; 9]);
        }
        d
    }

    /// A linear pattern's left-out places, two numbers each, and a circular
    /// one's, one each (mitcad#7117); none where its span declares none; an
    /// error where the array ends early.
    #[test]
    fn the_copies_a_pattern_leaves_out() {
        let places: [&[u32]; 5] = [&[1, 1], &[0, 5], &[0, 11], &[0, 2], &[0, 8]];
        let mut d = vec![0; 20];
        d.extend(array(LINEAR_ITEM, &places));
        let end = d.len();
        d.extend([0; 40]);
        assert_eq!(
            skipped::<2>(&d, 0, d.len(), LINEAR_ITEM),
            Ok(vec![[1, 1], [0, 5], [0, 11], [0, 2], [0, 8]])
        );
        assert_eq!(skipped::<1>(&d, 0, d.len(), CIRCULAR_ITEM), Ok(vec![]));
        // Another pattern's, after the span.
        assert_eq!(skipped::<2>(&d, 0, 20, LINEAR_ITEM), Ok(vec![]));
        assert!(skipped::<2>(&d, 0, end - 1, LINEAR_ITEM).is_err());
        let round = array(CIRCULAR_ITEM, &[&[5], &[1]]);
        assert_eq!(
            skipped::<1>(&round, 0, round.len(), CIRCULAR_ITEM),
            Ok(vec![[5], [1]])
        );
    }
}
