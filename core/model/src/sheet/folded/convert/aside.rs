// SPDX-License-Identifier: MIT
//! What Convert to Sheet Metal sets aside on a body that is a sheet with
//! more on it (mitcad#4088): hardware pressed into the sheet (nuts, studs,
//! standoffs fused into the body), formed features (embossed bosses,
//! formed countersinks, dimples) and countersunk holes through it.
//!
//! The body's faces are sorted by what they are to the sheet: the panels'
//! front faces, their back faces (planes a thickness behind them, facing
//! the other way), the bends' cylinders, and the faces along a panel's
//! edges and holes (square to it, or leaning a few degrees, lying between
//! its two faces). The other faces, joined along their edges, make up
//! pieces of their own, each meeting a panel along loops of its front or
//! back face:
//!
//! - a piece that reaches out of the panel's thickness is an item set
//!   aside: the sheet keeps the hole the item leaves through it, the
//!   smaller of its loops on the panel's two faces (a nut's bore where its
//!   head sits on the other side, an embossed boss's rim), and the Flat
//!   Pattern with it. Hardware fused into the sheet whose shank fills only
//!   part of its mounting hole leaves the hole's wall between the shank's
//!   end and the sheet's face, and a shank ending flush may leave its seam
//!   on that face (mitcad#4189): those faces belong to the item, so its
//!   loop there is the mounting hole, larger than the bore. Where the hole
//!   kept is the item's bore, running on through the whole item, the body
//!   holds no trace of the mounting hole: a warning says so;
//! - a piece of cones about one axis square to the panel, inside its
//!   thickness, is a countersink: the hole is developed round at the
//!   cone's smallest or largest diameter within the sheet, as the
//!   conversion's Countersinks option chooses.
//!
//! The sheet then differs from the body where those pieces are; the
//! conversion checks that it differs nowhere else ([`explained`]): the
//! material one has and the other lacks, worked out where they differ, must
//! lie in the boxes of the items, the countersinks and the rips
//! ([`super::contacts`]).

use super::*;
use crate::features::sheet_convert::SheetCountersinks;
use crate::kernel::BoundingBox;
use mitcad_vec3::add;
use std::collections::{BTreeMap, BTreeSet};

/// Points within this (mm) of a panel's face lie on it.
const SLAB: f64 = 1e-3;
/// Directions within this (the sine of the angle between them) agree.
const ALONG: f64 = 1e-6;
/// The material the body and the sheet differ by is worked out where their
/// faces are more than this apart (mm, the import's geometric tolerance,
/// mitcad#224): faces both have, within it, are not intersected.
const COMMON: f64 = 0.01;

/// A box (mm) where the sheet may differ from the body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Zone {
    pub(super) min: V3,
    pub(super) max: V3,
}

impl Zone {
    /// The box of `points` grown by `margin` each way; none without points.
    pub(super) fn around(points: &[V3], margin: f64) -> Option<Zone> {
        let first = points.first()?;
        let zone = points.iter().fold(
            Zone {
                min: *first,
                max: *first,
            },
            |z, p| z.join(Zone { min: *p, max: *p }),
        );
        Some(zone.grown(margin))
    }

    fn grown(self, margin: f64) -> Zone {
        Zone {
            min: std::array::from_fn(|i| self.min[i] - margin),
            max: std::array::from_fn(|i| self.max[i] + margin),
        }
    }

    fn join(self, other: Zone) -> Zone {
        Zone {
            min: std::array::from_fn(|i| self.min[i].min(other.min[i])),
            max: std::array::from_fn(|i| self.max[i].max(other.max[i])),
        }
    }

    fn holds(&self, b: &BoundingBox) -> bool {
        (0..3).all(|i| b.min[i] >= self.min[i] - SLAB && b.max[i] <= self.max[i] + SLAB)
    }

    fn overlaps(&self, other: &Zone) -> bool {
        (0..3).all(|i| other.min[i] <= self.max[i] && other.max[i] >= self.min[i])
    }

    fn meets(&self, b: &BoundingBox) -> bool {
        (0..3).all(|i| b.min[i] <= self.max[i] + SLAB && b.max[i] >= self.min[i] - SLAB)
    }

    /// The box's middle: where its warning points.
    pub(super) fn middle(&self) -> V3 {
        std::array::from_fn(|i| (self.min[i] + self.max[i]) / 2.0)
    }
}

/// What the conversion sets aside on the panels `panels` (mitcad#4088).
#[derive(Default)]
pub(super) struct Aside {
    /// Each panel's front face's curves as the sheet takes them: its holes
    /// where items sit and countersinks are, as developed; none where the
    /// face's own curves stay.
    pub(super) curves: Vec<Option<Vec<Curve3>>>,
    /// Where the sheet may differ from the body.
    pub(super) zones: Vec<Zone>,
    /// Where each item set aside is (its box's middle).
    pub(super) items: Vec<V3>,
    /// Where each countersunk hole developed at one diameter is.
    pub(super) countersinks: Vec<V3>,
    /// Where each item set aside is whose hole kept is its own bore, the
    /// body holding no trace of the hole it is mounted in (mitcad#4189).
    pub(super) bores: Vec<V3>,
    /// The body's faces set aside: no edge of the sheet.
    pub(super) faces: BTreeSet<String>,
}

impl Aside {
    pub(super) fn is_empty(&self) -> bool {
        self.items.is_empty() && self.countersinks.is_empty()
    }

    /// The warnings (in words; the places on hover) of what was set aside.
    pub(super) fn warn<K: Kernel>(&self, ctx: &mut EvalContext<'_, K>, mode: SheetCountersinks) {
        if !self.items.is_empty() {
            let n = self.items.len();
            let message = if n == 1 {
                "an item on the sheet is set aside as a forming operation: hardware pressed into \
                 it, or a feature formed into it; the sheet and the Flat Pattern keep the hole it \
                 leaves through the sheet"
                    .to_string()
            } else {
                format!(
                    "{n} items on the sheet are set aside as forming operations: hardware pressed \
                     into it, or features formed into it; the sheet and the Flat Pattern keep the \
                     hole each leaves through the sheet"
                )
            };
            ctx.warn_at(
                message,
                self.items.iter().map(|p| NoticePlace::point(*p)).collect(),
            );
        }
        if !self.bores.is_empty() {
            let n = self.bores.len();
            let message = if n == 1 {
                "an item set aside is fused into the sheet with no trace of the hole it is \
                 mounted in: the sheet and the Flat Pattern keep its bore, which may be smaller; \
                 cut the mounting hole there with a Hole of its diameter"
                    .to_string()
            } else {
                format!(
                    "{n} items set aside are fused into the sheet with no trace of the holes they \
                     are mounted in: the sheet and the Flat Pattern keep their bores, which may be \
                     smaller; cut each mounting hole there with a Hole of its diameter"
                )
            };
            ctx.warn_at(
                message,
                self.bores.iter().map(|p| NoticePlace::point(*p)).collect(),
            );
        }
        if !self.countersinks.is_empty() {
            let n = self.countersinks.len();
            let message = match (n == 1, mode) {
                (true, SheetCountersinks::Smallest) => {
                    "a countersunk hole is developed as a round hole at its smallest diameter \
                     within the sheet: a sheet's holes are cut square to it"
                        .to_string()
                }
                (true, SheetCountersinks::Largest) => {
                    "a countersunk hole is developed as a round hole at its largest diameter \
                     within the sheet: a sheet's holes are cut square to it"
                        .to_string()
                }
                (false, SheetCountersinks::Smallest) => format!(
                    "{n} countersunk holes are developed as round holes at their smallest \
                     diameter within the sheet: a sheet's holes are cut square to it"
                ),
                (false, SheetCountersinks::Largest) => format!(
                    "{n} countersunk holes are developed as round holes at their largest diameter \
                     within the sheet: a sheet's holes are cut square to it"
                ),
            };
            ctx.warn_at(
                message,
                self.countersinks
                    .iter()
                    .map(|p| NoticePlace::point(*p))
                    .collect(),
            );
        }
    }
}

/// What a face of the body is to the sheet.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Role {
    /// A panel's front face (the panel's index).
    Front(usize),
    /// A plane a thickness behind a panel's front, facing the other way.
    Back(usize),
    /// A bend's cylinder, or a face beside one (its ends).
    Bend,
    Other,
}

/// An edge of the body: its two faces (indices of [`Kernel::faces`]), its
/// name, points along it, its length and, for a circle, its centre and
/// radius.
struct Seen {
    faces: [usize; 2],
    name: EdgeName,
    points: Vec<V3>,
    length: f64,
    circle: Option<(V3, f64)>,
}

/// An item set aside: the panel it sits on, its faces (indices of
/// [`Kernel::faces`]), its loops on the panels' faces and its box.
struct Item {
    panel: usize,
    faces: Vec<usize>,
    loops: Vec<Loop>,
    zone: Zone,
}

/// An edge where an item meets a panel's face: the panel, whether on its
/// front, the edge, its length, its centre and radius where it is a
/// circle, and the item's face along it (an index of [`Kernel::faces`]).
struct Loop {
    panel: usize,
    front: bool,
    name: EdgeName,
    length: f64,
    circle: Option<(V3, f64)>,
    face: usize,
}

/// Points along an edge's curve: its ends and middle, a circle's points
/// all along it.
fn samples(curve: &CurveGeometry) -> (Vec<V3>, Option<(V3, f64)>) {
    match curve {
        CurveGeometry::Line { start, end } => (
            vec![
                *start,
                *end,
                std::array::from_fn(|i| (start[i] + end[i]) / 2.0),
            ],
            None,
        ),
        CurveGeometry::Circle {
            center,
            normal,
            radius,
            start,
            end,
        } => {
            let (Ok(n), Ok(u)) = (unit(*normal), unit(sub(*start, *center))) else {
                return (vec![*start, *end], None);
            };
            let v = cross(n, u);
            let e = sub(*end, *center);
            let mut sweep = dot(e, v).atan2(dot(e, u));
            if sweep <= 1e-9 {
                sweep += std::f64::consts::TAU;
            }
            let points = (0..=16)
                .map(|k| {
                    let a = sweep * k as f64 / 16.0;
                    add(
                        *center,
                        add(scale(u, radius * a.cos()), scale(v, radius * a.sin())),
                    )
                })
                .collect();
            (points, Some((*center, *radius)))
        }
        CurveGeometry::Other { start, end, .. } => (vec![*start, *end], None),
    }
}

/// The distance of `p` from the axis through `origin` along unit `axis`.
fn off_axis(p: V3, origin: V3, axis: V3) -> f64 {
    let d = sub(p, origin);
    norm(sub(d, scale(axis, dot(d, axis))))
}

/// Where `p` lies across the panel: 0 on its front, `-thickness` on its
/// back.
fn depth(panel: &Face, p: V3) -> f64 {
    dot(sub(p, panel.origin), panel.normal)
}

/// Points of a curve of a face's outline: its ends and middle, for a
/// matching of two descriptions of one edge (either way round).
fn curve_points(c: &Curve3) -> Option<[V3; 3]> {
    match c {
        Curve3::Line { start, end } => Some([
            *start,
            std::array::from_fn(|i| (start[i] + end[i]) / 2.0),
            *end,
        ]),
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            start,
            end,
            ..
        } => {
            let y = cross(*normal, *x_axis);
            let at = |t: f64| {
                add(
                    *center,
                    add(scale(*x_axis, major * t.cos()), scale(y, minor * t.sin())),
                )
            };
            Some([at(*start), at((start + end) / 2.0), at(*end)])
        }
        Curve3::BSpline { poles, .. } => {
            let (first, last) = (poles.first()?, poles.last()?);
            Some([*first, poles[poles.len() / 2], *last])
        }
        _ => None,
    }
}

/// Whether two descriptions are the same edge's curve.
fn same_curve(a: &Curve3, b: &Curve3) -> bool {
    let near = |p: V3, q: V3| norm(sub(p, q)) <= 1e-6;
    if let (
        Curve3::Conic {
            center: c1,
            major: a1,
            minor: b1,
            closed: true,
            ..
        },
        Curve3::Conic {
            center: c2,
            major: a2,
            minor: b2,
            closed: true,
            ..
        },
    ) = (a, b)
    {
        return near(*c1, *c2) && (a1 - a2).abs() <= 1e-6 && (b1 - b2).abs() <= 1e-6;
    }
    let (Some(p), Some(q)) = (curve_points(a), curve_points(b)) else {
        return false;
    };
    near(p[1], q[1])
        && ((near(p[0], q[0]) && near(p[2], q[2])) || (near(p[0], q[2]) && near(p[2], q[0])))
}

/// Whether a face of `surface` beside `panel` is square to it as an edge
/// or a hole of a sheet is (or leans at most [`super::formed::LEAN_DEGREES`],
/// which the formed conversion cuts square, mitcad#3886).
fn square(surface: Option<&SurfaceGeometry>, panel: &Face) -> bool {
    let limit = super::formed::LEAN_DEGREES.to_radians().sin();
    match surface {
        Some(SurfaceGeometry::Plane { normal, .. }) => {
            unit(*normal).is_ok_and(|n| dot(n, panel.normal).abs() <= limit)
        }
        Some(SurfaceGeometry::Cylinder { axis, .. }) => {
            unit(*axis).is_ok_and(|a| norm(cross(a, panel.normal)) <= limit)
        }
        // An edge along a spline of the outline.
        Some(SurfaceGeometry::Other { .. }) => true,
        _ => false,
    }
}

/// The face's role (the face's names `names`, its surface).
fn role(
    names: &[String],
    surface: Option<&SurfaceGeometry>,
    panels: &[Face],
    bends: &[(FaceName, V3, V3)],
    thickness: f64,
) -> Role {
    if let Some(k) = panels
        .iter()
        .position(|p| p.names().any(|name| names.contains(&name.to_string())))
    {
        return Role::Front(k);
    }
    if bends
        .iter()
        .any(|(name, _, _)| names.contains(&name.to_string()))
    {
        return Role::Bend;
    }
    match surface {
        Some(SurfaceGeometry::Plane { origin, normal }) => {
            if let Ok(n) = unit(*normal) {
                for (k, p) in panels.iter().enumerate() {
                    if dot(n, p.normal) < -1.0 + ALONG
                        && (depth(p, *origin) + thickness).abs() <= SLAB
                    {
                        return Role::Back(k);
                    }
                }
            }
        }
        Some(SurfaceGeometry::Cylinder { origin, axis, .. }) => {
            if let Ok(a) = unit(*axis)
                && bends.iter().any(|(_, point, along)| {
                    norm(cross(a, *along)) <= ALONG && off_axis(*origin, *point, *along) <= SLAB
                })
            {
                return Role::Bend;
            }
        }
        _ => {}
    }
    Role::Other
}

/// The items set aside and the countersinks developed on the panels
/// `panels` (the picked face first) of a sheet `thickness` thick, its bends
/// `bends` (each its front cylinder's face, a point of its axis and the
/// unit axis), the countersinks at the diameter `mode` gives. Nothing where
/// the kernel cannot tell the faces.
pub(super) fn analyse<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    shape: &K::Shape,
    panels: &[Face],
    bends: &[(FaceName, V3, V3)],
    thickness: f64,
    mode: SheetCountersinks,
) -> Result<Aside, String> {
    let mut aside = Aside {
        curves: vec![None; panels.len()],
        ..Aside::default()
    };
    let (Ok(infos), Ok(surfaces)) = (ctx.kernel.faces(shape), ctx.kernel.face_geometries(shape))
    else {
        return Ok(aside);
    };
    let mut index: BTreeMap<String, usize> = BTreeMap::new();
    for (i, info) in infos.iter().enumerate() {
        for name in &info.names {
            index.insert(name.clone(), i);
        }
    }
    let surface: Vec<Option<&SurfaceGeometry>> = infos
        .iter()
        .map(|info| {
            surfaces
                .iter()
                .find(|(names, _)| *names == info.names)
                .map(|(_, s)| s)
        })
        .collect();
    let roles: Vec<Role> = infos
        .iter()
        .zip(&surface)
        .map(|(info, s)| role(&info.names, *s, panels, bends, thickness))
        .collect();
    let Ok(all) = ctx.kernel.edges(shape) else {
        return Ok(aside);
    };
    let mut edges: Vec<Seen> = Vec::new();
    for info in all {
        let Some(name) = info.name else { continue };
        let Ok(TopoName::Edge(edge)) = name.parse::<TopoName>() else {
            continue;
        };
        let [a, b] = edge.faces();
        let (Some(&ia), Some(&ib)) = (index.get(&a.to_string()), index.get(&b.to_string())) else {
            continue;
        };
        let Ok(curve) = ctx.kernel.edge_geometry(shape, &edge) else {
            continue;
        };
        let (points, circle) = samples(&curve);
        edges.push(Seen {
            faces: [ia, ib],
            name: edge,
            points,
            length: info.length,
            circle,
        });
    }
    // The points along each face's edges.
    let mut outline: Vec<Vec<V3>> = vec![Vec::new(); infos.len()];
    for e in &edges {
        for &f in &e.faces {
            outline[f].extend_from_slice(&e.points);
        }
    }
    // The faces along the panels' edges and holes, and the bends' ends:
    // beside a bend, or square to each panel they border and within the
    // thickness of one of those panels everywhere (the rim of a tray whose
    // walls meet at closed corners borders them all).
    let mut beside_bend = vec![false; infos.len()];
    let mut bordered: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); infos.len()];
    for e in &edges {
        for (x, y) in [(e.faces[0], e.faces[1]), (e.faces[1], e.faces[0])] {
            match roles[y] {
                Role::Bend => beside_bend[x] = true,
                Role::Front(k) | Role::Back(k) => {
                    bordered[x].insert(k);
                }
                Role::Other => {}
            }
        }
    }
    let within = |k: usize, p: &V3| {
        let d = depth(&panels[k], *p);
        d <= SLAB && d >= -thickness - SLAB
    };
    let edge_face: Vec<bool> = (0..infos.len())
        .map(|x| {
            roles[x] == Role::Other
                && (beside_bend[x]
                    || (!bordered[x].is_empty()
                        && bordered[x].iter().all(|k| square(surface[x], &panels[*k]))
                        && outline[x]
                            .iter()
                            .all(|p| bordered[x].iter().any(|k| within(*k, p)))))
        })
        .collect();
    let foreign: Vec<bool> = (0..infos.len())
        .map(|f| roles[f] == Role::Other && !edge_face[f])
        .collect();
    // The foreign faces joined along their edges.
    let mut group: Vec<usize> = (0..infos.len()).collect();
    fn root(group: &mut [usize], mut f: usize) -> usize {
        while group[f] != f {
            group[f] = group[group[f]];
            f = group[f];
        }
        f
    }
    for e in &edges {
        let [a, b] = e.faces;
        if foreign[a] && foreign[b] {
            let (ra, rb) = (root(&mut group, a), root(&mut group, b));
            group[ra.max(rb)] = ra.min(rb);
        }
    }
    let mut pieces: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for f in (0..infos.len()).filter(|f| foreign[*f]) {
        let r = root(&mut group, f);
        pieces.entry(r).or_default().push(f);
    }
    let boxes = ctx
        .kernel
        .face_bounding_boxes(shape, &(0..infos.len()).collect::<Vec<_>>())
        .unwrap_or_default();
    // The items found, before the pieces of one item are put together.
    let mut found: Vec<Item> = Vec::new();
    for faces in pieces.values() {
        let mine = |f: usize| faces.contains(&f);
        // The loops where the piece meets the panels: (panel, on its front,
        // the edge).
        let mut loops: Vec<(usize, bool, &Seen)> = Vec::new();
        for e in &edges {
            for (x, y) in [(e.faces[0], e.faces[1]), (e.faces[1], e.faces[0])] {
                if !mine(x) {
                    continue;
                }
                match roles[y] {
                    Role::Front(k) => loops.push((k, true, e)),
                    Role::Back(k) => loops.push((k, false, e)),
                    _ => {}
                }
            }
        }
        let Some(&(k, _, _)) = loops.first() else {
            continue;
        };
        let panel = &panels[k];
        let points: Vec<V3> = faces
            .iter()
            .flat_map(|f| outline[*f].iter().copied())
            .collect();
        let protrudes = points.iter().any(|p| {
            let d = depth(panel, *p);
            d > SLAB || d < -thickness - SLAB
        });
        let curves = aside.curves[k].get_or_insert_with(|| panel.curves.clone());
        if !protrudes {
            // A countersink: cones about one axis square to the panel.
            let mut axis: Option<(V3, V3)> = None;
            let mut cones = true;
            for f in faces {
                match surface[*f] {
                    Some(SurfaceGeometry::Cone {
                        origin, axis: a, ..
                    }) if unit(*a).is_ok_and(|a| norm(cross(a, panel.normal)) <= ALONG) => {
                        let a = unit(*a)?;
                        match axis {
                            Some((o, b)) if off_axis(*origin, o, b) > SLAB => cones = false,
                            Some(_) => {}
                            None => axis = Some((*origin, a)),
                        }
                    }
                    _ => cones = false,
                }
            }
            let Some((origin, along)) = axis.filter(|_| cones) else {
                continue;
            };
            let radii: Vec<f64> = edges
                .iter()
                .filter(|e| e.faces.iter().any(|f| mine(*f)))
                .filter_map(|e| e.circle)
                .filter(|(c, _)| off_axis(*c, origin, along) <= SLAB)
                .map(|(_, r)| r)
                .collect();
            let (Some(least), Some(most)) = (
                radii.iter().copied().reduce(f64::min),
                radii.iter().copied().reduce(f64::max),
            ) else {
                continue;
            };
            let radius = match mode {
                SheetCountersinks::Smallest => least,
                SheetCountersinks::Largest => most,
            };
            // The hole's circle on the front, at that radius.
            let mut changed = false;
            for c in curves.iter_mut() {
                if let Curve3::Conic {
                    center,
                    normal,
                    major,
                    minor,
                    ..
                } = c
                    && (*major - *minor).abs() <= 1e-9
                    && off_axis(*center, origin, along) <= SLAB
                    && unit(*normal).is_ok_and(|n| norm(cross(n, panel.normal)) <= ALONG)
                    && depth(panel, *center).abs() <= SLAB
                {
                    *major = radius;
                    *minor = radius;
                    changed = true;
                }
            }
            if !changed {
                continue;
            }
            if let Some(zone) = Zone::around(&points, thickness + SLAB) {
                aside.countersinks.push(zone.middle());
                aside.zones.push(zone);
            }
        } else {
            // The faces of a mounting hole the item fills only in part
            // (mitcad#4189): a face along the panel's holes, or one in the
            // plane of its back, that borders the item and otherwise only
            // the panel's faces (a back face only the back): the wall of
            // the hole between a shank's end and the sheet's face, the end
            // of a shank flush with the back where its seam stays. The item
            // then meets the panel along the mounting hole.
            let mut taken: Vec<usize> = faces.clone();
            loop {
                let more: Vec<usize> = (0..infos.len())
                    .filter(|x| !taken.contains(x))
                    .filter(|&x| {
                        let back = roles[x] == Role::Back(k);
                        if !back && !(roles[x] == Role::Other && edge_face[x]) {
                            return false;
                        }
                        let mut touches = false;
                        for e in &edges {
                            let other = match e.faces {
                                [a, b] if a == x => b,
                                [a, b] if b == x => a,
                                _ => continue,
                            };
                            if other == x {
                                continue;
                            }
                            if taken.contains(&other) {
                                touches = true;
                            } else if roles[other] != Role::Back(k)
                                && (back || roles[other] != Role::Front(k))
                            {
                                return false;
                            }
                        }
                        touches
                    })
                    .collect();
                if more.is_empty() {
                    break;
                }
                taken.extend(more);
            }
            let mine = |f: usize| taken.contains(&f);
            let mut loops: Vec<Loop> = Vec::new();
            for e in &edges {
                for (x, y) in [(e.faces[0], e.faces[1]), (e.faces[1], e.faces[0])] {
                    if !mine(x) {
                        continue;
                    }
                    let (panel, front) = match roles[y] {
                        Role::Front(p) => (p, true),
                        Role::Back(p) if !mine(y) => (p, false),
                        _ => continue,
                    };
                    loops.push(Loop {
                        panel,
                        front,
                        name: e.name.clone(),
                        length: e.length,
                        circle: e.circle,
                        face: x,
                    });
                }
            }
            let points: Vec<V3> = taken
                .iter()
                .flat_map(|f| outline[*f].iter().copied())
                .collect();
            // An item sits on the panels' faces, inside their outlines: it
            // meets no edge of the sheet and no bend (a wall joined on
            // without a bend is none).
            let on_faces = edges.iter().all(|e| {
                let [a, b] = e.faces;
                match (mine(a), mine(b)) {
                    (true, false) => matches!(roles[b], Role::Front(_) | Role::Back(_)),
                    (false, true) => matches!(roles[a], Role::Front(_) | Role::Back(_)),
                    _ => true,
                }
            });
            if !on_faces {
                continue;
            }
            // ... and inside the outline the panel keeps of its own: the
            // edges of its faces that do not border the piece. A body
            // thicker than its rules is no panel with an item on it.
            let own: Vec<V3> = edges
                .iter()
                .filter(|e| {
                    let [a, b] = e.faces;
                    let on_panel = |f: usize| {
                        !mine(f) && matches!(roles[f], Role::Front(p) | Role::Back(p) if p == k)
                    };
                    (on_panel(a) && !mine(b)) || (on_panel(b) && !mine(a))
                })
                .flat_map(|e| e.points.iter().copied())
                .collect();
            let Some(outline) = Zone::around(&own, SLAB) else {
                continue;
            };
            let inside = edges
                .iter()
                .filter(|e| loops.iter().any(|l| l.name == e.name))
                .all(|e| {
                    e.points
                        .iter()
                        .all(|p| (0..3).all(|i| p[i] >= outline.min[i] && p[i] <= outline.max[i]))
                });
            if !inside {
                continue;
            }
            let mut zone = Zone::around(&points, thickness + SLAB);
            for f in &taken {
                if let Some(Some(b)) = boxes.get(*f) {
                    let held = Zone {
                        min: b.min,
                        max: b.max,
                    }
                    .grown(thickness + SLAB);
                    zone = Some(zone.map_or(held, |z| z.join(held)));
                }
            }
            let Some(zone) = zone else { continue };
            found.push(Item {
                panel: k,
                faces: taken,
                loops,
                zone,
            });
            continue;
        }
        for f in faces {
            aside.faces.extend(infos[*f].names.iter().cloned());
        }
    }
    // The pieces of one item on a panel's two faces (an embossed boss's
    // recess in its front and its bump on its back) put together: those
    // whose boxes meet.
    let mut items: Vec<Item> = Vec::new();
    for item in found {
        let mut item = item;
        while let Some(i) = items
            .iter()
            .position(|o| o.panel == item.panel && o.zone.overlaps(&item.zone))
        {
            let other = items.swap_remove(i);
            item.faces.extend(other.faces);
            item.loops.extend(other.loops);
            item.zone = item.zone.join(other.zone);
        }
        items.push(item);
    }
    for item in items {
        let k = item.panel;
        let curves = aside.curves[k].get_or_insert_with(|| panels[k].curves.clone());
        // The sheet keeps the smaller of the item's loops on the panel's
        // two faces: the hole it leaves through the sheet.
        let perimeter = |front: bool| -> f64 {
            item.loops
                .iter()
                .filter(|l| l.panel == k && l.front == front)
                .map(|l| l.length)
                .sum()
        };
        let (front, back) = (perimeter(true), perimeter(false));
        let kept_back = front > 0.0 && back > 0.0 && back < front - SLAB;
        if kept_back {
            for l in item.loops.iter().filter(|l| l.panel == k && l.front) {
                let theirs = ctx
                    .kernel
                    .curves_of(shape, &TopoName::Edge(l.name.clone()))
                    .map_err(kernel_error)?;
                curves.retain(|c| !theirs.iter().any(|t| same_curve(c, t)));
            }
            for l in item.loops.iter().filter(|l| l.panel == k && !l.front) {
                curves.extend(
                    ctx.kernel
                        .curves_of(shape, &TopoName::Edge(l.name.clone()))
                        .map_err(kernel_error)?,
                );
            }
        }
        if item
            .loops
            .iter()
            .filter(|l| l.panel == k && l.front != kept_back)
            .any(|l| {
                bore(
                    ctx,
                    shape,
                    (&panels[k], thickness),
                    &item.faces,
                    &outline,
                    l,
                )
            })
        {
            aside.bores.push(item.zone.middle());
        }
        aside.items.push(item.zone.middle());
        aside.zones.push(item.zone);
        for f in &item.faces {
            aside.faces.extend(infos[*f].names.iter().cloned());
        }
    }
    // Panels whose curves stayed as they were.
    for (k, curves) in aside.curves.iter_mut().enumerate() {
        if curves.as_ref() == Some(&panels[k].curves) {
            *curves = None;
        }
    }
    Ok(aside)
}

/// Whether the hole an item set aside leaves through the sheet along the
/// loop `l` (a circle on the panel's face) is the item's own bore, the body
/// holding no trace of the hole the item is mounted in (mitcad#4189): the
/// item's face along it runs on past the panel's other face, and the
/// hole's axis is clear of the body across the whole item (a nut's bore;
/// an embossed boss's recess has a bottom). `faces` are the item's faces,
/// `outline` the points along each face's edges. No bore where the kernel
/// cannot tell.
fn bore<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    shape: &K::Shape,
    (panel, thickness): (&Face, f64),
    faces: &[usize],
    outline: &[Vec<V3>],
    l: &Loop,
) -> bool {
    let Some((centre, _)) = l.circle else {
        return false;
    };
    let other_side = |d: f64| {
        if l.front {
            d < -thickness - SLAB
        } else {
            d > SLAB
        }
    };
    if !outline[l.face].iter().any(|p| other_side(depth(panel, *p))) {
        return false;
    }
    let depths = faces
        .iter()
        .flat_map(|f| outline[*f].iter())
        .map(|p| depth(panel, *p));
    let (low, high) = depths.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), d| {
        (a.min(d), b.max(d))
    });
    if high - low <= SLAB {
        return false;
    }
    let at = depth(panel, centre);
    const PROBES: usize = 32;
    let probes: Vec<V3> = (1..PROBES)
        .map(|i| {
            let d = low + (high - low) * i as f64 / PROBES as f64;
            add(centre, scale(panel.normal, d - at))
        })
        .collect();
    ctx.kernel
        .points_inside(shape, &probes)
        .is_ok_and(|inside| inside.len() == probes.len() && !inside.iter().any(|x| *x))
}

/// Whether the rebuilt `sheet` is the body `shape` but in the `zones`: the
/// material one has and the other lacks ([`Kernel::removed_material`], each
/// way), outside every zone, is at most `allowed` mm³. A piece lying across
/// several zones is held by the box of those it meets. A kernel that cannot
/// tell refuses.
pub(super) fn explained<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    shape: &K::Shape,
    sheet: &K::Shape,
    zones: &[Zone],
    allowed: f64,
) -> bool {
    let mut loose = 0.0;
    for (from, less) in [(shape, sheet), (sheet, shape)] {
        let Ok(pieces) = ctx.kernel.removed_material(from, less, COMMON) else {
            return false;
        };
        for piece in &pieces {
            let Ok(properties) = ctx.kernel.mass_properties(piece) else {
                return false;
            };
            let volume = properties.volume.abs();
            let held = match ctx.kernel.bounding_box(piece) {
                Ok(Some(b)) => {
                    zones.iter().any(|z| z.holds(&b))
                        || zones
                            .iter()
                            .filter(|z| z.meets(&b))
                            .copied()
                            .reduce(Zone::join)
                            .is_some_and(|z| z.holds(&b))
                }
                _ => false,
            };
            if !held {
                loose += volume;
            }
        }
    }
    loose <= allowed
}
