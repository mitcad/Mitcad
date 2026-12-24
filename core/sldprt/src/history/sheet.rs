// SPDX-License-Identifier: MIT
//! Sheet metal (mitcad#2930): a base flange of a closed profile, the flat
//! plate its sketch's regions make through the sheet's thickness, as
//! MitCad's sheet Face.
//!
//! - A **base flange** (`moSMBaseFlange_c`) takes the last sketch read. Of a
//!   closed profile (every point its drawn curves end at is the end of an
//!   even number of them) it is a plate: its thickness and the side of the
//!   sketch plane its material lies on are read from its own faces on the
//!   stored bodies (the faces whose id names its feature): its planar
//!   faces parallel to the sketch lie at two offsets along the sketch's
//!   normal, `0` and the thickness (material along the normal), `0` and
//!   minus it (against the normal) or plus and minus half of it (both
//!   sides) *(the owner's assemblies of 7.12.2026: flat plates of 1 to
//!   3.5 mm)*, and has to be a value the sheet metal node before it or its
//!   own span keeps, at most a fifth of the profile's smaller extent (an
//!   extrusion of a cross-section along its length is no plate). The
//!   sheet's bend radius and K-factor do not shape a plate: the thickness
//!   stands for the radius, K is 0.5, listed as not read. It goes to the
//!   replay's sheet family as a `face` sheet item (`SCHEMA.md`). A base
//!   flange after the sheet's body is a tab, joined to it (`tab_side`: its
//!   side from its own faces). A base flange of an open profile is a
//!   contour (`contour`): its walls' lines and the drawn arcs between them
//!   (each the bend there, mitcad#5489); an edge flange on its chain's free end
//!   (`edge_flange`) or on a wall's side edge (`side_edge_flange`) a
//!   flange.
//! - A **sketched bend** (`moSM3dBend_c`) of a plate along a line of its
//!   sketch is MitCad's Fold (`sketched_bend`, mitcad#6212).
//! - The sheet metal folders and parameters (`moTemplateSheetMetal_c`,
//!   `moSheetMetal_c`, `moTemplateFlatPattern_c`, `moFlatPattern_c`, and the
//!   flat pattern's bends `Flatten-<bend>`, `moUiBend_c`) change no body in
//!   the folded state the stored bodies keep.
//!
//! Lengths are in metres.

use serde_json::{Value, json};

use super::faces::{StoredFace, V, dot};
use super::sketch::{Curve, Frame, Sketch};

/// Whether a sheet metal class changes no body in the folded state.
pub fn passive(class: &str) -> bool {
    matches!(
        class,
        "moTemplateSheetMetal_c"
            | "moSheetMetal_c"
            | "moTemplateFlatPattern_c"
            | "moFlatPattern_c"
            | "moUiBend_c"
    )
}

/// Whether a sketch's drawn curves close: every point they end at ends an
/// even number of them (circles end at none). False without drawn curves.
pub fn closed(s: &Sketch) -> bool {
    let mut ends: Vec<(usize, usize)> = Vec::new();
    let mut drawn = 0;
    let mut add = |p: usize| match ends.iter_mut().find(|(q, _)| *q == p) {
        Some((_, n)) => *n += 1,
        None => ends.push((p, 1)),
    };
    for (k, c) in s.curves.iter().enumerate() {
        if s.construction.get(k) == Some(&true) {
            continue;
        }
        drawn += 1;
        match *c {
            Curve::Line { start, end }
            | Curve::Arc { start, end, .. }
            | Curve::Spline { start, end, .. } => {
                add(start);
                add(end);
            }
            Curve::Circle { .. } => {}
        }
    }
    drawn > 0 && ends.iter().all(|(_, n)| n % 2 == 0)
}

/// Which side of its sketch plane a plate's material lies on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Along the sketch's normal.
    Front,
    /// Against it.
    Back,
    /// Half the thickness each way.
    Both,
}

/// A base flange of an open profile read from its walls on the stored
/// bodies: the sketch's drawn lines that carry one of its planar faces
/// (on the line or the thickness beside it, square to the sketch), in the
/// order the chain runs, the material on the left or right of travel, the
/// thickness, and its width along the sketch's normal (the offsets of its
/// faces parallel to the sketch: `lo` and `hi`, m).
#[derive(Debug, Clone, PartialEq)]
pub struct Contour {
    /// Indices of the chain's lines (and the arcs between them,
    /// mitcad#5489) in the sketch's curves, in order.
    pub curves: Vec<usize>,
    pub left: bool,
    pub thickness: f64,
    pub width: (f64, f64),
    /// The inside radius (m) of each arc's bend, in the chain's order.
    pub arcs: Vec<f64>,
    /// The width is the stored bodies' extent along the sketch's normal,
    /// its own faces there taken by later features: the caller holds it
    /// to a width the file keeps.
    pub width_from_body: bool,
}

impl Contour {
    /// The chain's lines (its corners are one fewer).
    pub fn lines(&self) -> usize {
        self.curves.len() - self.arcs.len()
    }
}

/// [`Contour`] of a base flange (`feature`) on a sketch's lines (`s` on
/// `frame`), from its faces on the stored bodies.
pub fn contour(
    s: &Sketch,
    frame: &Frame,
    feature: u32,
    stored: &[StoredFace],
) -> Result<Contour, String> {
    let n: V = frame.axis(2);
    let at = |p: usize| -> Option<V> {
        let q = s.points.get(p)?;
        Some(std::array::from_fn(|r| {
            frame.rotation[r][0] * q.x + frame.rotation[r][1] * q.y + frame.origin[r]
        }))
    };
    let mine: Vec<(V, V)> = stored
        .iter()
        .filter(|f| {
            f.ids
                .iter()
                .any(|id| id.get(1) == Some(&i64::from(feature)))
        })
        .filter_map(|f| f.plane)
        .collect();
    // Each drawn line's walls: the offsets of its feature's faces square to
    // the sketch along the line's left normal, where they run along it.
    let mut walls: Vec<(usize, usize, usize, f64)> = Vec::new();
    for (k, c) in s.curves.iter().enumerate() {
        if s.construction.get(k) == Some(&true) {
            continue;
        }
        let Curve::Line { start, end } = *c else {
            continue;
        };
        let (Some(a), Some(b)) = (at(start), at(end)) else {
            continue;
        };
        let u = sub3(b, a);
        let len = dot(u, u).sqrt();
        if len <= TOLERANCE {
            continue;
        }
        let u = u.map(|x| x / len);
        let m = cross3(n, u);
        let offsets: Vec<f64> = mine
            .iter()
            .filter(|(_, normal)| dot(*normal, m).abs() > 1.0 - 1e-9)
            .map(|(p, _)| dot(sub3(*p, a), m))
            .collect();
        // The twin wall: the nearest one beside it (a channel's opposite
        // wall is parallel too), a sheet's thickness away at most.
        let on = offsets.iter().any(|d| d.abs() <= TOLERANCE);
        let beside = offsets
            .iter()
            .copied()
            .filter(|d| d.abs() > TOLERANCE)
            .min_by(|x, y| x.abs().total_cmp(&y.abs()));
        if std::env::var_os("MITCAD_IMPORT_TRACE").is_some() {
            eprintln!(
                "sldprt: contour line c{k} ({start} to {end}): its feature's faces along it at {offsets:?}"
            );
        }
        if on && let Some(t) = beside.filter(|t| t.abs() <= MAX_THICKNESS) {
            walls.push((k, start, end, t));
        }
    }
    if walls.is_empty() {
        return Err("no line of its sketch carries its walls on the stored bodies".to_owned());
    }
    // The pieces of the chain: the walls' lines, and the drawn arcs that
    // join two of them end to end (each end at an end of another wall's
    // line), the bends a profile with arcs draws (mitcad#5489): their
    // walls are the bends' cylinders, which the caller checks.
    let mut pieces: Vec<(usize, usize, usize, Option<f64>)> =
        walls.iter().map(|w| (w.0, w.1, w.2, Some(w.3))).collect();
    for (k, c) in s.curves.iter().enumerate() {
        if s.construction.get(k) == Some(&true) {
            continue;
        }
        let Curve::Arc { start, end, .. } = *c else {
            continue;
        };
        let wall_of = |p: usize| walls.iter().position(|w| w.1 == p || w.2 == p);
        if matches!((wall_of(start), wall_of(end)), (Some(x), Some(y)) if x != y) {
            pieces.push((k, start, end, None));
        }
    }
    // The chain: the pieces joined end to end, from an end of it.
    let degree = |p: usize| pieces.iter().filter(|w| w.1 == p || w.2 == p).count();
    if pieces.iter().any(|w| degree(w.1) > 2 || degree(w.2) > 2) {
        return Err("its walls' lines branch".to_owned());
    }
    let first = pieces
        .iter()
        .position(|w| degree(w.1) == 1 || degree(w.2) == 1)
        .ok_or("its walls' lines close: an open profile was expected")?;
    let mut order: Vec<(usize, bool)> = Vec::new();
    let mut used = vec![false; pieces.len()];
    let w0 = pieces[first];
    let mut point = if degree(w0.1) == 1 { w0.1 } else { w0.2 };
    let mut current = Some(first);
    while let Some(i) = current {
        used[i] = true;
        let w = pieces[i];
        let forward = w.1 == point;
        order.push((i, forward));
        point = if forward { w.2 } else { w.1 };
        current =
            (0..pieces.len()).find(|&j| !used[j] && (pieces[j].1 == point || pieces[j].2 == point));
    }
    if order.len() != pieces.len() {
        return Err("its walls' lines are not one chain".to_owned());
    }
    // The thickness and side: each wall's offset along its left normal,
    // turned with the line's run along the chain.
    let sided: Vec<f64> = order
        .iter()
        .filter_map(|&(i, forward)| pieces[i].3.map(|t| if forward { t } else { -t }))
        .collect();
    let t = sided[0].abs();
    if sided.iter().any(|d| (d.abs() - t).abs() > TOLERANCE) {
        return Err("its walls are not of one thickness".to_owned());
    }
    let left = sided[0] > 0.0;
    if sided.iter().any(|d| (*d > 0.0) != left) {
        return Err("its material is not on one side of its lines".to_owned());
    }
    // Each arc's bend: the arc is its surface on the chain, the inside
    // where the arc's centre lies on the other side of travel than the
    // material, the outside (the inside radius less the thickness) where
    // it lies on the material's side. The side of travel from the line
    // before it, at the arc's end it enters by.
    let point2 = |p: usize| s.points.get(p).map(|q| [q.x, q.y]);
    let mut arcs = Vec::new();
    for (k, &(i, forward)) in order.iter().enumerate() {
        let (curve, a, b, wall) = pieces[i];
        if wall.is_some() {
            continue;
        }
        let Some(Curve::Arc { center, .. }) = s.curves.get(curve) else {
            continue;
        };
        let entry = if forward { a } else { b };
        let before = k
            .checked_sub(1)
            .map(|j| order[j])
            .and_then(|(j, f)| {
                let (_, p, q, _) = pieces[j];
                let (p, q) = if f { (p, q) } else { (q, p) };
                Some((point2(p)?, point2(q)?))
            })
            .ok_or("an arc of its profile ends its chain of walls")?;
        let (Some(at), Some(c)) = (point2(entry), point2(*center)) else {
            return Err("an arc of its profile has no points".to_owned());
        };
        let u = [before.1[0] - before.0[0], before.1[1] - before.0[1]];
        let to_centre = [c[0] - at[0], c[1] - at[1]];
        let centre_left = u[0] * to_centre[1] - u[1] * to_centre[0] > 0.0;
        let rho = to_centre[0].hypot(to_centre[1]);
        arcs.push(if centre_left == left { rho - t } else { rho });
    }
    // Its width: its faces parallel to the sketch.
    let ends: Vec<f64> = mine
        .iter()
        .filter(|(_, normal)| dot(*normal, n).abs() > 1.0 - 1e-9)
        .map(|(p, _)| dot(sub3(*p, frame.origin), n))
        .collect();
    if std::env::var_os("MITCAD_IMPORT_TRACE").is_some() {
        eprintln!("sldprt: contour ends along the normal at {ends:?}");
    }
    let lo = ends.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = ends.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let (width, width_from_body) = if lo.is_finite() && hi - lo > TOLERANCE {
        ((lo, hi), false)
    } else {
        // Later features took its faces at both ends of its width (cuts
        // whose outlines run along its sides): the stored bodies' extent
        // along the normal, which the caller holds to a width the file
        // keeps (mitcad#5489).
        let along: Vec<f64> = stored
            .iter()
            .flat_map(|f| f.loops.iter().flatten())
            .map(|p| dot(sub3(*p, frame.origin), n))
            .collect();
        let lo = along.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = along.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        if std::env::var_os("MITCAD_IMPORT_TRACE").is_some() {
            eprintln!("sldprt: contour: the stored bodies along the normal from {lo} to {hi}");
        }
        if !(lo.is_finite() && hi - lo > TOLERANCE) {
            return Err("its width was not seen on the stored bodies".to_owned());
        }
        ((lo, hi), true)
    };
    Ok(Contour {
        curves: order.iter().map(|&(i, _)| pieces[i].0).collect(),
        left,
        thickness: t,
        width,
        arcs,
        width_from_body,
    })
}

fn sub3(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross3(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// A contour's sheet item (`kind` `contour`, the replay's sheet family
/// makes a `sheet_contour`): the sketch, its lines in order (`c<k>`), the
/// material's side of travel, its width (`width`, cm, with `reverse` for
/// one against the normal or `symmetric` about the plane), the bends'
/// radius (cm) and the rules (thickness, radius, K-factor; `inferred` what
/// was not read). A chain without a bend (`radius` none, one line) has no
/// radius to read: the thickness stands for it, listed so.
pub fn contour_detail(
    profile: Value,
    c: &Contour,
    radius: Option<f64>,
    k_factor: Option<f64>,
) -> Result<Value, String> {
    let cm = |v: f64| json!({"kind": "parameter", "value": v * 100.0, "unit": "cm"});
    let (lo, hi) = c.width;
    let (width, how) = if lo.abs() <= TOLERANCE {
        (hi, "one")
    } else if hi.abs() <= TOLERANCE {
        (-lo, "reverse")
    } else if (lo + hi).abs() <= TOLERANCE {
        (hi - lo, "symmetric")
    } else {
        return Err("its width does not start at its sketch plane".to_owned());
    };
    let relief = json!({"type": "round", "width": cm(c.thickness), "depth": cm(c.thickness)});
    let mut inferred = vec![json!("the reliefs (round, of the thickness)")];
    if k_factor.is_none() {
        inferred.push(json!("the K-factor (0.5)"));
    }
    let radius = radius.unwrap_or_else(|| {
        inferred.push(json!(
            "the bend radius (the thickness): the sheet has no bend"
        ));
        c.thickness
    });
    Ok(
        json!({"sheet": {"kind": "contour", "operation": "NewBodyFeatureOperation",
        "profile": profile,
        "curves": c.curves.iter().map(|k| format!("c{k}")).collect::<Vec<_>>(),
        "side": if c.left { "left" } else { "right" },
        "width": cm(width), "width_type": how, "radius": cm(radius),
        "rules": {"name": "Sheet-Metal", "thickness": cm(c.thickness),
            "bend_radius": cm(radius), "k_factor": {"value": k_factor.unwrap_or(0.5)},
            "bend_relief": relief, "corner_relief": relief, "inferred": inferred}}}),
    )
}

/// The bends' inside radius (m) from their cylinders on the stored bodies
/// (those the ids `bends` name): the smallest, every other one of it or
/// it and the thickness; None where there is none or another radius.
pub fn bend_radius(bends: &[u32], thickness: f64, stored: &[StoredFace]) -> Option<f64> {
    let named = |f: &StoredFace| {
        f.ids.iter().any(|id| {
            id.get(1)
                .is_some_and(|v| bends.iter().any(|b| i64::from(*b) == *v))
        })
    };
    let radii: Vec<f64> = stored
        .iter()
        .filter(|f| named(f))
        .filter_map(|f| f.cone)
        .filter(|c| c.half_angle == 0.0)
        .map(|c| c.radius)
        .collect();
    if std::env::var_os("MITCAD_IMPORT_TRACE").is_some() {
        eprintln!("sldprt: contour bends' cylinders of radius {radii:?}");
    }
    let inside = radii.iter().copied().fold(f64::INFINITY, f64::min);
    (inside.is_finite()
        && radii.iter().all(|r| {
            (r - inside).abs() <= TOLERANCE || (r - inside - thickness).abs() <= TOLERANCE
        }))
    .then_some(inside)
}

/// Whether the bends' (`bends`, feature ids) cylinders on the stored
/// bodies are of `radius` inside and `radius + thickness` outside (m):
/// every cylinder a bend's id names is one of them, and there is one.
pub fn bends_of_radius(bends: &[u32], radius: f64, thickness: f64, stored: &[StoredFace]) -> bool {
    let named = |f: &StoredFace| {
        f.ids.iter().any(|id| {
            id.get(1)
                .is_some_and(|v| bends.iter().any(|b| i64::from(*b) == *v))
        })
    };
    let radii: Vec<f64> = stored
        .iter()
        .filter(|f| named(f))
        .filter_map(|f| f.cone)
        .filter(|c| c.half_angle == 0.0)
        .map(|c| c.radius)
        .collect();
    !radii.is_empty()
        && radii
            .iter()
            .all(|r| (r - radius).abs() <= TOLERANCE || (r - radius - thickness).abs() <= TOLERANCE)
}

/// A contour's sheet as later sheet features see it: its sketch's normal,
/// the chain's corners at the sketch plane in order (m), the material's
/// side of travel, its thickness and width (`lo`, `hi` along the normal).
#[derive(Debug, Clone, PartialEq)]
pub struct Base {
    pub normal: V,
    pub points: Vec<V>,
    pub left: bool,
    pub thickness: f64,
    pub width: (f64, f64),
    /// The sketch plane's offset along its normal (`width` is measured
    /// from it).
    pub plane: f64,
    /// The base flange's feature id (its faces' name).
    pub feature: u32,
}

impl Base {
    /// The contour's base from its sketch and the chain read.
    pub fn of(s: &Sketch, frame: &Frame, c: &Contour, feature: u32) -> Option<Base> {
        let at = |p: usize| -> Option<V> {
            let q = s.points.get(p)?;
            Some(std::array::from_fn(|r| {
                frame.rotation[r][0] * q.x + frame.rotation[r][1] * q.y + frame.origin[r]
            }))
        };
        let ends = |k: usize| match s.curves.get(k)? {
            Curve::Line { start, end } => Some((*start, *end)),
            _ => None,
        };
        let mut chain: Vec<usize> = Vec::new();
        for (i, &k) in c.curves.iter().enumerate() {
            let (a, b) = ends(k)?;
            if i == 0 {
                // The first line runs away from the second.
                let next = c.curves.get(1).and_then(|&k2| ends(k2));
                let forward = next.is_none_or(|(c2, d2)| b == c2 || b == d2);
                chain.extend(if forward { [a, b] } else { [b, a] });
            } else {
                let last = *chain.last()?;
                chain.push(if a == last { b } else { a });
            }
        }
        Some(Base {
            normal: frame.axis(2),
            points: chain.into_iter().map(at).collect::<Option<Vec<_>>>()?,
            left: c.left,
            thickness: c.thickness,
            width: c.width,
            plane: dot(frame.origin, frame.axis(2)),
            feature,
        })
    }
}

/// An edge flange (`feature`, its bend's ids `bends`) on a free end of a
/// contour's sheet (`base`), read from its faces on the stored bodies: its
/// bend's axis along the sheet's width at one of the chain's ends, its
/// wall square to the end wall (90 degrees), its bend's inside radius, its
/// length to the outer virtual sharp, its outer surface flush with the end
/// (the material inside), its extent along the edge (its whole width or
/// part of it, measured from the edge's middle as the `.f3d` flange's
/// widths). `kept` tells a value the file
/// keeps. The sheet item of a flange on that end's edge, on the surface
/// the flange turns towards (`SCHEMA.md`, *Sheet metal*, the `.f3d` form).
pub fn edge_flange(
    base: &Base,
    feature: u32,
    bends: &[u32],
    stored: &[StoredFace],
    kept: &dyn Fn(f64) -> bool,
) -> Result<Value, String> {
    let n = base.normal;
    let t = base.thickness;
    let named = |f: &StoredFace, ids: &[u32]| {
        f.ids.iter().any(|id| {
            id.get(1)
                .is_some_and(|v| ids.iter().any(|b| i64::from(*b) == *v))
        })
    };
    let mut ids = bends.to_vec();
    ids.push(feature);
    // Its bend: cylinders about one axis along the sheet's width.
    let cylinders: Vec<super::faces::Cone> = stored
        .iter()
        .filter(|f| named(f, &ids))
        .filter_map(|f| f.cone)
        .filter(|c| c.half_angle == 0.0)
        .collect();
    let first = cylinders
        .first()
        .ok_or("its bend was not seen on the stored bodies")?;
    if cylinders.iter().any(|c| dot(c.axis, n).abs() < 1.0 - 1e-9) {
        // Its bend square to the sheet's width, along a wall: a flange on
        // that wall's side edge (`side_edge_flange`, mitcad#4797).
        if cylinders
            .iter()
            .all(|c| dot(c.axis, n).abs() < 1e-9 && dot(c.axis, first.axis).abs() > 1.0 - 1e-9)
        {
            return side_edge_flange(base, feature, &ids, first, stored, kept);
        }
        return Err("its bend does not run along the sheet's width".to_owned());
    }
    let radius =
        bend_radius(&ids, t, stored).ok_or("its bend's cylinders are not of one radius")?;
    if !kept(radius) {
        return Err("its bend's radius is no value the file keeps".to_owned());
    }
    // The chain's end nearest its bend's axis.
    let across = |p: V| {
        let w = sub3(p, first.origin);
        let along = dot(w, n);
        let off = sub3(w, n.map(|x| x * along));
        dot(off, off).sqrt()
    };
    let points = &base.points;
    let last = points
        .len()
        .checked_sub(1)
        .ok_or("its sheet has no chain")?;
    if last == 0 {
        return Err("its sheet has no chain".to_owned());
    }
    let at_start = across(points[0]) < across(points[last]);
    let (e, inner) = if at_start {
        (points[0], points[1])
    } else {
        (points[last], points[last - 1])
    };
    let u_end = {
        let d = sub3(e, inner);
        let l = dot(d, d).sqrt();
        d.map(|x| x / l)
    };
    // The travel along the chain at that end, the material's side of it.
    let travel = if at_start { u_end.map(|x| -x) } else { u_end };
    let left_normal = cross3(n, travel);
    let material = if base.left {
        left_normal
    } else {
        left_normal.map(|x| -x)
    };
    // Its wall's planes square to the sheet's width.
    let planes: Vec<(V, V)> = stored
        .iter()
        .filter(|f| named(f, &[feature]))
        .filter_map(|f| f.plane)
        .filter(|(_, normal)| dot(*normal, n).abs() < 1e-9)
        .collect();
    // The wall's surfaces face along the end wall's run; the far end faces
    // along the flange.
    let surfaces: Vec<f64> = planes
        .iter()
        .filter(|(_, normal)| dot(*normal, u_end).abs() > 1.0 - 1e-9)
        .map(|(p, _)| dot(sub3(*p, e), u_end))
        .collect();
    let far: Vec<f64> = planes
        .iter()
        .filter(|(_, normal)| dot(*normal, material).abs() > 1.0 - 1e-9)
        .map(|(p, _)| dot(sub3(*p, e), material))
        .collect();
    let outer = surfaces.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let inside_surface = surfaces.iter().copied().fold(f64::INFINITY, f64::min);
    if !(outer.is_finite() && (outer - inside_surface - t).abs() <= TOLERANCE) {
        return Err("its wall square to the end wall was not seen on the stored bodies".to_owned());
    }
    // The material inside: its outer surface flush with the end.
    if outer.abs() > TOLERANCE {
        return Err(format!(
            "its outer surface lies {:.3} mm beyond the end wall's end: only the material inside is read",
            outer * 1000.0
        ));
    }
    // Its far end: beyond the end wall's surfaces, towards the material or
    // away from it.
    let end = far
        .iter()
        .copied()
        .filter(|d| *d > t + TOLERANCE || *d < -TOLERANCE)
        .max_by(|a, b| a.abs().total_cmp(&b.abs()))
        .ok_or("its wall's far end was not seen on the stored bodies")?;
    let towards_material = end > 0.0;
    // The length to the outer virtual sharp: from the end wall's surface
    // on the bend's outside (the far one from the turn).
    let length = if towards_material { end } else { t - end };
    if !kept(length) {
        return Err(format!(
            "its length {:.3} mm is no value the file keeps",
            length * 1000.0
        ));
    }
    // Its whole width.
    let sides: Vec<f64> = stored
        .iter()
        .filter(|f| named(f, &[feature]))
        .filter_map(|f| f.plane)
        .filter(|(_, normal)| dot(*normal, n).abs() > 1.0 - 1e-9)
        .map(|(p, _)| dot(p, n) - base.plane)
        .collect();
    let (lo, hi) = base.width;
    let from = sides.iter().copied().fold(f64::INFINITY, f64::min);
    let to = sides.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if !(from.is_finite() && to - from > TOLERANCE) || from < lo - TOLERANCE || to > hi + TOLERANCE
    {
        return Err(format!(
            "its sides along the edge were not seen within the sheet's width ({sides:?} in {lo}..{hi})"
        ));
    }
    // The edge as it was when the flange was made: an earlier cut may have
    // shortened it (mitcad#2930: channels whose end a notch cut 75 mm off
    // before the flange). Its extent along the width: the flange's own,
    // and the base flange's end faces still flush at the end beside it
    // (where the flange runs along part of the edge).
    let mut edge_lo = from;
    let mut edge_hi = to;
    for f in stored
        .iter()
        .filter(|f| named(f, &[base.feature]) && !named(f, &ids))
    {
        let Some((p, normal)) = f.plane else {
            continue;
        };
        if dot(normal, u_end).abs() < 1.0 - 1e-9 || dot(sub3(p, e), u_end).abs() > TOLERANCE {
            continue;
        }
        for q in f.loops.iter().flatten() {
            let v = dot(*q, n) - base.plane;
            edge_lo = edge_lo.min(v);
            edge_hi = edge_hi.max(v);
        }
    }
    let (lo, hi) = (edge_lo.max(lo), edge_hi.min(hi));
    // Along part of its edge: its widths from the edge's middle towards
    // the edge's start (`lo`) and end (`hi`).
    let middle = (lo + hi) / 2.0;
    let partial = (from - lo).abs() > TOLERANCE || (to - hi).abs() > TOLERANCE;
    // The edge on the surface it turns towards: the chain's (offset 0)
    // where it turns away from the material, the other one where towards.
    let surface = if towards_material {
        sub3(e, material.map(|x| -x * t))
    } else {
        e
    };
    let a = add3(surface, n.map(|x| x * lo));
    let b = add3(surface, n.map(|x| x * hi));
    let cm = |v: V| json!(v.map(|x| x * 100.0));
    let mid: V = std::array::from_fn(|i| (a[i] + b[i]) / 2.0);
    let edge = json!({"kind": "edge", "objectType": "BRepEdge",
        "geometry": {"type": "Line3D", "startPoint": cm(a), "endPoint": cm(b)},
        "start_point": cm(a), "end_point": cm(b), "mid_point": cm(mid),
        "length": (hi - lo) * 100.0, "_f3d": {}});
    let param = |v: f64| json!({"kind": "parameter", "value": v * 100.0, "unit": "cm"});
    let mut sheet = json!({"kind": "flange", "operation": "JoinFeatureOperation", "edges": 1,
        "edge": edge, "position": "inside", "length_mode": "outer",
        "angle": {"kind": "parameter", "value": std::f64::consts::FRAC_PI_2, "unit": "rad"},
        "length": param(length), "radius": param(radius), "flip": false});
    if partial {
        sheet["widths"] = json!([
            {"role": "EdgeWidth_1", "parameter": param(middle - from)},
            {"role": "EdgeWidth_2", "parameter": param(to - middle)},
        ]);
    }
    Ok(json!({"sheet": sheet}))
}

/// Whether a stored face's ids name one of the features `ids` (its feature
/// id is a face id's second entry).
fn names(f: &StoredFace, ids: &[u32]) -> bool {
    f.ids.iter().any(|id| {
        id.get(1)
            .is_some_and(|v| ids.iter().any(|b| i64::from(*b) == *v))
    })
}

/// Whether a stored face is one the feature `feature` made or one a later
/// feature made from it: such a face keeps the feature's name after the
/// later one's own `kind, id, stamp, 0` ([`super::faces`]) *(the reported
/// part of 2006, mitcad#6212: a sketched bend names every face it moves
/// and one side of the flat sheet that stays, the flange's name after its
/// own)*.
fn made_from(f: &StoredFace, feature: u32) -> bool {
    f.ids.iter().any(|id| {
        let mut at = 0;
        while id.len() >= at + 5 && id[at + 2] != 0 && id[at + 3] == 0 {
            if id[at + 1] == i64::from(feature) {
                return true;
            }
            at += 4;
        }
        false
    })
}

/// An edge flange (`feature`; `ids`, it and its bend's ids) on a side edge
/// of one of a contour's walls: the wall's edge at an end of the sheet's
/// width, its bend's cylinders (`bend` one of them) about an axis along
/// the wall, square to the width (mitcad#4797: a bracket's top wall with a
/// lip along its edge). Read from its faces on the stored bodies: the
/// chain's line along the bend whose wall's middle lies the bend's inside
/// radius and half the thickness from the axis, the side of that wall it
/// turns to (the axis's), the end of the width it is at; its wall square
/// to the width (90 degrees), either flush with that end (the material
/// inside, position `inside`, the bend's axis inside radius and thickness
/// within the end) or bent from the end itself (position `adjacent`, the
/// axis at the end, its outer surface inside radius and thickness beyond
/// it); its length to the outer virtual sharp (from the wall's surface
/// away from the turn); its extent along the edge (its sides, and the
/// wall's surface the flange turns towards along the end beside it, as
/// [`edge_flange`] reads a chain end's). The same sheet item as
/// [`edge_flange`]'s: the edge on the wall's surface the flange turns
/// towards.
fn side_edge_flange(
    base: &Base,
    feature: u32,
    ids: &[u32],
    bend: &super::faces::Cone,
    stored: &[StoredFace],
    kept: &dyn Fn(f64) -> bool,
) -> Result<Value, String> {
    let n = base.normal;
    let t = base.thickness;
    let a = {
        let l = dot(bend.axis, bend.axis).sqrt();
        bend.axis.map(|x| x / l)
    };
    let radius = bend_radius(ids, t, stored).ok_or("its bend's cylinders are not of one radius")?;
    if !kept(radius) {
        return Err("its bend's radius is no value the file keeps".to_owned());
    }
    let own: Vec<(V, V)> = stored
        .iter()
        .filter(|f| names(f, &[feature]))
        .filter_map(|f| f.plane)
        .collect();
    // Its sides along the edge.
    let sides: Vec<f64> = own
        .iter()
        .filter(|(_, normal)| dot(*normal, a).abs() > 1.0 - 1e-9)
        .map(|(p, _)| dot(*p, a))
        .collect();
    let from = sides.iter().copied().fold(f64::INFINITY, f64::min);
    let to = sides.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if !(from.is_finite() && to - from > TOLERANCE) {
        return Err("its sides along the edge were not seen on the stored bodies".to_owned());
    }
    // The wall it stands on: a line of the chain along its bend, the
    // wall's middle the inside radius and half the thickness from the
    // bend's axis, its run holding the flange's sides; the flange turns
    // towards the axis's side of it (`d`).
    let mut turn: Option<V> = None;
    for w in base.points.windows(2) {
        let run = sub3(w[1], w[0]);
        let l = dot(run, run).sqrt();
        if l <= TOLERANCE {
            continue;
        }
        let u = run.map(|x| x / l);
        if dot(u, a).abs() < 1.0 - 1e-9 {
            continue;
        }
        let left_normal = cross3(n, u);
        let material = if base.left {
            left_normal
        } else {
            left_normal.map(|x| -x)
        };
        let h = dot(bend.origin, material) - dot(w[0], material) - t / 2.0;
        if (h.abs() - radius - t / 2.0).abs() > TOLERANCE {
            continue;
        }
        let (s0, s1) = (dot(w[0], a), dot(w[1], a));
        if from < s0.min(s1) - TOLERANCE || to > s0.max(s1) + TOLERANCE {
            continue;
        }
        turn = Some(if h > 0.0 {
            material
        } else {
            material.map(|x| -x)
        });
        break;
    }
    let d = turn.ok_or("the wall its bend runs along was not found among the contour's lines")?;
    // The wall's surface the flange turns towards, and the one away from
    // the turn (along `d`).
    let near = dot(bend.origin, d) - radius;
    let away = near - t;
    // The end of the width its bend is at; outwards along the normal there.
    let (lo, hi) = base.width;
    let along_width = dot(bend.origin, n) - base.plane;
    let (end, sign) = if (along_width - lo).abs() <= (along_width - hi).abs() {
        (lo, -1.0)
    } else {
        (hi, 1.0)
    };
    // Its wall's surfaces square to the width, measured outwards from the
    // end.
    let surfaces: Vec<f64> = own
        .iter()
        .filter(|(_, normal)| dot(*normal, n).abs() > 1.0 - 1e-9)
        .map(|(p, _)| (dot(*p, n) - base.plane - end) * sign)
        .collect();
    let outer = surfaces.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let inner = surfaces.iter().copied().fold(f64::INFINITY, f64::min);
    if !(outer.is_finite() && (outer - inner - t).abs() <= TOLERANCE) {
        return Err(
            "its wall square to the sheet's width was not seen on the stored bodies".to_owned(),
        );
    }
    let beyond = (along_width - end) * sign;
    let position = if outer.abs() <= TOLERANCE && (beyond + radius + t).abs() <= TOLERANCE {
        "inside"
    } else if (outer - radius - t).abs() <= TOLERANCE && beyond.abs() <= TOLERANCE {
        "adjacent"
    } else {
        return Err(format!(
            "its outer surface lies {:.3} mm beyond the edge and its bend's axis {:.3} mm: neither flush with the edge nor bent from it",
            outer * 1000.0,
            beyond * 1000.0
        ));
    };
    // Its far end: the farthest of its own faces facing along the turn,
    // past the bend's axis.
    let far = own
        .iter()
        .filter(|(_, normal)| dot(*normal, d).abs() > 1.0 - 1e-9)
        .map(|(p, _)| dot(*p, d))
        .fold(f64::NEG_INFINITY, f64::max);
    if !(far.is_finite() && far > near + radius + TOLERANCE) {
        return Err("its wall's far end was not seen on the stored bodies".to_owned());
    }
    let length = far - away;
    if !kept(length) {
        return Err(format!(
            "its length {:.3} mm is no value the file keeps",
            length * 1000.0
        ));
    }
    // The edge as it was when the flange was made: its extent along the
    // wall, the flange's own and the base flange's surface it turns
    // towards along the end beside it.
    let mut edge_lo = from;
    let mut edge_hi = to;
    for f in stored
        .iter()
        .filter(|f| names(f, &[base.feature]) && !names(f, ids))
    {
        let Some((p, normal)) = f.plane else {
            continue;
        };
        if dot(normal, d).abs() < 1.0 - 1e-9 || (dot(p, d) - near).abs() > TOLERANCE {
            continue;
        }
        for q in f.loops.iter().flatten() {
            if (dot(*q, n) - base.plane - end).abs() > TOLERANCE {
                continue;
            }
            let v = dot(*q, a);
            edge_lo = edge_lo.min(v);
            edge_hi = edge_hi.max(v);
        }
    }
    let middle = (edge_lo + edge_hi) / 2.0;
    let partial = (from - edge_lo).abs() > TOLERANCE || (to - edge_hi).abs() > TOLERANCE;
    let at = |along: f64| -> V {
        add3(
            add3(a.map(|x| x * along), d.map(|x| x * near)),
            n.map(|x| x * (base.plane + end)),
        )
    };
    let (p, q) = (at(edge_lo), at(edge_hi));
    let cm = |v: V| json!(v.map(|x| x * 100.0));
    let mid: V = std::array::from_fn(|i| (p[i] + q[i]) / 2.0);
    let edge = json!({"kind": "edge", "objectType": "BRepEdge",
        "geometry": {"type": "Line3D", "startPoint": cm(p), "endPoint": cm(q)},
        "start_point": cm(p), "end_point": cm(q), "mid_point": cm(mid),
        "length": (edge_hi - edge_lo) * 100.0, "_f3d": {}});
    let param = |v: f64| json!({"kind": "parameter", "value": v * 100.0, "unit": "cm"});
    let mut sheet = json!({"kind": "flange", "operation": "JoinFeatureOperation", "edges": 1,
        "edge": edge, "position": position, "length_mode": "outer",
        "angle": {"kind": "parameter", "value": std::f64::consts::FRAC_PI_2, "unit": "rad"},
        "length": param(length), "radius": param(radius), "flip": false});
    if partial {
        sheet["widths"] = json!([
            {"role": "EdgeWidth_1", "parameter": param(middle - from)},
            {"role": "EdgeWidth_2", "parameter": param(to - middle)},
        ]);
    }
    Ok(json!({"sheet": sheet}))
}

fn add3(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// The side of its sketch plane a tab's material lies on (a base flange
/// after the sheet's body, joined to it): its own planar faces parallel to
/// the sketch away from the plane all lie one way along the sketch's
/// normal.
pub fn tab_side(feature: u32, frame: &Frame, stored: &[StoredFace]) -> Result<Side, String> {
    let n: V = frame.axis(2);
    let mine = |f: &StoredFace| {
        f.ids
            .iter()
            .any(|id| id.get(1) == Some(&i64::from(feature)))
    };
    let offsets: Vec<f64> = stored
        .iter()
        .filter(|f| mine(f))
        .filter_map(|f| f.plane)
        .filter(|(_, normal)| dot(*normal, n).abs() > 1.0 - 1e-9)
        .map(|(p, _)| {
            dot(
                [
                    p[0] - frame.origin[0],
                    p[1] - frame.origin[1],
                    p[2] - frame.origin[2],
                ],
                n,
            )
        })
        .filter(|d| d.abs() > TOLERANCE)
        .collect();
    if offsets.is_empty() {
        Err("its faces on the stored bodies do not show its side".to_owned())
    } else if offsets.iter().all(|d| *d > 0.0) {
        Ok(Side::Front)
    } else if offsets.iter().all(|d| *d < 0.0) {
        Ok(Side::Back)
    } else {
        Err("its faces lie on both sides of its sketch".to_owned())
    }
}

/// A tab's sheet item: a face joined to the sheet, its material along the
/// sketch's normal or against it (the sheet's thickness).
pub fn tab_detail(profile: Value, loops: Value, frame: &Frame, side: Side) -> Value {
    let n = frame.axis(2);
    let direction = if side == Side::Back { n.map(|x| -x) } else { n };
    json!({"sheet": {"kind": "face", "operation": "JoinFeatureOperation",
        "profile": profile, "_f3d_profile_loops": loops,
        "direction": direction, "side": 0}})
}

/// A plate's sheet item (`SCHEMA.md`, *Sheet metal*: a `face` of a new
/// body, which the replay's sheet family makes a `sheet_face` with its
/// rules): its profile and decoded loops, its material along the sketch's
/// normal or against it, its thickness (m) as the rules' thickness, the
/// sheet metal node's K-factor where it was read (0.5 listed as inferred
/// else). A plate on both sides of its sketch is not translated yet.
pub fn face_detail(
    profile: Value,
    loops: Value,
    frame: &Frame,
    thickness: f64,
    side: Side,
    k_factor: Option<f64>,
) -> Result<Value, String> {
    let cm = |v: f64| json!({"kind": "parameter", "value": v * 100.0, "unit": "cm"});
    let relief = json!({"type": "round", "width": cm(thickness), "depth": cm(thickness)});
    let mut inferred = vec![json!(
        "the bend radius (a plate has no bend: the thickness)"
    )];
    if k_factor.is_none() {
        inferred.push(json!("the K-factor (0.5)"));
    }
    inferred.push(json!("the reliefs (round, of the thickness)"));
    let mut sheet = json!({"kind": "face", "operation": "NewBodyFeatureOperation",
        "profile": profile, "_f3d_profile_loops": loops, "thickness": cm(thickness),
        "rules": {"name": "Sheet-Metal", "thickness": cm(thickness),
            "bend_radius": cm(thickness), "k_factor": {"value": k_factor.unwrap_or(0.5)},
            "bend_relief": relief, "corner_relief": relief, "inferred": inferred}});
    match side {
        Side::Front => sheet["along_sketch_normal"] = json!(true),
        Side::Back => {
            sheet["direction"] = json!(frame.axis(2).map(|x| -x));
            sheet["side"] = json!(0);
        }
        Side::Both => {
            return Err("a plate on both sides of its sketch is not translated yet".to_owned());
        }
    }
    Ok(json!({"sheet": sheet}))
}

/// The thickest sheet a contour's twin walls are looked for at (m).
const MAX_THICKNESS: f64 = 0.02;

/// How far apart (m) offsets count as one: the import's geometric
/// tolerance (mitcad#224).
const TOLERANCE: f64 = 1e-5;

/// A plate's thickness (m) and side from the planar faces its feature
/// (`feature`) made on the stored bodies parallel to its sketch plane
/// (`frame`). Where the faces it alone names show one side only, those a
/// later feature made from its faces count too ([`made_from`]): a sketched
/// bend renames one side of the sheet that stays flat (mitcad#6212).
pub fn plate(feature: u32, frame: &Frame, stored: &[StoredFace]) -> Result<(f64, Side), String> {
    let n: V = frame.axis(2);
    let offsets_of = |mine: &dyn Fn(&StoredFace) -> bool| -> Vec<f64> {
        let mut offsets: Vec<f64> = stored
            .iter()
            .filter(|f| mine(f))
            .filter_map(|f| f.plane)
            .filter(|(_, normal)| dot(*normal, n).abs() > 1.0 - 1e-9)
            .map(|(p, _)| dot(sub3(p, frame.origin), n))
            .collect();
        offsets.sort_by(f64::total_cmp);
        offsets.dedup_by(|a, b| (*a - *b).abs() <= TOLERANCE);
        offsets
    };
    let mut offsets = offsets_of(&|f| names(f, &[feature]));
    if offsets.len() < 2 {
        offsets = offsets_of(&|f| names(f, &[feature]) || made_from(f, feature));
    }
    let [lo, hi] = offsets[..] else {
        return Err(
            "its faces on the stored bodies do not show a plate's two sides: its thickness is not read"
                .to_owned(),
        );
    };
    let thickness = hi - lo;
    if thickness <= TOLERANCE {
        return Err("its thickness is not read".to_owned());
    }
    let side = if lo.abs() <= TOLERANCE {
        Side::Front
    } else if hi.abs() <= TOLERANCE {
        Side::Back
    } else if (lo + hi).abs() <= TOLERANCE {
        Side::Both
    } else {
        return Err("its faces do not lie on its sketch plane: its side is not read".to_owned());
    };
    Ok((thickness, side))
}

/// A plate's sheet as a later sketched bend sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Plate {
    /// Its base flange's feature id (its faces' name).
    pub feature: u32,
    /// Its sketch's normal, and the sketch plane's offset along it (m).
    pub normal: V,
    pub plane: f64,
    /// Its two sides' offsets along the normal from the sketch plane (m).
    pub sides: (f64, f64),
    /// The sheet metal node's K-factor, where it was read.
    pub k_factor: Option<f64>,
}

impl Plate {
    /// The plate of a base flange (`feature`) on a sketch's plane; None for
    /// one on both sides of it, which is not translated.
    pub fn of(
        feature: u32,
        frame: &Frame,
        thickness: f64,
        side: Side,
        k_factor: Option<f64>,
    ) -> Option<Plate> {
        let normal = frame.axis(2);
        Some(Plate {
            feature,
            normal,
            plane: dot(frame.origin, normal),
            sides: match side {
                Side::Front => (0.0, thickness),
                Side::Back => (-thickness, 0.0),
                Side::Both => return None,
            },
            k_factor,
        })
    }
}

/// What a sketched bend's own nodes keep: its bends' feature ids, and its
/// bend's inside radius (m), angle (radians) and K-factor.
#[derive(Debug, Clone, PartialEq)]
pub struct SketchedBend {
    pub feature: u32,
    pub bends: Vec<u32>,
    pub radius: Option<f64>,
    pub angle: Option<f64>,
    pub k_factor: Option<f64>,
}

/// A sketched bend of a plate (`moSM3dBend_c`, mitcad#6212): the plate bent
/// along the one line drawn in its sketch (`s` on `frame`). Its radius,
/// angle and K-factor are the file's, held to the stored bodies: its
/// cylinders of that radius (and the thickness more) about one axis along
/// the line, the radius off the plate's side it turns towards, and the wall
/// it turned at that angle. Which side of the line stays is where the flat
/// sheet lies on the stored bodies. Where the bend lies against the line is
/// how far the line runs from the bend's first tangent line: half the
/// bend's developed length (`bend_line`), the setback to the outer or the
/// inner virtual sharp (`inside`, `outside`), or none (`edge`) *(the
/// reported part of 2006: 8.773 mm, half of the 17.546 mm its radius of 10
/// mm, 90 degrees, thickness of 1.5 mm and K-factor of 0.78 develop to; the
/// others follow from MitCad's Fold, no file seen has them)*. The sheet item
/// of a fold (`SCHEMA.md`, *Sheet metal*), `sketch` its sketch's reference.
pub fn sketched_bend(
    plate: &Plate,
    bend: &SketchedBend,
    s: &Sketch,
    frame: &Frame,
    sketch: Value,
    stored: &[StoredFace],
) -> Result<Value, String> {
    if bend.bends.len() != 1 {
        return Err("a sketched bend of several bends is not translated yet".to_owned());
    }
    let radius = bend
        .radius
        .filter(|r| *r > TOLERANCE)
        .ok_or("its bend's radius was not read")?;
    let angle = bend
        .angle
        .filter(|a| *a > 1e-9 && *a <= std::f64::consts::PI + 1e-12)
        .ok_or("its bend's angle was not read")?;
    let k = bend
        .k_factor
        .or(plate.k_factor)
        .ok_or("its bend's K-factor was not read")?;
    let n = plate.normal;
    let (lo, hi) = plate.sides;
    let t = hi - lo;
    // Its bend: cylinders of its radius about one axis along the sheet.
    if !bends_of_radius(&bend.bends, radius, t, stored) {
        return Err("no bend of its radius was seen on the stored bodies".to_owned());
    }
    let cylinders: Vec<super::faces::Cone> = stored
        .iter()
        .filter(|f| names(f, &bend.bends))
        .filter_map(|f| f.cone)
        .filter(|c| c.half_angle == 0.0)
        .collect();
    let first = cylinders
        .first()
        .ok_or("its bend was not seen on the stored bodies")?;
    let axis = super::faces::unit(first.axis).ok_or("its bend's axis was not read")?;
    let one_axis = cylinders.iter().all(|c| {
        let w = sub3(c.origin, first.origin);
        let along = dot(w, axis);
        let off = sub3(w, axis.map(|x| x * along));
        dot(c.axis, axis).abs() > 1.0 - 1e-9 && dot(off, off).sqrt() <= TOLERANCE
    });
    if !one_axis {
        return Err("its bend's faces on the stored bodies do not share one axis".to_owned());
    }
    // The side of the plate it turns towards: its axis lies its radius off.
    let height = dot(first.origin, n) - plate.plane;
    let turns = if dot(axis, n).abs() > 1e-9 {
        None
    } else if (height - hi - radius).abs() <= TOLERANCE {
        Some(n)
    } else if (lo - height - radius).abs() <= TOLERANCE {
        Some(n.map(|x| -x))
    } else {
        None
    }
    .ok_or("its bend does not start at the base flange's flat sheet")?;
    // The side that stays: where the flat sheet lies from the bend's first
    // tangent line, straight below its axis.
    let across = cross3(n, axis);
    let flat: Vec<f64> = stored
        .iter()
        .filter(|f| made_from(f, plate.feature))
        .filter(|f| {
            f.plane.is_some_and(|(p, normal)| {
                let at = dot(p, n) - plate.plane;
                dot(normal, n).abs() > 1.0 - 1e-9
                    && ((at - lo).abs() <= TOLERANCE || (at - hi).abs() <= TOLERANCE)
            })
        })
        .flat_map(|f| f.loops.iter().flatten())
        .map(|q| dot(sub3(*q, first.origin), across))
        .collect();
    if flat.is_empty() {
        return Err("the sheet beside its bend was not seen on the stored bodies".to_owned());
    }
    let moving = if flat.iter().all(|d| *d <= TOLERANCE) {
        across
    } else if flat.iter().all(|d| *d >= -TOLERANCE) {
        across.map(|x| -x)
    } else {
        return Err(
            "the flat sheet on the stored bodies lies on both sides of its bend: which side stays was not read"
                .to_owned(),
        );
    };
    // The wall it turned, at its angle: the inner side its radius from the
    // axis, the outer one the thickness more.
    let (sin, cos) = angle.sin_cos();
    let outward: V = std::array::from_fn(|i| moving[i] * sin - turns[i] * cos);
    let turned = stored
        .iter()
        .filter(|f| names(f, &[bend.feature]) || names(f, &bend.bends))
        .filter_map(|f| f.plane)
        .any(|(p, normal)| {
            let off = dot(sub3(p, first.origin), outward);
            dot(normal, outward).abs() > 1.0 - 1e-9
                && ((off - radius).abs() <= TOLERANCE || (off - radius - t).abs() <= TOLERANCE)
        });
    if !turned {
        return Err("the wall it turns was not seen at its angle on the stored bodies".to_owned());
    }
    // Its line: the one line drawn in its sketch, along the bend on one of
    // the plate's sides.
    let at = |p: usize| -> Option<V> {
        let q = s.points.get(p)?;
        Some(std::array::from_fn(|r| {
            frame.rotation[r][0] * q.x + frame.rotation[r][1] * q.y + frame.origin[r]
        }))
    };
    let drawn: Vec<&Curve> = s
        .curves
        .iter()
        .enumerate()
        .filter(|(k, _)| s.construction.get(*k) != Some(&true))
        .map(|(_, c)| c)
        .collect();
    let [Curve::Line { start, end }] = drawn[..] else {
        return Err("its sketch does not hold one bend line alone: not translated yet".to_owned());
    };
    let (Some(from), Some(to)) = (at(*start), at(*end)) else {
        return Err("its bend line was not read".to_owned());
    };
    let direction = super::faces::unit(sub3(to, from)).ok_or("its bend line has no length")?;
    if dot(direction, axis).abs() < 1.0 - 1e-9 {
        return Err("its bend on the stored bodies does not run along its line".to_owned());
    }
    let offset = dot(from, n) - plate.plane;
    if (offset - lo).abs() > TOLERANCE && (offset - hi).abs() > TOLERANCE {
        return Err("its line does not lie on the base flange's flat sheet".to_owned());
    }
    // Where the bend lies against the line.
    let from_tangent = dot(sub3(from, first.origin), moving);
    let sharp = (angle / 2.0).tan();
    let position = [
        ("bend_line", angle * (radius + k * t) / 2.0),
        ("inside", (radius + t) * sharp),
        ("outside", radius * sharp),
        ("edge", 0.0),
    ]
    .into_iter()
    .find(|(_, d)| (from_tangent - d).abs() <= TOLERANCE)
    .map(|(name, _)| name)
    .ok_or(
        "its bend on the stored bodies lies at another place against its line than a fold takes: its position was not read",
    )?;
    let param = |v: f64| json!({"kind": "parameter", "value": v * 100.0, "unit": "cm"});
    let mut sheet = json!({"kind": "fold", "sketch": sketch,
        "line": {"point": from.map(|x| x * 100.0), "direction": direction},
        "stays": moving.map(|x| -x), "turns": turns, "position": position,
        "angle": {"kind": "parameter", "value": angle, "unit": "rad"},
        "radius": param(radius)});
    // The bend's own K-factor where the sheet's is another.
    if plate.k_factor != Some(k) {
        sheet["k_factor"] = json!({"value": k});
    }
    Ok(json!({"sheet": sheet}))
}

/// The thickness (m) a span keeps as a double within the tolerance of the
/// one measured: the value the file gives, else None.
pub fn kept(span: &[u8], measured: f64) -> Option<f64> {
    (0..span.len().saturating_sub(7))
        .filter_map(|q| super::archive::f64_at(span, q))
        .find(|v| v.is_finite() && (v - measured).abs() <= TOLERANCE)
}

/// Whether a thickness makes a plate of a sketch's drawn curves: at most a
/// fifth of the smaller side of the box around their points (an extrusion
/// of a cross-section along its length is no plate).
pub fn thin(s: &Sketch, thickness: f64) -> bool {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for (k, c) in s.curves.iter().enumerate() {
        if s.construction.get(k) == Some(&true) {
            continue;
        }
        let points: Vec<usize> = match *c {
            Curve::Line { start, end } | Curve::Spline { start, end, .. } => vec![start, end],
            Curve::Arc { start, end, center } => vec![start, end, center],
            Curve::Circle { center, seam } => vec![center, seam],
        };
        for p in points.into_iter().filter_map(|i| s.points.get(i)) {
            lo = [lo[0].min(p.x), lo[1].min(p.y)];
            hi = [hi[0].max(p.x), hi[1].max(p.y)];
        }
    }
    let side = (hi[0] - lo[0]).min(hi[1] - lo[1]);
    side.is_finite() && thickness <= side / 5.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::sketch::Point;

    fn square(construction: bool) -> Sketch {
        let at = |x: f64, y: f64| Point { x, y };
        Sketch {
            points: vec![at(0.0, 0.0), at(0.01, 0.0), at(0.01, 0.01), at(0.0, 0.01)],
            curves: vec![
                Curve::Line { start: 0, end: 1 },
                Curve::Line { start: 1, end: 2 },
                Curve::Line { start: 2, end: 3 },
                Curve::Line { start: 3, end: 0 },
            ],
            construction: vec![false, false, false, construction],
            ..Sketch::default()
        }
    }

    /// A 10 mm square makes a plate 1.9 mm thick, not one 3 mm thick; a
    /// span keeps 2.5 mm as a double.
    #[test]
    fn a_plate_s_thickness_kept_and_thin() {
        assert!(thin(&square(false), 0.0019));
        assert!(!thin(&square(false), 0.003));
        let mut span = vec![0u8; 5];
        span.extend(0.0025f64.to_le_bytes());
        assert_eq!(kept(&span, 0.002_500_001), Some(0.0025));
        assert_eq!(kept(&span, 0.003), None);
    }

    /// A plate's sheet item: a new body's face, 2.5 mm (0.25 cm) thick,
    /// along the sketch's normal or against it (the normal turned); none on
    /// both sides.
    #[test]
    fn a_plate_s_sheet_item() {
        let frame = Frame {
            rotation: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            origin: [0.0, 0.0, 0.0],
        };
        let front = face_detail(
            json!([]),
            json!([]),
            &frame,
            0.0025,
            Side::Front,
            Some(0.78),
        )
        .unwrap();
        let sheet = &front["sheet"];
        assert_eq!(sheet["kind"], "face");
        assert_eq!(sheet["operation"], "NewBodyFeatureOperation");
        assert_eq!(sheet["along_sketch_normal"], true);
        assert!((sheet["rules"]["thickness"]["value"].as_f64().unwrap() - 0.25).abs() < 1e-12);
        assert_eq!(sheet["rules"]["k_factor"]["value"], 0.78);
        assert_eq!(sheet["rules"]["inferred"].as_array().unwrap().len(), 2);
        let back = face_detail(json!([]), json!([]), &frame, 0.0025, Side::Back, None).unwrap();
        // No K-factor read: 0.5, listed as not read.
        let rules = &back["sheet"]["rules"];
        assert_eq!(rules["k_factor"]["value"], 0.5);
        assert_eq!(rules["inferred"][1], "the K-factor (0.5)");
        assert_eq!(back["sheet"]["direction"], json!([-0.0, -0.0, -1.0]));
        assert!(face_detail(json!([]), json!([]), &frame, 0.0025, Side::Both, None).is_err());
    }

    /// A tab whose own top face lies 2 mm below its sketch plane is on its
    /// back: its item joins the sheet against the normal.
    #[test]
    fn a_tab_s_side() {
        let frame = Frame {
            rotation: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            origin: [0.0, 0.0, 0.0],
        };
        let faces = [face(50, -0.002, -1.0), face(50, 0.0, 1.0)];
        assert_eq!(tab_side(50, &frame, &faces).unwrap(), Side::Back);
        let item = tab_detail(json!([]), json!([]), &frame, Side::Back);
        assert_eq!(item["sheet"]["operation"], "JoinFeatureOperation");
        assert_eq!(item["sheet"]["direction"], json!([-0.0, -0.0, -1.0]));
        assert!(tab_side(51, &frame, &faces).is_err());
    }

    fn wall(feature: i64, point: [f64; 3], normal: [f64; 3]) -> StoredFace {
        StoredFace {
            ids: vec![vec![52, feature, 1, 0, 1]],
            plane: Some((point, normal)),
            ..StoredFace::default()
        }
    }

    /// An L of two lines (50 mm along x, then 50 mm along y) whose walls
    /// on the stored bodies lie on the lines and 2 mm to their left, its
    /// ends at 0 and 30 mm along the normal: the chain is both lines from
    /// the free end, the material on the left, 2 mm thick, 30 mm wide;
    /// its sheet item a contour of `c0`, `c1`, one way. A third line with
    /// no wall is no part of it.
    #[test]
    fn a_contour_from_its_walls() {
        let at = |x: f64, y: f64| Point { x, y };
        let s = Sketch {
            points: vec![at(0.0, 0.0), at(0.05, 0.0), at(0.05, 0.05), at(0.0, 0.05)],
            curves: vec![
                Curve::Line { start: 0, end: 1 },
                Curve::Line { start: 1, end: 2 },
                Curve::Line { start: 2, end: 3 },
            ],
            construction: vec![false; 3],
            ..Sketch::default()
        };
        let frame = Frame {
            rotation: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            origin: [0.0, 0.0, 0.0],
        };
        let stored = [
            wall(60, [0.01, 0.0, 0.01], [0.0, -1.0, 0.0]),
            wall(60, [0.01, 0.002, 0.01], [0.0, 1.0, 0.0]),
            wall(60, [0.05, 0.01, 0.01], [1.0, 0.0, 0.0]),
            wall(60, [0.048, 0.01, 0.01], [-1.0, 0.0, 0.0]),
            wall(60, [0.01, 0.001, 0.0], [0.0, 0.0, -1.0]),
            wall(60, [0.01, 0.001, 0.03], [0.0, 0.0, 1.0]),
        ];
        let c = contour(&s, &frame, 60, &stored).unwrap();
        assert_eq!(c.curves, [0, 1]);
        assert!(c.left);
        assert!((c.thickness - 0.002).abs() < 1e-12);
        assert!((c.width.0).abs() < 1e-12 && (c.width.1 - 0.03).abs() < 1e-12);
        assert!(c.arcs.is_empty() && !c.width_from_body);
        let item = contour_detail(json!([]), &c, Some(0.003), Some(0.38)).unwrap();
        let sheet = &item["sheet"];
        assert_eq!(sheet["kind"], "contour");
        assert_eq!(sheet["curves"], json!(["c0", "c1"]));
        assert_eq!(sheet["side"], "left");
        assert_eq!(sheet["width_type"], "one");
        assert!((sheet["width"]["value"].as_f64().unwrap() - 3.0).abs() < 1e-12);
        assert_eq!(sheet["rules"]["k_factor"]["value"], 0.38);
        assert!(contour(&s, &frame, 61, &stored).is_err());
    }

    /// mitcad#5489: a line 20 mm along x, a quarter arc of radius 100 mm
    /// turning towards -y (its centre at (20, -100) mm), a line on along
    /// -y; their walls (the lines') and the material below the first line
    /// (right of travel), 2 mm thick, the arc's centre on that side: the
    /// chain is the lines and the arc between them, listed in order (the
    /// arc drawn the other way), its bend's inside radius 98 mm.
    #[test]
    fn a_contour_with_an_arc_between_its_lines() {
        let at = |x: f64, y: f64| Point { x, y };
        let s = Sketch {
            points: vec![
                at(0.0, 0.0),
                at(0.02, 0.0),
                at(0.02, -0.1),
                at(0.12, -0.1),
                at(0.12, -0.15),
            ],
            curves: vec![
                Curve::Line { start: 0, end: 1 },
                Curve::Line { start: 3, end: 4 },
                Curve::Arc {
                    start: 3,
                    end: 1,
                    center: 2,
                },
            ],
            construction: vec![false; 3],
            ..Sketch::default()
        };
        let frame = Frame {
            rotation: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            origin: [0.0, 0.0, 0.0],
        };
        let stored = [
            wall(60, [0.01, 0.0, 0.01], [0.0, 1.0, 0.0]),
            wall(60, [0.01, -0.002, 0.01], [0.0, -1.0, 0.0]),
            wall(60, [0.12, -0.12, 0.01], [1.0, 0.0, 0.0]),
            wall(60, [0.118, -0.12, 0.01], [-1.0, 0.0, 0.0]),
            wall(60, [0.01, -0.001, -0.02], [0.0, 0.0, -1.0]),
            wall(60, [0.01, -0.001, 0.02], [0.0, 0.0, 1.0]),
        ];
        let c = contour(&s, &frame, 60, &stored).unwrap();
        assert_eq!(c.curves, [0, 2, 1]);
        assert_eq!(c.lines(), 2);
        assert!(!c.left);
        assert!((c.thickness - 0.002).abs() < 1e-12);
        assert_eq!(c.arcs.len(), 1);
        assert!((c.arcs[0] - 0.098).abs() < 1e-12, "{:?}", c.arcs);
        assert!(!c.width_from_body);
        let item = contour_detail(json!([]), &c, Some(0.098), None).unwrap();
        assert_eq!(item["sheet"]["curves"], json!(["c0", "c2", "c1"]));
        assert_eq!(item["sheet"]["width_type"], "symmetric");
        // The material on the other side of travel: the arc's centre on
        // the far side, the arc the bend's inside, 100 mm.
        let mut above = stored.clone();
        above[1] = wall(60, [0.01, 0.002, 0.01], [0.0, 1.0, 0.0]);
        above[3] = wall(60, [0.122, -0.12, 0.01], [1.0, 0.0, 0.0]);
        let c = contour(&s, &frame, 60, &above).unwrap();
        assert!(c.left);
        assert!((c.arcs[0] - 0.1).abs() < 1e-12, "{:?}", c.arcs);
    }

    /// mitcad#5489: a base flange of one line whose faces at the ends of
    /// its width later cuts took: its width is the stored bodies' extent
    /// along the normal (from -16 to 16 mm, symmetric), for the caller to
    /// hold to a width the file keeps; its item takes the thickness for the
    /// radius of the bend it does not have.
    #[test]
    fn a_contour_of_one_line_whose_width_the_body_shows() {
        let at = |x: f64, y: f64| Point { x, y };
        let s = Sketch {
            points: vec![at(0.0, 0.0), at(0.06, 0.0)],
            curves: vec![Curve::Line { start: 0, end: 1 }],
            construction: vec![false],
            ..Sketch::default()
        };
        let frame = Frame {
            rotation: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            origin: [0.0, 0.0, 0.0],
        };
        let side = |z: f64| StoredFace {
            ids: vec![vec![52, 70, 1, 0, 1]],
            plane: Some(([0.03, -0.001, z], [0.0, 0.0, z.signum()])),
            loops: vec![vec![
                [0.0, 0.0, z],
                [0.06, 0.0, z],
                [0.06, -0.002, z],
                [0.0, -0.002, z],
            ]],
            ..StoredFace::default()
        };
        let stored = [
            wall(60, [0.03, 0.0, 0.0], [0.0, 1.0, 0.0]),
            wall(60, [0.03, -0.002, 0.0], [0.0, -1.0, 0.0]),
            side(-0.016),
            side(0.016),
        ];
        let c = contour(&s, &frame, 60, &stored).unwrap();
        assert_eq!(c.curves, [0]);
        assert_eq!(c.lines(), 1);
        assert!(c.width_from_body);
        assert!((c.width.0 + 0.016).abs() < 1e-12 && (c.width.1 - 0.016).abs() < 1e-12);
        let item = contour_detail(json!([]), &c, None, Some(0.5)).unwrap();
        let sheet = &item["sheet"];
        assert_eq!(sheet["width_type"], "symmetric");
        assert!((sheet["width"]["value"].as_f64().unwrap() - 3.2).abs() < 1e-12);
        assert!((sheet["radius"]["value"].as_f64().unwrap() - 0.2).abs() < 1e-12);
        let inferred = sheet["rules"]["inferred"].to_string();
        assert!(inferred.contains("the sheet has no bend"), "{inferred}");
    }

    /// A wall from (0, 0) to (0, 50 mm) in the sketch (material 2 mm to
    /// its right, +x, 30 mm wide along z), and an edge flange at its end
    /// (y = 50 mm) turned away from the material (towards -x): its bend
    /// about an axis along z, inside radius 3 mm; its wall's surfaces at
    /// y = 50 and 48 mm (flush, the material inside); its far end at
    /// x = -35 mm. Its item: a flange on the chain surface's edge at the
    /// end, 37 mm long to the outer virtual sharp (from x = 2 mm), radius
    /// 3 mm, 90 degrees.
    #[test]
    fn an_edge_flange_on_a_contour_s_end() {
        let base = Base {
            normal: [0.0, 0.0, 1.0],
            points: vec![[0.0, 0.0, 0.0], [0.0, 0.05, 0.0]],
            left: false,
            thickness: 0.002,
            width: (0.0, 0.03),
            plane: 0.0,
            feature: 60,
        };
        let cyl = |r: f64| StoredFace {
            ids: vec![vec![52, 81, 1, 0, 1]],
            cone: Some(super::super::faces::Cone {
                origin: [-0.003, 0.045, 0.0],
                axis: [0.0, 0.0, 1.0],
                radius: r,
                half_angle: 0.0,
                material_inside: false,
            }),
            ..StoredFace::default()
        };
        let stored = [
            cyl(0.003),
            cyl(0.005),
            wall(80, [-0.02, 0.05, 0.01], [0.0, 1.0, 0.0]),
            wall(80, [-0.02, 0.048, 0.01], [0.0, -1.0, 0.0]),
            wall(80, [-0.035, 0.049, 0.01], [-1.0, 0.0, 0.0]),
            wall(80, [-0.02, 0.049, 0.0], [0.0, 0.0, -1.0]),
            wall(80, [-0.02, 0.049, 0.03], [0.0, 0.0, 1.0]),
        ];
        let kept = |v: f64| (v - 0.003).abs() < 1e-9 || (v - 0.037).abs() < 1e-9;
        let item = edge_flange(&base, 80, &[81], &stored, &kept).unwrap();
        let sheet = &item["sheet"];
        assert_eq!(sheet["kind"], "flange");
        assert_eq!(sheet["position"], "inside");
        assert_eq!(sheet["length_mode"], "outer");
        assert!((sheet["length"]["value"].as_f64().unwrap() - 3.7).abs() < 1e-9);
        assert!((sheet["radius"]["value"].as_f64().unwrap() - 0.3).abs() < 1e-9);
        let near = |v: &Value, want: [f64; 3]| {
            (0..3).all(|i| (v[i].as_f64().unwrap() - want[i]).abs() < 1e-9)
        };
        assert!(near(&sheet["edge"]["start_point"], [0.0, 5.0, 0.0]));
        assert!(near(&sheet["edge"]["end_point"], [0.0, 5.0, 3.0]));
        // Along its edge from z = 5 to 20 mm, the base flange's end face
        // flush beside it from z = 0 to 30 mm: widths of 10 mm towards the
        // start and 5 mm towards the end from the edge's middle (15 mm).
        let mut part = stored.to_vec();
        part[5] = wall(80, [-0.02, 0.049, 0.005], [0.0, 0.0, -1.0]);
        part[6] = wall(80, [-0.02, 0.049, 0.02], [0.0, 0.0, 1.0]);
        let mut end_face = wall(60, [0.001, 0.05, 0.015], [0.0, 1.0, 0.0]);
        end_face.loops = vec![vec![
            [0.0, 0.05, 0.0],
            [0.002, 0.05, 0.0],
            [0.002, 0.05, 0.03],
            [0.0, 0.05, 0.03],
        ]];
        let mut with_end = part.clone();
        with_end.push(end_face);
        let item = edge_flange(&base, 80, &[81], &with_end, &kept).unwrap();
        let widths = &item["sheet"]["widths"];
        assert_eq!(widths[0]["role"], "EdgeWidth_1");
        assert!((widths[0]["parameter"]["value"].as_f64().unwrap() - 1.0).abs() < 1e-9);
        assert!((widths[1]["parameter"]["value"].as_f64().unwrap() - 0.5).abs() < 1e-9);
        // No end face beside it (an earlier cut took the rest of the edge):
        // the edge is the flange's own extent, the whole of it.
        let item = edge_flange(&base, 80, &[81], &part, &kept).unwrap();
        assert!(item["sheet"].get("widths").is_none());
        assert!(near(&item["sheet"]["edge"]["start_point"], [0.0, 5.0, 0.5]));
        assert!(near(&item["sheet"]["edge"]["end_point"], [0.0, 5.0, 2.0]));
        let none = |_: f64| false;
        assert!(edge_flange(&base, 80, &[81], &stored, &none).is_err());
    }

    /// A bracket's top wall (the chain's line from x = -71.2 to 71.2 mm at
    /// y = 118.8 mm, the material below it, 1.2 mm thick, 120 mm wide
    /// along z from -60 to 60 mm) and a lip on its side edge at z = -60 mm
    /// (mitcad#4797, the reported part's): its bend about an axis along x
    /// at y = 116.1, z = -60 mm (inside radius 1.5 mm, bent from the end),
    /// its wall's surfaces at z = -61.5 and -62.7 mm, its far end at
    /// y = 108.8 mm, its sides at x = -67.3 and 67.3 mm, the top wall's
    /// lower surface along the end over the same extent. Its item: a
    /// flange at position `adjacent` on the lower surface's edge at the
    /// end, 10 mm long to the outer virtual sharp, radius 1.5 mm, along the
    /// whole edge.
    #[test]
    fn an_edge_flange_on_a_wall_s_side_edge() {
        let base = Base {
            normal: [0.0, 0.0, 1.0],
            points: vec![
                [-0.0712, 0.1188, 0.0],
                [0.0712, 0.1188, 0.0],
                [0.0712, 0.0, 0.0],
            ],
            left: false,
            thickness: 0.0012,
            width: (-0.06, 0.06),
            plane: 0.0,
            feature: 67,
        };
        let cyl = |r: f64| StoredFace {
            ids: vec![vec![52, 133, 1, 0, 1]],
            cone: Some(super::super::faces::Cone {
                origin: [0.0673, 0.1161, -0.06],
                axis: [1.0, 0.0, 0.0],
                radius: r,
                half_angle: 0.0,
                material_inside: false,
            }),
            ..StoredFace::default()
        };
        let mut lower = wall(67, [0.0, 0.1176, 0.0], [0.0, -1.0, 0.0]);
        lower.loops = vec![vec![
            [-0.0673, 0.1176, -0.06],
            [0.0673, 0.1176, -0.06],
            [0.0673, 0.1176, 0.06],
            [-0.0673, 0.1176, 0.06],
        ]];
        let stored = [
            cyl(0.0015),
            cyl(0.0027),
            wall(127, [0.0, 0.112, -0.0615], [0.0, 0.0, 1.0]),
            wall(127, [0.0, 0.112, -0.0627], [0.0, 0.0, -1.0]),
            wall(127, [0.0, 0.1088, -0.062], [0.0, -1.0, 0.0]),
            wall(127, [-0.0673, 0.112, -0.062], [-1.0, 0.0, 0.0]),
            wall(127, [0.0673, 0.112, -0.062], [1.0, 0.0, 0.0]),
            lower,
        ];
        let kept = |v: f64| (v - 0.0015).abs() < 1e-9 || (v - 0.01).abs() < 1e-9;
        let item = edge_flange(&base, 127, &[133], &stored, &kept).unwrap();
        let sheet = &item["sheet"];
        assert_eq!(sheet["kind"], "flange");
        assert_eq!(sheet["position"], "adjacent");
        assert_eq!(sheet["length_mode"], "outer");
        assert!((sheet["length"]["value"].as_f64().unwrap() - 1.0).abs() < 1e-9);
        assert!((sheet["radius"]["value"].as_f64().unwrap() - 0.15).abs() < 1e-9);
        assert!(sheet.get("widths").is_none());
        let near = |v: &Value, want: [f64; 3]| {
            (0..3).all(|i| (v[i].as_f64().unwrap() - want[i]).abs() < 1e-9)
        };
        assert!(near(&sheet["edge"]["start_point"], [-6.73, 11.76, -6.0]));
        assert!(near(&sheet["edge"]["end_point"], [6.73, 11.76, -6.0]));
        // Its length no value the file keeps: not read.
        let radius_only = |v: f64| (v - 0.0015).abs() < 1e-9;
        assert!(edge_flange(&base, 127, &[133], &stored, &radius_only).is_err());
        // On no line of the chain (the wall 5 mm lower): not read.
        let mut lower_wall = base.clone();
        lower_wall.points = vec![[-0.0712, 0.1138, 0.0], [0.0712, 0.1138, 0.0]];
        assert!(edge_flange(&lower_wall, 127, &[133], &stored, &kept).is_err());
    }

    /// A bend's cylinders of 3 mm inside and 5 mm outside (2 mm sheet).
    #[test]
    fn bends_of_a_radius() {
        let cyl = |r: f64| StoredFace {
            ids: vec![vec![52, 70, 1, 0, 1]],
            cone: Some(super::super::faces::Cone {
                origin: [0.0; 3],
                axis: [0.0, 0.0, 1.0],
                radius: r,
                half_angle: 0.0,
                material_inside: false,
            }),
            ..StoredFace::default()
        };
        let faces = [cyl(0.003), cyl(0.005)];
        assert!(bends_of_radius(&[70], 0.003, 0.002, &faces));
        assert!(!bends_of_radius(&[70], 0.004, 0.002, &faces));
        assert!(!bends_of_radius(&[71], 0.003, 0.002, &faces));
    }

    /// A square closes; with one side construction geometry it is open.
    #[test]
    fn a_closed_profile() {
        assert!(closed(&square(false)));
        assert!(!closed(&square(true)));
        assert!(!closed(&Sketch::default()));
    }

    fn face(feature: i64, z: f64, nz: f64) -> StoredFace {
        StoredFace {
            ids: vec![vec![52, feature, 1, 0, 1]],
            plane: Some(([0.0, 0.0, z], [0.0, 0.0, nz])),
            ..StoredFace::default()
        }
    }

    /// A plate's two sides at 0 and -2.5 mm along its sketch's normal +z:
    /// 2.5 mm thick, against the normal; at +-1 mm both ways; another
    /// feature's faces do not count, nor do faces across the sketch.
    #[test]
    fn a_plate_s_thickness_and_side() {
        let frame = Frame {
            rotation: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            origin: [0.0, 0.0, 0.0],
        };
        let mut side = StoredFace {
            ids: vec![vec![52, 40, 1, 0, 3]],
            plane: Some(([0.0, 0.0, 0.0], [1.0, 0.0, 0.0])),
            ..StoredFace::default()
        };
        side.loops = Vec::new();
        let back = [
            face(40, 0.0, 1.0),
            face(40, -0.0025, -1.0),
            side,
            face(41, 0.003, 1.0),
        ];
        let (t, s) = plate(40, &frame, &back).unwrap();
        assert!((t - 0.0025).abs() < 1e-12);
        assert_eq!(s, Side::Back);
        let both = [face(40, 0.001, 1.0), face(40, -0.001, -1.0)];
        assert_eq!(plate(40, &frame, &both).unwrap().1, Side::Both);
        assert!(plate(40, &frame, &[face(40, 0.0, 1.0)]).is_err());
    }

    /// The faces a sketched bend (67, its bend 69) leaves of a plate 100 x
    /// 20 mm and 1.5 mm thick (its flange 33), bent up 90 degrees with a
    /// radius of 10 mm along the line from (30, 20) to (40, 0) mm on its
    /// top, as the reported part of 2006 keeps them: one side of the flat
    /// sheet and the wall renamed by the bend, the flange's name after its
    /// own.
    fn bent_plate() -> Vec<StoredFace> {
        let c = 1.0 / 5.0_f64.sqrt();
        let across = [2.0 * c, c, 0.0];
        // The first tangent line's ends: half the developed length (K 0.78)
        // before the line.
        let back = std::f64::consts::FRAC_PI_4 * (0.010 + 0.78 * 0.0015) / across[0];
        let (p, q) = ([0.030 - back, 0.02], [0.040 - back, 0.0]);
        let flat = |ids: Vec<i64>, z: f64, nz: f64| StoredFace {
            ids: vec![ids],
            plane: Some(([0.0, 0.02, z], [0.0, 0.0, nz])),
            loops: vec![vec![
                [p[0], p[1], z],
                [0.0, 0.02, z],
                [0.0, 0.0, z],
                [q[0], q[1], z],
            ]],
            ..StoredFace::default()
        };
        let axis = [q[0], q[1], 0.0115];
        let wall = |place: i64, off: f64| StoredFace {
            ids: vec![vec![55, 67, 9, 0, 40, 33, 8, 0, place, 0]],
            plane: Some((
                std::array::from_fn(|i| axis[i] + across[i] * off),
                if place == 0 {
                    across
                } else {
                    across.map(|x| -x)
                },
            )),
            ..StoredFace::default()
        };
        let round = |place: i64, radius: f64| StoredFace {
            ids: vec![vec![48, 69, 9, 0, place, 0]],
            cone: Some(super::super::faces::Cone {
                origin: axis,
                axis: [-c, 2.0 * c, 0.0],
                radius,
                half_angle: 0.0,
                material_inside: place == 1,
            }),
            ..StoredFace::default()
        };
        vec![
            flat(vec![40, 33, 8, 0, 1, 0], 0.0015, 1.0),
            flat(vec![55, 67, 9, 0, 40, 33, 8, 0, 0, 0], 0.0, -1.0),
            wall(0, 0.0115),
            wall(1, 0.010),
            round(0, 0.010),
            round(1, 0.0115),
        ]
    }

    const TOP_VIEW: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

    /// The bend line's sketch on the plate's top, beside a construction
    /// line.
    fn bend_line() -> (Sketch, Frame) {
        let at = |x: f64, y: f64| Point { x, y };
        let sketch = Sketch {
            points: vec![at(0.030, 0.02), at(0.040, 0.0), at(0.0, 0.0), at(0.1, 0.0)],
            curves: vec![
                Curve::Line { start: 0, end: 1 },
                Curve::Line { start: 2, end: 3 },
            ],
            construction: vec![false, true],
            ..Sketch::default()
        };
        let frame = Frame {
            rotation: TOP_VIEW,
            origin: [0.0, 0.0, 0.0015],
        };
        (sketch, frame)
    }

    fn base_plate() -> Plate {
        let frame = Frame {
            rotation: TOP_VIEW,
            origin: [0.0; 3],
        };
        let (thickness, side) = plate(33, &frame, &bent_plate()).unwrap();
        assert!((thickness - 0.0015).abs() < 1e-12);
        assert_eq!(side, Side::Front);
        Plate::of(33, &frame, thickness, side, Some(0.78)).unwrap()
    }

    fn right_angle() -> SketchedBend {
        SketchedBend {
            feature: 67,
            bends: vec![69],
            radius: Some(0.010),
            angle: Some(std::f64::consts::FRAC_PI_2),
            k_factor: Some(0.78),
        }
    }

    /// A plate whose one side a sketched bend renamed shows both sides by
    /// the flange's name after the bend's (mitcad#6212: its thickness was
    /// not read), and the bend is a fold centred on its line: the side
    /// towards the origin stays, the other turns up; no K-factor of its own
    /// where the sheet's is the same.
    #[test]
    fn a_sketched_bend_of_a_plate() {
        let base = base_plate();
        let (sketch, frame) = bend_line();
        let fold = |bend: &SketchedBend, stored: &[StoredFace]| {
            sketched_bend(&base, bend, &sketch, &frame, json!({"name": "s"}), stored)
        };
        let item = fold(&right_angle(), &bent_plate()).unwrap();
        let sheet = &item["sheet"];
        assert_eq!(sheet["kind"], "fold");
        assert_eq!(sheet["position"], "bend_line");
        assert_eq!(sheet["turns"], json!([0.0, 0.0, 1.0]));
        assert!(sheet["stays"][0].as_f64().unwrap() < -0.89, "{sheet:#}");
        assert!(sheet["stays"][1].as_f64().unwrap() < -0.44, "{sheet:#}");
        assert!((sheet["radius"]["value"].as_f64().unwrap() - 1.0).abs() < 1e-12);
        assert_eq!(sheet["angle"]["value"], std::f64::consts::FRAC_PI_2);
        assert!(sheet.get("k_factor").is_none(), "{sheet:#}");
        // The sheet's K-factor not read: the bend's own goes with it.
        let plain = Plate {
            k_factor: None,
            ..base.clone()
        };
        let own = sketched_bend(
            &plain,
            &right_angle(),
            &sketch,
            &frame,
            json!({"name": "s"}),
            &bent_plate(),
        )
        .unwrap();
        assert_eq!(own["sheet"]["k_factor"]["value"], 0.78);
    }

    /// What the stored bodies do not show is not translated: another
    /// radius, another angle than the wall's, a K-factor the bend's place
    /// does not fit, a value not read, no wall, a second bend line.
    #[test]
    fn a_sketched_bend_the_stored_bodies_do_not_show() {
        let base = base_plate();
        let (sketch, frame) = bend_line();
        let fold = |bend: SketchedBend, stored: &[StoredFace], s: &Sketch| {
            sketched_bend(&base, &bend, s, &frame, json!({}), stored)
        };
        let faces = bent_plate();
        let of = |change: &dyn Fn(&mut SketchedBend)| {
            let mut bend = right_angle();
            change(&mut bend);
            bend
        };
        assert!(fold(of(&|_| ()), &faces, &sketch).is_ok());
        assert!(fold(of(&|b| b.radius = Some(0.008)), &faces, &sketch).is_err());
        assert!(fold(of(&|b| b.angle = Some(1.0)), &faces, &sketch).is_err());
        assert!(fold(of(&|b| b.k_factor = Some(0.5)), &faces, &sketch).is_err());
        assert!(fold(of(&|b| b.angle = None), &faces, &sketch).is_err());
        assert!(fold(of(&|b| b.bends.push(70)), &faces, &sketch).is_err());
        assert!(fold(right_angle(), &faces[..2], &sketch).is_err());
        let mut two = sketch.clone();
        two.construction = vec![false, false];
        assert!(fold(right_angle(), &faces, &two).is_err());
    }
}
