// SPDX-License-Identifier: MIT
//! An assembly's mates (mitcad#2930): `Contents/Config-<id>-MatesList`.
//!
//! The stream is part of the file's object archive, whose objects carry no
//! length, so it is read by anchors (as the feature history is), each
//! checked on the corpus (`core/sldprt/README.md`, *Mates*):
//!
//! - **A mate** starts with its class (declared in place, `ff ff 01 00`, a
//!   u16 length and `moMateCoincident`, `moMateConcentric`,
//!   `moMateDistanceDim_c`, …, or a two-byte tag of a class declared
//!   before), a two-byte tag of the name's class, then its name (`ff fe
//!   ff`, a u8 length, UTF-16), eight flag bytes (`b0` 0 or 2, `b1` 0 or 1,
//!   `b4` 0 or 1, `b7` 0x40 or 0xc0, the others 0) and the mate's number
//!   (u32). A mate whose class is a tag takes its kind from its default
//!   name (`Coincident3`), else from another mate of the same tag that has
//!   one.
//! - **An entity** (each side of a mate) ends with its component's
//!   placement and an anchor: the placement twice (a byte 1, a byte 0, a
//!   byte 1 when a rotation of nine doubles follows, the translation and
//!   the scale 1.0, metres, the rows of the instance tree's placements),
//!   nine zero bytes (the second set on some sides: 3, 4, 8, …, of
//!   unknown meaning), in newer files one more u32, then the mate's number,
//!   the entity's number, a u32 kind and the version (`5000`, `7000`,
//!   `12000`, …; the oldest seen, 5000, in the owner's assemblies of
//!   7.12.2026, whose geometry follows the anchor at once).
//!   Some files write the mate's number as −12345: those entities belong
//!   to the mate before them. The 13000 and 14000 files also keep records
//!   without a placement: −12345 three times, the kind word and the
//!   version, then the geometry.
//! - **Its geometry** follows the anchor (at once in the older files, 4 to
//!   16 bytes on in newer ones): four doubles (the face's extent), a point
//!   and a unit direction (metres, in the assembly's coordinates), then
//!   for a plane its frame (a byte 1 and a rotation of nine doubles, or a
//!   byte 0; the translation; the scale 1.0), for a cylinder, a cone, a
//!   circle or an axis its radius and a byte 0 or 1, for a cone its
//!   half-angle, its radius and a byte 0 or 1. Some entities keep
//!   their geometry as an XT piece instead: those are not read.
//! - In newer files an entity also names its component, `instance-1@the
//!   assembly it is in`.
//!
//! What is not decoded: the flags (which one marks a suppressed mate or
//! its alignment); the import keeps a mate only where it holds at the
//! stored placements.

use crate::container::BLOCK_ID;
use crate::history::faces::{FaceKey, MARKER, faces_named};

/// What a mate ties.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MateKind {
    Coincident,
    Concentric,
    Parallel,
    Perpendicular,
    Distance,
    Angle,
    Tangent,
    Width,
    Slot,
    /// A kind not known (a renamed mate of a class declared elsewhere).
    Other,
}

impl MateKind {
    pub fn as_str(self) -> &'static str {
        match self {
            MateKind::Coincident => "coincident",
            MateKind::Concentric => "concentric",
            MateKind::Parallel => "parallel",
            MateKind::Perpendicular => "perpendicular",
            MateKind::Distance => "distance",
            MateKind::Angle => "angle",
            MateKind::Tangent => "tangent",
            MateKind::Width => "width",
            MateKind::Slot => "slot",
            MateKind::Other => "other",
        }
    }

    /// By the class's name.
    fn of_class(class: &str) -> MateKind {
        let rest = class.trim_start_matches("moMate");
        for (prefix, kind) in KINDS {
            if rest.starts_with(prefix) {
                return kind;
            }
        }
        if rest.starts_with("PlanarAngle") {
            return MateKind::Angle;
        }
        MateKind::Other
    }

    /// By a default name (`Coincident3`).
    fn of_name(name: &str) -> Option<MateKind> {
        let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
        KINDS.iter().find(|(p, _)| *p == stem).map(|(_, k)| *k)
    }
}

const KINDS: [(&str, MateKind); 9] = [
    ("Coincident", MateKind::Coincident),
    ("Concentric", MateKind::Concentric),
    ("Parallel", MateKind::Parallel),
    ("Perpendicular", MateKind::Perpendicular),
    ("Distance", MateKind::Distance),
    ("Angle", MateKind::Angle),
    ("Tangent", MateKind::Tangent),
    ("Width", MateKind::Width),
    ("Slot", MateKind::Slot),
];

/// An entity's geometry, metres, in the assembly's coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Plane {
        point: [f64; 3],
        normal: [f64; 3],
    },
    /// A cylinder, a cone, a circle or an axis: its axis.
    Axis {
        point: [f64; 3],
        direction: [f64; 3],
        radius: f64,
    },
    /// A circular edge (kept as an XT piece): its centre, the normal of
    /// its plane and its radius.
    Circle {
        centre: [f64; 3],
        normal: [f64; 3],
        radius: f64,
    },
    /// A straight edge or a sketch line: a point on it and its direction.
    Line {
        point: [f64; 3],
        direction: [f64; 3],
    },
    /// A vertex or a sketch point.
    Point {
        point: [f64; 3],
    },
}

/// One side of a mate.
#[derive(Clone, Debug, PartialEq)]
pub struct MateEntity {
    /// Its component's placement when the mate was solved: 16 numbers as
    /// the instance tree's (`p' = p R + t`, metres).
    pub transform: Option<[f64; 16]>,
    /// `instance-1@assembly`, in newer files.
    pub component: Option<String>,
    pub shape: Option<Shape>,
    /// Kept as an XT piece (a wire of one edge, assembly coordinates).
    pub as_xt: bool,
    /// The faces its records name (the feature tree's face records,
    /// [`crate::history::faces`]): the side's face first.
    pub faces: Vec<FaceKey>,
    /// It has a number of its own: not one of the records some files
    /// write before the sides (−12345).
    pub numbered: bool,
    /// The only side of its mate, its records naming it a default plane of
    /// its component (`Front Plane@<component>`, `Front@<component>`): the
    /// other side, kept by no record, is the assembly's own origin plane
    /// (33 of 33 such coincident mates on the corpus lie through the
    /// assembly's origin, along one of its axes).
    pub on_default_plane: bool,
}

impl MateEntity {
    /// The placement as `p' = m p + t` (rows of `m`, metres).
    pub fn placement(&self) -> Option<([[f64; 3]; 3], [f64; 3])> {
        self.transform.map(|x| crate::assembly::rows_placement(&x))
    }
}

/// A mate.
#[derive(Clone, Debug, PartialEq)]
pub struct Mate {
    pub name: String,
    pub kind: MateKind,
    pub entities: Vec<MateEntity>,
}

/// The mate number some files write in their entities (−12345).
const UNSET: u32 = 0xffff_cfc7;

fn u16_at(d: &[u8], p: usize) -> Option<u16> {
    Some(u16::from_le_bytes(d.get(p..p + 2)?.try_into().ok()?))
}

fn u32_at(d: &[u8], p: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(p..p + 4)?.try_into().ok()?))
}

fn f64_at(d: &[u8], p: usize) -> Option<f64> {
    Some(f64::from_le_bytes(d.get(p..p + 8)?.try_into().ok()?))
}

/// A name at `p` (`ff fe ff`, u8 length, UTF-16) and where it ends.
fn name_at(d: &[u8], p: usize) -> Option<(String, usize)> {
    if d.get(p..p + 3)? != [0xff, 0xfe, 0xff] {
        return None;
    }
    let n = usize::from(*d.get(p + 3)?);
    let bytes = d.get(p + 4..p + 4 + 2 * n)?;
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    Some((String::from_utf16(&units).ok()?, p + 4 + 2 * n))
}

struct Head {
    at: usize,
    name: String,
    number: u32,
    class: Option<String>,
    tag: Option<u16>,
}

/// The class declared right before `end` (`ff ff 01 00`, u16 length,
/// ASCII), if any.
fn declared_before(d: &[u8], end: usize) -> Option<String> {
    for len in 6..64usize {
        let start = end.checked_sub(len + 6)?;
        if d[start..start + 4] == [0xff, 0xff, 0x01, 0x00]
            && u16_at(d, start + 4) == Some(len as u16)
        {
            let name = &d[start + 6..end];
            if name.starts_with(b"moMate")
                && name.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_')
            {
                return Some(String::from_utf8_lossy(name).into_owned());
            }
        }
    }
    None
}

fn heads(d: &[u8]) -> Vec<Head> {
    let mut out: Vec<Head> = Vec::new();
    let mut p = 4;
    while p + 4 < d.len() {
        if d[p..p + 3] != [0xff, 0xfe, 0xff] {
            p += 1;
            continue;
        }
        let Some((name, end)) = name_at(d, p) else {
            p += 1;
            continue;
        };
        let flags = d.get(end..end + 8);
        let ok = flags.is_some_and(|f| {
            matches!(f[0], 0 | 2)
                && matches!(f[1], 0 | 1)
                && f[2] == 0
                && f[3] == 0
                && matches!(f[4], 0 | 1)
                && f[5] == 0
                && f[6] == 0
                && matches!(f[7], 0x40 | 0xc0)
        });
        let number = u32_at(d, end + 8);
        match (ok, number) {
            (true, Some(number)) if !name.is_empty() && number != u32::MAX => {
                // The name's class tag is the two bytes before the name;
                // the mate's class is declared before it, or is a tag.
                let class = declared_before(d, p - 2);
                let tag = if class.is_none() {
                    u16_at(d, p - 4).filter(|t| t & 0x8000 != 0)
                } else {
                    None
                };
                if !out.iter().any(|h| h.number == number) {
                    out.push(Head {
                        at: p,
                        name,
                        number,
                        class,
                        tag,
                    });
                }
                p = end + 12;
            }
            _ => p += 1,
        }
    }
    out
}

#[derive(Clone)]
struct Anchor {
    at: usize,
    mate: u32,
    entity: MateEntity,
}

/// A placement (`01 00 r [9 doubles] 3 doubles 1.0`) at `s`, and its end.
fn placement_at(d: &[u8], s: usize) -> Option<([f64; 16], usize)> {
    if *d.get(s)? != 1 || *d.get(s + 1)? != 0 || *d.get(s + 2)? > 1 {
        return None;
    }
    let mut p = s + 3;
    let mut rotation = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    if d[s + 2] == 1 {
        for (i, v) in rotation.iter_mut().enumerate() {
            *v = f64_at(d, p + 8 * i)?;
            if v.is_nan() || v.abs() > 1.000_001 {
                return None;
            }
        }
        p += 72;
    }
    let mut t = [0.0; 3];
    for (i, v) in t.iter_mut().enumerate() {
        *v = f64_at(d, p + 8 * i)?;
        if v.is_nan() || v.abs() >= 1e4 {
            return None;
        }
    }
    if f64_at(d, p + 24)? != 1.0 {
        return None;
    }
    let mut x = [0.0; 16];
    for r in 0..3 {
        for c in 0..3 {
            x[4 * r + c] = rotation[3 * r + c];
        }
    }
    x[12..15].copy_from_slice(&t);
    x[15] = 1.0;
    Some((x, p + 32))
}

/// The placement stored twice right before the zeros at `zeros` (a few
/// more zero bytes may lie between).
fn placement_before(d: &[u8], zeros: usize) -> Option<[f64; 16]> {
    for s in zeros.saturating_sub(260)..zeros {
        let Some((x, end)) = placement_at(d, s) else {
            continue;
        };
        if d.get(end) != Some(&0) {
            continue;
        }
        let Some((_, end2)) = placement_at(d, end + 1) else {
            continue;
        };
        if end2 <= zeros && zeros - end2 <= 8 && d[end2..zeros].iter().all(|b| *b == 0) {
            return Some(x);
        }
    }
    None
}

/// A plane's frame at `q`: a byte 1 and a rotation of nine doubles, or a
/// byte 0; the translation; the scale 1.0.
fn frame_at(d: &[u8], q: usize) -> bool {
    let n = match d.get(q) {
        Some(1) => 12,
        Some(0) => 3,
        _ => return false,
    };
    (0..n).all(|i| f64_at(d, q + 1 + 8 * i).is_some_and(|v| v.is_finite() && v.abs() < 1e4))
        && f64_at(d, q + 1 + 8 * n) == Some(1.0)
}

/// An XT piece's edge: a circle or a line (assembly coordinates, metres).
fn xt_edge(d: &[u8]) -> Option<Shape> {
    let data = crate::container::blocks(d).into_iter().next()?.ok()?;
    let file = mitcad_xt::read::XtFile::parse(&data).ok()?;
    if let Some(c) = file.of_type(mitcad_xt::schema::node::CIRCLE).next() {
        return Some(Shape::Circle {
            centre: c.vector("centre")?,
            normal: c.vector("normal")?,
            radius: c.real("radius")?,
        });
    }
    let l = file.of_type(mitcad_xt::schema::node::LINE).next()?;
    Some(Shape::Line {
        point: l.vector("pvec")?,
        direction: l.vector("direction")?,
    })
}

fn is_unit(v: [f64; 3]) -> bool {
    ((v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt() - 1.0).abs() <= 1e-6
}

/// The geometry after an anchor ending at `g`.
fn shape_after(d: &[u8], g: usize) -> (Option<Shape>, bool) {
    let window = d
        .get(g..(g + 80 + BLOCK_ID.len()).min(d.len()))
        .unwrap_or(&[]);
    if window.windows(BLOCK_ID.len()).any(|w| w == BLOCK_ID) {
        return (d.get(g..).and_then(xt_edge), true);
    }
    // A face's or an axis's: its extent, a point, a direction (4 to 16
    // bytes on in newer files, other byte offsets in some).
    for k in OFFSETS {
        let p = g + k;
        let Some(v) = (0..10)
            .map(|i| f64_at(d, p + 8 * i))
            .collect::<Option<Vec<f64>>>()
        else {
            continue;
        };
        if !v.iter().all(|x| x.is_finite()) || !v[..7].iter().all(|x| x.abs() < 100.0) {
            continue;
        }
        let dir = [v[7], v[8], v[9]];
        if !is_unit(dir) {
            continue;
        }
        let point = [v[4], v[5], v[6]];
        let after = p + 80;
        if frame_at(d, after) {
            return (Some(Shape::Plane { point, normal: dir }), false);
        }
        // A cone: its extent's last two values 1 and −1, its half-angle,
        // then its radius (991 of 991 on the corpus; no cylinder's radius
        // is followed by such a value, and the same values at other byte
        // offsets misread a cylinder).
        if let (Some(angle), Some(r)) = (f64_at(d, after), f64_at(d, after + 8))
            && v[2] == 1.0
            && v[3] == -1.0
            && angle > 0.0
            && angle < std::f64::consts::FRAC_PI_2
            && r > 1e-6
            && r < 100.0
            && matches!(d.get(after + 16), Some(0 | 1))
        {
            return (
                Some(Shape::Axis {
                    point,
                    direction: dir,
                    radius: r,
                }),
                false,
            );
        }
        if let Some(r) = f64_at(d, after)
            && r > 1e-6
            && r < 100.0
            && matches!(d.get(after + 8), Some(0 | 1))
        {
            return (
                Some(Shape::Axis {
                    point,
                    direction: dir,
                    radius: r,
                }),
                false,
            );
        }
    }
    // A line's: 0, its length, its start, its direction.
    for k in OFFSETS {
        let p = g + k;
        let Some(v) = (0..8)
            .map(|i| f64_at(d, p + 8 * i))
            .collect::<Option<Vec<f64>>>()
        else {
            continue;
        };
        let dir = [v[5], v[6], v[7]];
        if v.iter().all(|x| x.is_finite())
            && v[..5].iter().all(|x| x.abs() < 100.0)
            && v[0] == 0.0
            && v[1] > 0.0
            && is_unit(dir)
        {
            return (
                Some(Shape::Line {
                    point: [v[2], v[3], v[4]],
                    direction: dir,
                }),
                false,
            );
        }
    }
    // An axis after a run of eight or more ff bytes and six more: a point,
    // a direction, the radius (newer files).
    let window = d.get(g..(g + 80).min(d.len())).unwrap_or(&[]);
    if let Some(at) = window.windows(8).position(|w| w == [0xff; 8]) {
        let mut q = g + at + 8;
        while d.get(q) == Some(&0xff) {
            q += 1;
        }
        let p = q + 6;
        if let Some(v) = (0..7)
            .map(|i| f64_at(d, p + 8 * i))
            .collect::<Option<Vec<f64>>>()
        {
            let dir = [v[3], v[4], v[5]];
            if v.iter().all(|x| x.is_finite())
                && v[..3].iter().all(|x| x.abs() < 100.0)
                && is_unit(dir)
                && v[6] > 1e-6
                && v[6] < 100.0
            {
                return (
                    Some(Shape::Axis {
                        point: [v[0], v[1], v[2]],
                        direction: dir,
                        radius: v[6],
                    }),
                    false,
                );
            }
        }
    }
    // A point: three doubles, then the mate's end (16 zero bytes and an
    // empty name) or three class tags and `02 00`.
    if let Some(v) = (0..3)
        .map(|i| f64_at(d, g + 8 * i))
        .collect::<Option<Vec<f64>>>()
        && v.iter().all(|x| x.is_finite() && x.abs() < 100.0)
        && let Some(tail) = d.get(g + 24..g + 43)
    {
        let ends = tail[..16].iter().all(|b| *b == 0) && tail[16..19] == [0xff, 0xfe, 0xff];
        let tags = tail[1] & 0x80 != 0
            && tail[3] & 0x80 != 0
            && tail[5] & 0x80 != 0
            && tail[6..8] == [2, 0];
        if ends || tags {
            return (
                Some(Shape::Point {
                    point: [v[0], v[1], v[2]],
                }),
                false,
            );
        }
    }
    (None, false)
}

/// The byte offsets after an anchor the geometry is tried at: the ones
/// seen in most files first, then every other one up to 24.
const OFFSETS: [usize; 25] = [
    0, 4, 8, 12, 16, 1, 2, 3, 5, 6, 7, 9, 10, 11, 13, 14, 15, 17, 18, 19, 20, 21, 22, 23, 24,
];

/// The anchors of the entities, in order.
fn anchors(d: &[u8]) -> Vec<Anchor> {
    let mut out = Vec::new();
    let mut p = 0;
    let mut previous = 0;
    while p + 9 + 16 <= d.len() {
        // The records of the 13000 and 14000 files without a placement:
        // −12345 three times, the kind word and the version.
        let sentinels = d[p..p + 12].chunks(4).all(|w| w == UNSET.to_le_bytes());
        if sentinels
            && let (Some(kind), Some(version)) = (u32_at(d, p + 12), u32_at(d, p + 16))
            && kind < 16
            && version % 1000 == 0
            && (5000..=40000).contains(&version)
        {
            let g = p + 20;
            let (shape, as_xt) = shape_after(d, g);
            out.push(Anchor {
                at: p,
                mate: UNSET,
                entity: MateEntity {
                    transform: None,
                    component: component_name(&d[previous..p]),
                    shape,
                    as_xt,
                    faces: faces_named(d, previous, p),
                    numbered: false,
                    on_default_plane: false,
                },
            });
            previous = g;
            p = g;
            continue;
        }
        // Nine zero bytes, the second of which some sides set (3, 4, 8,
        // 0x33, 0x3e seen in the 5000 and 8000 files; mitcad#2930).
        if d[p] != 0 || d[p + 2..p + 9].iter().any(|b| *b != 0) {
            p += 1;
            continue;
        }
        let mut found = None;
        for extra in [4usize, 0] {
            let base = p + 9 + extra;
            let (Some(mate), Some(kind), Some(version)) =
                (u32_at(d, base), u32_at(d, base + 8), u32_at(d, base + 12))
            else {
                continue;
            };
            if kind < 16 && version % 1000 == 0 && (5000..=40000).contains(&version) {
                found = Some((mate, base + 16));
                break;
            }
        }
        let Some((mate, g)) = found else {
            p += 1;
            continue;
        };
        let (shape, as_xt) = shape_after(d, g);
        let component = component_name(&d[previous..p]);
        let faces = faces_named(d, previous, p);
        out.push(Anchor {
            at: p,
            mate,
            entity: MateEntity {
                transform: placement_before(d, p),
                component,
                shape,
                as_xt,
                faces,
                numbered: mate != UNSET,
                on_default_plane: false,
            },
        });
        previous = g;
        p = g;
    }
    out
}

/// The default planes a mate's bytes name (`Front Plane@<path>`, or
/// `Front@<path>` in older templates): each plane's normal in its
/// component (Front z, Top y, Right x; the oldest templates' Side, their
/// third plane beside Front and Top, x) and the path.
fn default_planes(span: &[u8]) -> Vec<([f64; 3], String)> {
    let mut out = Vec::new();
    let mut p = 0;
    while p + 4 <= span.len() {
        if let Some((name, end)) = name_at(span, p) {
            // Older templates name them Front, Top and Right, the oldest
            // Front, Top and Side (mitcad#2930).
            for (prefix, normal) in [
                ("Front Plane@", [0.0, 0.0, 1.0]),
                ("Top Plane@", [0.0, 1.0, 0.0]),
                ("Right Plane@", [1.0, 0.0, 0.0]),
                ("Front@", [0.0, 0.0, 1.0]),
                ("Top@", [0.0, 1.0, 0.0]),
                ("Right@", [1.0, 0.0, 0.0]),
                ("Side@", [1.0, 0.0, 0.0]),
            ] {
                if let Some(path) = name.strip_prefix(prefix) {
                    out.push((normal, path.to_owned()));
                }
            }
            p = end.max(p + 1);
        } else {
            p += 1;
        }
    }
    out
}

/// The first `instance@assembly` name in a span.
fn component_name(span: &[u8]) -> Option<String> {
    let mut p = 0;
    while p + 4 <= span.len() {
        if let Some((name, end)) = name_at(span, p) {
            if name.contains('@') && !name.contains('\\') {
                return Some(name);
            }
            p = end.max(p + 1);
        } else {
            p += 1;
        }
    }
    None
}

/// Whether two sides' shapes are one place: a plane's or an axis's point
/// and direction the same (within 1e-9 m), whatever their extents.
fn same_place(a: Option<Shape>, b: Option<Shape>) -> bool {
    let close = |x: [f64; 3], y: [f64; 3]| (0..3).all(|i| (x[i] - y[i]).abs() <= 1e-9);
    match (a, b) {
        (
            Some(Shape::Plane {
                point: pa,
                normal: na,
            }),
            Some(Shape::Plane {
                point: pb,
                normal: nb,
            }),
        )
        | (
            Some(Shape::Axis {
                point: pa,
                direction: na,
                ..
            }),
            Some(Shape::Axis {
                point: pb,
                direction: nb,
                ..
            }),
        ) => close(pa, pb) && close(na, nb),
        _ => false,
    }
}

/// A mate's sides among the anchors (`span` those between its name and
/// the next mate's): those of its `number`; else (files whose sides carry
/// numbers of their own) the two numbered sides with placements before the
/// next mate, or one such beside one of the assembly's own, or that one
/// alone; else the records without a number there.
fn sides<'a>(
    number: u32,
    anchors: &'a [Anchor],
    span: Vec<&'a Anchor>,
    names_default_plane: bool,
) -> Vec<&'a Anchor> {
    let own: Vec<&Anchor> = anchors.iter().filter(|a| a.mate == number).collect();
    let real: Vec<&Anchor> = span
        .iter()
        .copied()
        .filter(|a| a.entity.numbered && a.entity.transform.is_some())
        .collect();
    // Numbered sides with neither a placement nor a name, with geometry
    // and the number next to the one placed side's: the assembly's own
    // geometry (its default planes), that side's other side in the 14000
    // files (mitcad#2930). (The look-alikes right after a mate's name keep
    // no such number.) A mate that names a default plane of its component
    // keeps its one placed side, its other the assembly's origin plane
    // (`on_default_plane`).
    let assembly_own: Vec<&Anchor> = span
        .iter()
        .copied()
        .filter(|a| {
            a.entity.numbered
                && a.entity.transform.is_none()
                && a.entity.component.is_none()
                && a.entity.shape.is_some()
                && !names_default_plane
                && real.len() == 1
                && real[0].mate.abs_diff(a.mate) == 1
        })
        .collect();
    if own.len() >= 2 {
        own
    } else if real.len() == 2 {
        real
    } else if real.len() == 1 && assembly_own.len() == 1 {
        let mut both = real;
        both.extend(assembly_own);
        both.sort_by_key(|a| a.at);
        both
    } else if real.len() == 1 && own.is_empty() && span.iter().all(|a| a.entity.numbered) {
        // One placed side and none of the assembly's own beside it (a
        // look-alike's number, or the mate names a default plane): that
        // side alone, not none (mitcad#2930).
        real
    } else if span.iter().all(|a| a.entity.numbered) {
        // No records without a number: the side of its number, if any.
        own
    } else {
        let records: Vec<&Anchor> = span.into_iter().filter(|a| !a.entity.numbered).collect();
        // More records than sides: the two with placements (the
        // others keep a part elsewhere, an older state).
        let placed: Vec<&Anchor> = records
            .iter()
            .copied()
            .filter(|a| a.entity.transform.is_some())
            .collect();
        // More records than sides, none placed: the two that name
        // their components, where each other record repeats the
        // geometry of one of them (a face's record after its
        // component's, mitcad#2930).
        let named: Vec<&Anchor> = records
            .iter()
            .copied()
            .filter(|a| a.entity.component.is_some())
            .collect();
        let repeats = |a: &Anchor| {
            named
                .iter()
                .any(|n| same_place(a.entity.shape, n.entity.shape))
        };
        if records.len() > 2 && placed.len() == 2 {
            placed
        } else if records.len() > 2
            && placed.is_empty()
            && named.len() == 2
            && records
                .iter()
                .all(|a| a.entity.component.is_some() || repeats(a))
        {
            named
        } else {
            records
        }
    }
}

/// Reads a mates list.
pub fn read(d: &[u8]) -> Vec<Mate> {
    let heads = heads(d);
    let anchors = anchors(d);
    // Kinds: declared, else by the default name, else by a tag another
    // mate's default name ties to a kind.
    let mut kinds: Vec<Option<MateKind>> = heads
        .iter()
        .map(|h| {
            h.class
                .as_deref()
                .map(MateKind::of_class)
                .or_else(|| MateKind::of_name(&h.name))
        })
        .collect();
    let mut by_tag: Vec<(u16, MateKind)> = Vec::new();
    let mut conflicting: Vec<u16> = Vec::new();
    for (h, k) in heads.iter().zip(&kinds) {
        if let (Some(t), Some(k)) = (h.tag, k) {
            match by_tag.iter().find(|(x, _)| *x == t) {
                Some((_, known)) if known != k => conflicting.push(t),
                Some(_) => {}
                None => by_tag.push((t, *k)),
            }
        }
    }
    for (h, k) in heads.iter().zip(kinds.iter_mut()) {
        if k.is_none()
            && let Some(t) = h.tag
            && !conflicting.contains(&t)
        {
            *k = by_tag.iter().find(|(x, _)| *x == t).map(|(_, k)| *k);
        }
    }
    let mut mates = Vec::new();
    for (i, h) in heads.iter().enumerate() {
        let end = heads.get(i + 1).map_or(d.len(), |n| n.at);
        // Its sides: those of its number; else (files whose sides carry
        // numbers of their own) the two numbered sides with placements
        // before the next mate; else the records without a number there.
        let span: Vec<&Anchor> = anchors
            .iter()
            .filter(|a| a.at > h.at && a.at < end)
            .collect();
        let names_default_plane = !default_planes(&d[h.at..end]).is_empty();
        let chosen = sides(h.number, &anchors, span, names_default_plane);
        let mut own: Vec<MateEntity> = chosen.into_iter().map(|a| a.entity.clone()).collect();
        // One side, named a default plane of its component: the other side
        // is the assembly's own origin plane.
        if own.len() == 1 && names_default_plane {
            own[0].on_default_plane = true;
        }
        mates.push(Mate {
            name: h.name.clone(),
            kind: kinds[i].unwrap_or(MateKind::Other),
            entities: own,
        });
    }
    mates
}

/// A side to write: its component's placement (the instance tree's 16
/// numbers, the identity without), its geometry, and the face its record
/// names (feature id, stamp, place), if any.
pub type WriteSide = (Option<[f64; 16]>, Shape, Option<(u32, u32, u32)>);

/// A mate to write: its class, its name and its sides.
pub type WriteMate<'a> = (&'a str, &'a str, Vec<WriteSide>);

/// Writes a mates list in the layout of the older files (tests): each
/// mate its class declared or by tag, its name, two entities with their
/// placements and geometry.
pub fn write(mates: &[WriteMate<'_>]) -> Vec<u8> {
    let mut out = (mates.len() as u16).to_le_bytes().to_vec();
    let mut declared: Vec<&str> = Vec::new();
    let mut entity = 0u32;
    for (number, (class, name, entities)) in mates.iter().enumerate() {
        let number = 20 + number as u32;
        if declared.contains(class) {
            let tag = 0x8040 + declared.iter().position(|c| c == class).unwrap_or(0) as u16;
            out.extend_from_slice(&tag.to_le_bytes());
        } else {
            out.extend_from_slice(&[0xff, 0xff, 0x01, 0x00]);
            out.extend_from_slice(&(class.len() as u16).to_le_bytes());
            out.extend_from_slice(class.as_bytes());
            declared.push(class);
        }
        // The name's class tag, the name, the flags, the number.
        out.extend_from_slice(&[0x4d, 0x80, 0xff, 0xfe, 0xff, name.len() as u8]);
        for u in name.encode_utf16() {
            out.extend_from_slice(&u.to_le_bytes());
        }
        out.extend_from_slice(&[0, 1, 0, 0, 0, 0, 0, 0xc0]);
        out.extend_from_slice(&number.to_le_bytes());
        out.extend_from_slice(&[0x55; 24]);
        for (transform, shape, face) in entities {
            // Some reference objects (with the face's record), then the
            // placement twice.
            out.extend_from_slice(&[0x77; 40]);
            if let Some((feature, stamp, place)) = face {
                out.extend_from_slice(&MARKER);
                out.extend_from_slice(&[0, 0, 0xfc, 0x80, 0, 0, 0xfe, 0x80, 0, 1]);
                for v in [feature, stamp, place] {
                    out.extend_from_slice(&v.to_le_bytes());
                }
                out.extend_from_slice(&[0x77; 8]);
            }
            out.extend_from_slice(&0x7bu32.to_le_bytes());
            let x = transform.unwrap_or([
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
            ]);
            for copy in 0..2 {
                if copy == 1 {
                    out.push(0);
                }
                let turned =
                    (0..3).any(|r| (0..3).any(|c| x[4 * r + c] != f64::from(u8::from(r == c))));
                out.extend_from_slice(&[1, 0, u8::from(turned)]);
                if turned {
                    for r in 0..3 {
                        for c in 0..3 {
                            out.extend_from_slice(&x[4 * r + c].to_le_bytes());
                        }
                    }
                }
                for v in &x[12..15] {
                    out.extend_from_slice(&v.to_le_bytes());
                }
                out.extend_from_slice(&1.0f64.to_le_bytes());
            }
            out.extend_from_slice(&[0; 9]);
            for v in [number, entity, 2, 7000] {
                out.extend_from_slice(&v.to_le_bytes());
            }
            entity += 1;
            // A circle as an axis (the files keep circles as XT pieces,
            // not written here), a line in its own layout.
            let (point, dir, radius) = match shape {
                Shape::Plane { point, normal } => (point, normal, None),
                Shape::Axis {
                    point,
                    direction,
                    radius,
                } => (point, direction, Some(*radius)),
                Shape::Circle {
                    centre,
                    normal,
                    radius,
                } => (centre, normal, Some(*radius)),
                Shape::Line { point, direction } => {
                    for v in [0.0, 0.01].iter().chain(point).chain(direction) {
                        out.extend_from_slice(&v.to_le_bytes());
                    }
                    out.extend_from_slice(&[0x77; 8]);
                    continue;
                }
                Shape::Point { point } => {
                    for v in point {
                        out.extend_from_slice(&v.to_le_bytes());
                    }
                    out.extend_from_slice(&[0xc5, 0x88, 0x06, 0x81, 0x88, 0x80, 0x02, 0x00]);
                    out.extend_from_slice(&[0x77; 8]);
                    continue;
                }
            };
            for v in [0.01, -0.01, 0.01, -0.01] {
                out.extend_from_slice(&f64::to_le_bytes(v));
            }
            for v in point.iter().chain(dir.iter()) {
                out.extend_from_slice(&v.to_le_bytes());
            }
            if let Some(r) = radius {
                out.extend_from_slice(&r.to_le_bytes());
            }
            out.push(1);
            for v in [
                1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0,
            ] {
                out.extend_from_slice(&f64::to_le_bytes(v));
            }
        }
    }
    out.extend_from_slice(&[0xff, 0xfe, 0xff, 0x00, 0xff, 0xfe, 0xff, 0x00]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: [f64; 16] = [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ];

    fn moved(t: [f64; 3]) -> [f64; 16] {
        let mut x = ID;
        x[12..15].copy_from_slice(&t);
        x
    }

    fn plane(point: [f64; 3], normal: [f64; 3]) -> Shape {
        Shape::Plane { point, normal }
    }

    fn axis(point: [f64; 3], direction: [f64; 3], radius: f64) -> Shape {
        Shape::Axis {
            point,
            direction,
            radius,
        }
    }

    #[test]
    fn mates_read_with_their_kinds_placements_and_geometry() {
        // Half a turn about x, 0.1 m along x.
        let turned = [
            1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.1, 0.0, 0.0, 1.0,
        ];
        let z = [0.0, 0.0, 1.0];
        let x = [1.0, 0.0, 0.0];
        let data = write(&[
            (
                "moMateConcentric",
                "Concentric1",
                vec![
                    (
                        Some(moved([0.0, 0.0, 0.05])),
                        axis([0.0, 0.0, 0.05], z, 0.005),
                        None,
                    ),
                    (Some(turned), axis([0.0; 3], [0.0, 0.0, -1.0], 0.005), None),
                ],
            ),
            (
                "moMateCoincident",
                "Coincident1",
                vec![
                    (
                        None,
                        plane([0.0, 0.0, 0.01], z),
                        Some((30, 1_718_509_253, 4)),
                    ),
                    (
                        Some(moved([0.0, 0.0, 0.05])),
                        plane([0.0, 0.0, 0.01], [0.0, 0.0, -1.0]),
                        None,
                    ),
                ],
            ),
            // Renamed, its class a tag: the kind comes from the other mate
            // of that tag with a default name.
            (
                "moMateConcentric",
                "Shaft",
                vec![
                    (Some(ID), plane([0.0; 3], x), None),
                    (Some(ID), plane([0.0; 3], x), None),
                ],
            ),
            (
                "moMateConcentric",
                "Concentric2",
                vec![
                    (Some(ID), axis([0.0; 3], x, 0.002), None),
                    (
                        Some(ID),
                        Shape::Line {
                            point: [0.0, 0.001, 0.0],
                            direction: x,
                        },
                        None,
                    ),
                ],
            ),
            (
                "moMateWidth",
                "Width1",
                vec![
                    (Some(ID), plane([0.0; 3], x), None),
                    (Some(ID), plane([0.01, 0.0, 0.0], [-1.0, 0.0, 0.0]), None),
                    (Some(ID), plane([0.002, 0.0, 0.0], x), None),
                    (Some(ID), plane([0.008, 0.0, 0.0], [-1.0, 0.0, 0.0]), None),
                ],
            ),
        ]);
        let mates = read(&data);
        assert_eq!(mates.len(), 5);
        assert_eq!(mates[0].name, "Concentric1");
        assert_eq!(mates[0].kind, MateKind::Concentric);
        assert_eq!(mates[1].kind, MateKind::Coincident);
        assert_eq!(mates[2].name, "Shaft");
        assert_eq!(mates[2].kind, MateKind::Concentric);
        assert_eq!(mates[3].kind, MateKind::Concentric);
        assert_eq!(mates[4].kind, MateKind::Width);
        assert_eq!(mates[4].entities.len(), 4);
        let e = &mates[0].entities;
        assert_eq!(e.len(), 2);
        assert_eq!(e[0].placement().unwrap().1, [0.0, 0.0, 0.05]);
        let (m, t) = e[1].placement().unwrap();
        assert_eq!(m, [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]]);
        assert_eq!(t, [0.1, 0.0, 0.0]);
        assert_eq!(e[0].shape, Some(axis([0.0, 0.0, 0.05], z, 0.005)));
        assert_eq!(
            mates[1].entities[1].shape,
            Some(plane([0.0, 0.0, 0.01], [0.0, 0.0, -1.0]))
        );
        assert!(!mates[1].entities[0].as_xt);
        // The face record names the cube's top face.
        let face = &mates[1].entities[0].faces;
        assert_eq!(face.len(), 1);
        assert!(face[0].names(&[74, 30, 1_718_509_253, 0, 4]));
        assert!(mates[1].entities[1].faces.is_empty());
        assert_eq!(
            mates[3].entities[1].shape,
            Some(Shape::Line {
                point: [0.0, 0.001, 0.0],
                direction: x
            })
        );
    }

    /// The oldest files' entities (version 5000, mitcad#2930) read as the
    /// newer ones: the same records with the version 5000.
    #[test]
    fn mates_of_version_5000_read() {
        let z = [0.0, 0.0, 1.0];
        let data = write(&[(
            "moMateCoincident",
            "Coincident1",
            vec![
                (
                    Some(moved([0.0, 0.0, 0.05])),
                    plane([0.0, 0.0, 0.01], z),
                    None,
                ),
                (Some(ID), plane([0.0, 0.0, 0.01], [0.0, 0.0, -1.0]), None),
            ],
        )]);
        let newer = 7000u32.to_le_bytes();
        let mut old = Vec::with_capacity(data.len());
        let mut i = 0;
        while i < data.len() {
            if data[i..].starts_with(&newer) {
                old.extend_from_slice(&5000u32.to_le_bytes());
                i += 4;
            } else {
                old.push(data[i]);
                i += 1;
            }
        }
        assert_ne!(old, data);
        let mates = read(&old);
        assert_eq!(mates.len(), 1);
        assert_eq!(mates[0].entities.len(), 2);
        assert_eq!(mates[0].entities[0].shape, Some(plane([0.0, 0.0, 0.01], z)));
        assert_eq!(
            mates[0].entities[1].shape,
            Some(plane([0.0, 0.0, 0.01], [0.0, 0.0, -1.0]))
        );
    }

    /// A side whose nine bytes before its numbers have the second set (the
    /// 5000 and 8000 files write 3, 4, 8, 0x33 or 0x3e there on some second
    /// sides, mitcad#2930) is read as a side all the same.
    #[test]
    fn a_side_with_its_second_zero_byte_set() {
        let z = [0.0, 0.0, 1.0];
        let mut data = write(&[(
            "moMateCoincident",
            "Coincident1",
            vec![
                (
                    Some(moved([0.0, 0.0, 0.05])),
                    plane([0.0, 0.0, 0.01], z),
                    None,
                ),
                (Some(ID), plane([0.0, 0.0, 0.01], [0.0, 0.0, -1.0]), None),
            ],
        )]);
        let mut anchor = vec![0u8; 9];
        for v in [20u32, 1, 2, 7000] {
            anchor.extend_from_slice(&v.to_le_bytes());
        }
        let at = data
            .windows(anchor.len())
            .position(|w| w == anchor.as_slice())
            .expect("the second side's anchor");
        data[at + 1] = 0x04;
        let mates = read(&data);
        assert_eq!(mates.len(), 1);
        assert_eq!(mates[0].entities.len(), 2);
        assert_eq!(
            mates[0].entities[1].shape,
            Some(plane([0.0, 0.0, 0.01], [0.0, 0.0, -1.0]))
        );
    }

    fn anchor(at: usize, mate: u32, placed: bool, component: Option<&str>, x: f64) -> Anchor {
        Anchor {
            at,
            mate,
            entity: MateEntity {
                transform: placed.then_some([
                    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
                ]),
                component: component.map(str::to_owned),
                shape: Some(Shape::Plane {
                    point: [x, 0.0, 0.0],
                    normal: [1.0, 0.0, 0.0],
                }),
                as_xt: false,
                faces: Vec::new(),
                numbered: mate != UNSET,
                on_default_plane: false,
            },
        }
    }

    /// A 14000 file's mate whose sides carry numbers of their own: one
    /// with its component's placement, one with neither a placement nor a
    /// name (the assembly's own plane); both are its sides (mitcad#2930).
    #[test]
    fn a_placed_side_beside_the_assemblys_own() {
        let anchors = [
            anchor(10, 12, true, Some("Frame-1@Bed"), 0.1),
            anchor(20, 13, false, None, 0.0),
        ];
        let span: Vec<&Anchor> = anchors.iter().collect();
        let chosen = sides(40, &anchors, span.clone(), false);
        assert_eq!(chosen.iter().map(|a| a.mate).collect::<Vec<_>>(), [12, 13]);
        // Not with a look-alike's number, nor where the mate names a
        // default plane.
        let far = [
            anchors[0].clone(),
            anchor(20, 0x6500_0000, false, None, 0.0),
        ];
        assert_eq!(sides(40, &far, far.iter().collect(), false).len(), 1);
        assert_eq!(sides(40, &anchors, span, true).len(), 1);
    }

    /// Four records without a number or a placement: two naming their
    /// components, two repeating their planes (a face's record): the two
    /// named ones; a record elsewhere keeps all four (mitcad#2930).
    #[test]
    fn records_that_repeat_their_components_planes() {
        let anchors = [
            anchor(10, UNSET, false, Some("Gudgeon-2@Cabin"), 0.974),
            anchor(
                20,
                UNSET,
                false,
                Some("Deck-2@Cabin/Gudgeon-1@Deck"),
                0.9895,
            ),
            anchor(30, UNSET, false, None, 0.974),
            anchor(40, UNSET, false, None, 0.9895),
        ];
        let chosen = sides(7, &anchors, anchors.iter().collect(), false);
        assert_eq!(chosen.iter().map(|a| a.at).collect::<Vec<_>>(), [10, 20]);
        let mut apart = anchors.clone();
        apart[3] = anchor(40, UNSET, false, None, 0.5);
        let chosen = sides(7, &apart, apart.iter().collect(), false);
        assert_eq!(chosen.len(), 4);
    }

    /// The oldest templates' third default plane, Side, is the plane
    /// across x as Right is (mitcad#2930).
    #[test]
    fn the_side_plane_of_the_oldest_templates() {
        let mut span = vec![0u8; 4];
        span.extend(name_bytes("Side@Wing-1@Assembly"));
        span.extend([0u8; 4]);
        assert_eq!(
            super::default_planes(&span),
            vec![([1.0, 0.0, 0.0], "Wing-1@Assembly".to_owned())]
        );
    }

    fn name_bytes(name: &str) -> Vec<u8> {
        let mut d = vec![0xff, 0xfe, 0xff, name.len() as u8];
        for u in name.encode_utf16() {
            d.extend_from_slice(&u.to_le_bytes());
        }
        d
    }

    #[test]
    fn a_point_side_and_a_default_plane_of_a_component() {
        let z = [0.0, 0.0, 1.0];
        let mut data = write(&[
            (
                "moMateCoincident",
                "Coincident1",
                vec![
                    (Some(ID), plane([0.0, 0.0, 0.01], z), None),
                    (
                        Some(moved([0.0, 0.0, 0.01])),
                        Shape::Point {
                            point: [0.002, 0.003, 0.01],
                        },
                        None,
                    ),
                ],
            ),
            (
                "moMateCoincident",
                "Coincident2",
                vec![(
                    Some(moved([0.0, 0.0, 0.01])),
                    plane([0.0, 0.0, 0.01], z),
                    None,
                )],
            ),
        ]);
        // The second mate's one side is its component's front plane (so
        // named); its other side, kept by no record, the assembly's.
        let name = "Front Plane@Block-1@Top";
        data.extend_from_slice(&[0xff, 0xfe, 0xff, name.len() as u8]);
        for u in name.encode_utf16() {
            data.extend_from_slice(&u.to_le_bytes());
        }
        let mates = read(&data);
        assert_eq!(
            mates[0].entities[1].shape,
            Some(Shape::Point {
                point: [0.002, 0.003, 0.01]
            })
        );
        let e = &mates[1].entities;
        assert_eq!(e.len(), 1);
        assert!(e[0].on_default_plane);
        assert!(!mates[0].entities[0].on_default_plane);
        assert_eq!(
            default_planes(&name_bytes("Top@Block-1@Top")),
            vec![([0.0, 1.0, 0.0], "Block-1@Top".to_owned())]
        );
    }

    #[test]
    fn a_record_without_a_placement() {
        // −12345 three times, the kind word, the version, then an axis.
        let mut d = vec![0x55; 8];
        for _ in 0..3 {
            d.extend_from_slice(&UNSET.to_le_bytes());
        }
        d.extend_from_slice(&2u32.to_le_bytes());
        d.extend_from_slice(&13000u32.to_le_bytes());
        for v in [-1.0, 1.0, 1.0, -1.0, 0.01, 0.02, 0.03, 0.0, 0.0, 1.0, 0.005] {
            d.extend_from_slice(&f64::to_le_bytes(v));
        }
        d.extend_from_slice(&[0; 16]);
        let a = anchors(&d);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].mate, UNSET);
        assert!(!a[0].entity.numbered && a[0].entity.transform.is_none());
        assert_eq!(
            a[0].entity.shape,
            Some(Shape::Axis {
                point: [0.01, 0.02, 0.03],
                direction: [0.0, 0.0, 1.0],
                radius: 0.005
            })
        );
    }

    #[test]
    fn a_cone_side() {
        let mut d = vec![0x55; 8];
        for _ in 0..3 {
            d.extend_from_slice(&UNSET.to_le_bytes());
        }
        d.extend_from_slice(&2u32.to_le_bytes());
        d.extend_from_slice(&13000u32.to_le_bytes());
        // Extent, point, direction, half-angle, radius (whose first byte
        // is 0, as a cylinder's flag after its radius would be).
        for v in [-1.0, 1.0, 1.0, -1.0, 0.01, 0.02, 0.03, 0.0, 0.0, 1.0] {
            d.extend_from_slice(&f64::to_le_bytes(v));
        }
        d.extend_from_slice(&std::f64::consts::FRAC_PI_4.to_le_bytes());
        d.extend_from_slice(&0.015_625f64.to_le_bytes());
        d.extend_from_slice(&[1, 0, 0, 0]);
        d.extend_from_slice(&[0x55; 16]);
        let a = anchors(&d);
        assert_eq!(
            a[0].entity.shape,
            Some(Shape::Axis {
                point: [0.01, 0.02, 0.03],
                direction: [0.0, 0.0, 1.0],
                radius: 0.015_625
            })
        );
    }
}
