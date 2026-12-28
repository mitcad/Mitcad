// SPDX-License-Identifier: MIT
//! Surface cuts (`moSurfCut_c`), scales (`moScale_c`), and trimmed
//! (`moTrimRefSurface_c`) and extended (`moExtendRefSurface_c`) surfaces
//! (mitcad#6547): the bodies their records name, and what else they keep.
//!
//! A record names a body by an object of its class ([`BodyRef`]): the
//! class's tag (0x8000 or more), `02 00 00`, a u32 (0 a solid, 4 a surface
//! body), the body's number twice (u32), and about 50 bytes on (90 in the
//! later versions) a face record ([`faces::MARKER`]) whose first entry is a
//! face of that body *(the private corpus: every body of 15 surface cuts, 11
//! trims, 2 extensions and a scale)*. A list of them starts with its u16
//! count, right before the class of its first one.
//!
//! - A **surface cut** names the solid it cuts, then the surface. Which side
//!   it takes away is in none of its fields: the faces it made on the stored
//!   bodies tell, whose material lies on the side that stayed
//!   ([`kept_points`]).
//! - A **trim** has two lists, the surface it trims with and the trimmed
//!   ones, then for each trimmed one the piece that stays: `01 00`, a class
//!   tag, `01 00 00 00`, the centre of the piece's box and the box's
//!   diagonal (four f64, metres).
//! - An **extension** lists the edges it extends, each by its body and the
//!   face it bounds; its first dimension is how far.
//! - A **scale** ends with a u32 (1 the same along every axis, 0 not), the
//!   three factors (f64), a u32 0, a u16 0 and the u16 count of the bodies
//!   it names (0: the part's one body). It scales about the body's centre of
//!   volume *(four parts: their sketches against the stored bodies)*.

use std::collections::BTreeMap;

use super::archive;
use super::design::StoredFaces;
use super::faces::{self, FaceKey, V};

/// A body as a record names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BodyRef {
    /// Where its class's tag lies.
    pub at: usize,
    pub surface: bool,
    pub number: u32,
    /// A face of it, where the record names one.
    pub face: Option<FaceKey>,
}

/// The largest number of a body read.
const MAX_NUMBER: u32 = 100_000;

/// Within how many bytes after its numbers a body's face record starts.
const FACE_WITHIN: usize = 120;

/// The bodies the records in `d[from..to]` name, in their order.
pub(crate) fn bodies(d: &[u8], from: usize, to: usize) -> Vec<BodyRef> {
    let to = to.min(d.len());
    let mut out = Vec::new();
    let mut at = from;
    while at + 17 <= to {
        let q = at;
        at += 1;
        let tagged = d[q + 1] & 0x80 != 0 && d[q + 2..q + 5] == [2, 0, 0];
        if !tagged {
            continue;
        }
        let word = |k: usize| archive::u32_at(d, q + 5 + 4 * k);
        let (Some(kind @ (0 | 4)), Some(number), Some(again)) = (word(0), word(1), word(2)) else {
            continue;
        };
        if number != again || number == 0 || number > MAX_NUMBER {
            continue;
        }
        let end = q + 17;
        let face = faces::faces_of_records(d, end, to.min(end + FACE_WITHIN))
            .into_iter()
            .next();
        out.push(BodyRef {
            at: q,
            surface: kind == 4,
            number,
            face,
        });
        at = end;
    }
    out
}

/// The u16 before the classes that end at `at`: the tags (0x8000 or more)
/// and declarations (`ff ff 01 00`, a u16 length and the name) of the
/// objects a list's first object starts with. The list's count.
pub(crate) fn count_before(d: &[u8], at: usize, from: usize) -> Option<u16> {
    let mut at = at;
    loop {
        let declared = (4..48usize).find_map(|n| {
            let start = at.checked_sub(n + 6).filter(|&s| s >= from)?;
            (d.get(start..start + 4)? == [0xff, 0xff, 1, 0]
                && archive::u16_at(d, start + 4) == u16::try_from(n).ok()
                && d[start + 6..at].is_ascii())
            .then_some(start)
        });
        if let Some(start) = declared {
            at = start;
            continue;
        }
        let q = at.checked_sub(2).filter(|&q| q >= from)?;
        match archive::u16_at(d, q)? {
            0x8000.. => at = q,
            n => return Some(n),
        }
    }
}

/// The lists of `refs`: each starts at an object with its count before it.
/// None where a count does not match the objects after it.
fn lists<'a>(d: &[u8], from: usize, refs: &'a [BodyRef]) -> Option<Vec<&'a [BodyRef]>> {
    let mut out = Vec::new();
    let mut rest = refs;
    while let Some(first) = rest.first() {
        let count = usize::from(count_before(d, first.at, from)?);
        if count == 0 || count > rest.len() {
            return None;
        }
        let (list, more) = rest.split_at(count);
        if list[1..]
            .iter()
            .any(|r| count_before(d, r.at, from) != Some(0))
        {
            return None;
        }
        out.push(list);
        rest = more;
    }
    Some(out)
}

/// How a face's maker is known to the timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Maker {
    /// Its item.
    Item(i64),
    /// A feature that only changed the extent of the faces of a body: in
    /// MitCad they keep the names they had.
    Kept,
}

/// The timeline items that made a body's named face, its own first
/// (`remove_bodies::makers_of`), without the features that kept its name;
/// empty where the record names none or one of them is not translated.
pub(crate) fn makers(body: &BodyRef, maker: &dyn Fn(u32) -> Option<Maker>) -> Vec<i64> {
    let Some(face) = &body.face else {
        return Vec::new();
    };
    std::iter::once(face.feature)
        .chain(face.from.iter().map(|&(feature, _)| feature))
        .map(maker)
        .collect::<Option<Vec<Maker>>>()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|m| match m {
            Maker::Item(i) => Some(i),
            Maker::Kept => None,
        })
        .collect()
}

/// A surface cut: the solid and the surface it is cut by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Cut {
    pub solid: BodyRef,
    pub surface: BodyRef,
}

/// The surface cut whose record lies in `d[from..to]`.
pub(crate) fn cut(d: &[u8], from: usize, to: usize) -> Result<Cut, String> {
    let mut named: BTreeMap<(bool, u32), BodyRef> = BTreeMap::new();
    for body in bodies(d, from, to) {
        named.entry((body.surface, body.number)).or_insert(body);
    }
    let (surfaces, solids): (Vec<BodyRef>, Vec<BodyRef>) =
        named.into_values().partition(|b| b.surface);
    match (<[BodyRef; 1]>::try_from(solids), surfaces.len()) {
        (Ok([solid]), 1) => {
            let surface = surfaces.into_iter().next().ok_or(NO_SURFACE)?;
            Ok(Cut { solid, surface })
        }
        (Err(solids), _) if solids.len() > 1 => {
            Err("it cuts more than one body: not translated yet".to_owned())
        }
        (Err(_), _) => Err("the body it cuts was not read".to_owned()),
        (Ok(_), 0) => Err(NO_SURFACE.to_owned()),
        (Ok(_), _) => Err("it cuts by more than one surface: not translated yet".to_owned()),
    }
}

const NO_SURFACE: &str = "the surface it cuts by was not read";

/// How far under a face its material is looked at (metres): past what the
/// file rounds, far less than a wall.
const UNDER: f64 = 2e-5;

/// Points in the material the feature `cut` left, one under each face it
/// made on the stored bodies (metres): a point inside the face
/// ([`StoredFaces::face_point`]), stepped against its outward normal.
pub(crate) fn kept_points(stored: &StoredFaces, cut: u32) -> Vec<V> {
    stored
        .faces
        .iter()
        .enumerate()
        .filter(|(_, face)| {
            face.ids
                .iter()
                .any(|id| id.len() > 4 && id[1] == i64::from(cut))
        })
        .filter_map(|(k, face)| {
            let (_, point) = stored.face_point(face)?;
            let normal = match (face.plane, face.cone) {
                (Some((_, normal)), _) => normal,
                (_, Some(cone)) => cone.outward(point)?,
                _ => {
                    let &(body, place) = stored.final_at.get(k)?;
                    faces::outward_normal(stored.final_bodies.get(body)?, place, point)?
                }
            };
            Some(std::array::from_fn(|i| point[i] - UNDER * normal[i]))
        })
        .collect()
}

/// The box of a piece: its centre and its diagonal (metres).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Piece {
    pub centre: V,
    pub diagonal: f64,
}

/// The pieces the records in `d[from..to]` keep.
fn pieces(d: &[u8], from: usize, to: usize) -> Vec<Piece> {
    (from..to.min(d.len()).saturating_sub(40))
        .filter_map(|q| {
            let framed = d[q..q + 2] == [1, 0]
                && archive::u16_at(d, q + 2)? >= 0x8000
                && archive::u32_at(d, q + 4)? == 1;
            if !framed {
                return None;
            }
            let v = |k: usize| archive::f64_at(d, q + 8 + 8 * k).filter(|v| v.abs() < 1000.0);
            let (centre, diagonal) = ([v(0)?, v(1)?, v(2)?], v(3)?);
            // (Counted from 1, after its box.)
            (diagonal > 1e-7 && (1..100).contains(&archive::u32_at(d, q + 40)?))
                .then_some(Piece { centre, diagonal })
        })
        .collect()
}

/// A trim: the surface it trims with, and each trimmed one with the piece
/// of it that stays.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Trim {
    pub tool: BodyRef,
    pub trimmed: Vec<(BodyRef, Piece)>,
}

/// The trim whose record lies in `d[from..to]`.
pub(crate) fn trim(d: &[u8], from: usize, to: usize) -> Result<Trim, String> {
    let named = bodies(d, from, to);
    let lists = lists(d, from, &named).ok_or("the surfaces it trims were not read")?;
    let [tools, trimmed] = lists[..] else {
        return Err("the surfaces it trims were not read".to_owned());
    };
    let [tool] = tools else {
        return Err("it trims with more than one surface: not translated yet".to_owned());
    };
    let kept = pieces(d, trimmed.last().map_or(from, |b| b.at), to);
    if kept.len() != trimmed.len() {
        return Err("the pieces it keeps were not read".to_owned());
    }
    Ok(Trim {
        tool: tool.clone(),
        trimmed: trimmed.iter().cloned().zip(kept).collect(),
    })
}

/// An extension: the body and how many of its edges.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Extension {
    pub body: BodyRef,
    pub edges: usize,
}

/// The class of the object that lists an extension's edges.
const EXTENSION_DATA: &[u8] = b"moExtendRefSurfaceData_c";

/// The extension whose record lies in `d[from..to]`: its list of edges is
/// the first whose count matches the edges after it.
pub(crate) fn extension(d: &[u8], from: usize, to: usize) -> Result<Extension, String> {
    let to = to.min(d.len());
    // (Declared in the file's first extension, right before the list.)
    let after =
        archive::find(&d[..to], EXTENSION_DATA, from).map_or(from, |at| at + EXTENSION_DATA.len());
    let named = bodies(d, after, to);
    let start = named
        .iter()
        .position(|b| count_before(d, b.at, after.saturating_sub(2)).is_some_and(|n| n > 0))
        .ok_or("the edges it extends were not read")?;
    let count = usize::from(count_before(d, named[start].at, after.saturating_sub(2)).unwrap_or(0));
    let edges = named
        .get(start..start + count)
        .ok_or("the edges it extends were not read")?;
    let first = &edges[0];
    if edges
        .iter()
        .any(|b| !b.surface || b.number != first.number || b.face.is_none())
    {
        return Err(
            "it extends the edges of more than one surface body: not translated yet".to_owned(),
        );
    }
    Ok(Extension {
        body: first.clone(),
        edges: count,
    })
}

/// A scale: its factors along the axes, alike or not, and the body it names
/// (None: the part's one body).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Scale {
    pub uniform: bool,
    pub factors: V,
    pub body: Option<BodyRef>,
}

/// How many bytes may follow a scale that names no body: the next feature's
/// class tag, and up to two words at the end of the tree.
const SCALE_REST: usize = 10;

/// The scale whose record lies in `d[from..to]`.
pub(crate) fn scale(d: &[u8], from: usize, to: usize) -> Result<Scale, String> {
    let to = to.min(d.len());
    let factor = |v: f64| v.is_finite() && (1e-4..=1e4).contains(&v);
    let mut found = (from..to.saturating_sub(35)).filter_map(|q| {
        let uniform = match archive::u32_at(d, q)? {
            1 => true,
            0 => false,
            _ => return None,
        };
        let f = |k: usize| archive::f64_at(d, q + 4 + 8 * k).filter(|&v| factor(v));
        let factors = [f(0)?, f(1)?, f(2)?];
        let alike = factors[0] == factors[1] && factors[1] == factors[2];
        if uniform && !alike {
            return None;
        }
        let end = q + 28;
        // (The word is taken as "about the centre of volume": 0 in every
        // record seen.)
        if archive::u32_at(d, end)? != 0 || archive::u16_at(d, end + 4)? != 0 {
            return None;
        }
        let after = end + 8;
        let body = match archive::u16_at(d, end + 6)? {
            0 if to - after <= SCALE_REST => None,
            1 => {
                let body = bodies(d, after, to).into_iter().next()?;
                // Right after its count, but for the classes before it.
                (count_before(d, body.at, end + 6) == Some(1)).then_some(())?;
                Some(body)
            }
            _ => return None,
        };
        Some(Scale {
            uniform,
            factors,
            body,
        })
    });
    match (found.next(), found.next()) {
        (Some(scale), None) => Ok(scale),
        _ => Err("its factors were not read".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::super::faces::{Cone, StoredFace};
    use super::super::testdata::{body_reference as body, kept_piece as piece};
    use super::*;

    fn known(id: u32) -> Option<Maker> {
        match id {
            30 => Some(Maker::Kept),
            1..=29 => Some(Maker::Item(i64::from(id) + 100)),
            _ => None,
        }
    }

    #[test]
    fn a_body_is_known_past_the_features_that_kept_its_faces_names() {
        let mut d = Vec::new();
        body(&mut d, &[1, 0], 4, 5, &[30, 12, 4]);
        body(&mut d, &[0, 0], 4, 6, &[99, 4]);
        let named = bodies(&d, 0, d.len());
        assert_eq!(makers(&named[0], &known), [112, 104]);
        // One of its makers not translated: not known by them.
        assert!(makers(&named[1], &known).is_empty());
    }

    #[test]
    fn the_side_that_stays_is_under_the_faces_a_cut_made() {
        let named = |id: i64| StoredFace {
            ids: vec![vec![52, id, 9, 0, 1]],
            ..StoredFace::default()
        };
        // Its flat face z = 10 mm facing up, and a bore's wall.
        let flat = StoredFace {
            plane: Some(([0.0, 0.0, 0.01], [0.0, 0.0, 1.0])),
            loops: vec![vec![
                [0.0, 0.0, 0.01],
                [0.02, 0.0, 0.01],
                [0.02, 0.02, 0.01],
                [0.0, 0.02, 0.01],
            ]],
            ..named(8)
        };
        let wall = StoredFace {
            cone: Some(Cone {
                origin: [0.05, 0.0, 0.0],
                axis: [0.0, 0.0, 1.0],
                radius: 0.005,
                half_angle: 0.0,
                material_inside: false,
            }),
            ..named(8)
        };
        let other = StoredFace {
            ids: vec![vec![52, 3, 9, 0, 52, 8, 9, 0, 1]],
            ..flat.clone()
        };
        let stored = StoredFaces {
            faces: vec![flat, wall, other],
            surface_points: vec![
                ("plane", None),
                ("cylinder", Some([0.055, 0.0, 0.0])),
                ("plane", None),
            ],
            ..StoredFaces::default()
        };
        let points = kept_points(&stored, 8);
        assert_eq!(points.len(), 2, "{points:?}");
        assert!((points[0][2] - (0.01 - UNDER)).abs() < 1e-12);
        assert!(points[0][0] > 0.001 && points[0][0] < 0.019);
        // The material lies outside the bore.
        assert!((points[1][0] - (0.055 + UNDER)).abs() < 1e-12);
        assert!(kept_points(&stored, 4).is_empty());
    }

    #[test]
    fn a_trim_keeps_a_piece_of_each_surface() {
        let mut d = vec![0; 20];
        let declared = [
            &[1u8, 0, 0xff, 0xff, 1, 0, 16, 0][..],
            b"moConstSurfRef_w",
            &[0xff, 0xff, 1, 0, 19, 0],
            b"moCompSurfaceBody_c",
        ]
        .concat();
        body(&mut d, &declared, 4, 161, &[12]);
        body(&mut d, &[2, 0, 0xfd, 0x8b, 0xff, 0x8b], 4, 182, &[13]);
        body(&mut d, &[0, 0, 0xfd, 0x8b, 0xff, 0x8b], 4, 183, &[13]);
        let boxes = d.len();
        piece(&mut d, [0.019, 0.0, -0.014], 0.05, 1);
        piece(&mut d, [0.0193, 0.0, 0.0143], 0.049, 2);
        let read = trim(&d, 0, d.len()).expect("the trim");
        assert_eq!(read.tool.number, 161);
        let kept: Vec<(u32, V)> = read
            .trimmed
            .iter()
            .map(|(b, p)| (b.number, p.centre))
            .collect();
        assert_eq!(
            kept,
            [(182, [0.019, 0.0, -0.014]), (183, [0.0193, 0.0, 0.0143])]
        );
        // A piece short of the surfaces.
        assert!(trim(&d, 0, boxes + 52).unwrap_err().contains("pieces"));
        // Two surfaces to trim with.
        let mut two = vec![0; 20];
        body(&mut two, &[2, 0, 0xff, 0x8b], 4, 161, &[12]);
        body(&mut two, &[0, 0, 0xff, 0x8b], 4, 162, &[12]);
        body(&mut two, &[1, 0, 0xff, 0x8b], 4, 163, &[12]);
        piece(&mut two, [0.0; 3], 0.05, 1);
        let why = trim(&two, 0, two.len()).unwrap_err();
        assert!(why.contains("more than one"), "{why}");
    }
}
