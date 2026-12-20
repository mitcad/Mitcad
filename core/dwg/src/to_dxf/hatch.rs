// SPDX-License-Identifier: MIT
//! A hatch (the specification's HATCH) as DXF's groups, in the order DXF
//! writes them: its plane, pattern name, fill and associativity, the
//! boundary loops (polylines with bulges, or edges: lines, arcs, elliptic
//! arcs, splines) with their source objects, the style and pattern with its
//! lines, the pixel size, the seed points, then the gradient. Angles are
//! stored in radians and written in degrees; a clockwise edge's angles are
//! stored as DXF writes them.

use crate::{DwgError, Version};

use super::entities::count;
use super::frame::Obj;
use super::{Cx, G, Item};

/// A gradient's groups, read first and written last.
fn gradient(o: &mut Obj) -> Result<G, DwgError> {
    let mut g = G::default();
    let d = &mut o.data;
    let on = d.bl()?;
    let reserved = d.bl()?;
    let angle = d.bd()?;
    let shift = d.bd()?;
    let one_color = d.bl()?;
    let tint = d.bd()?;
    let n = d.bl()?;
    let n = count(o, n, 4)?;
    let mut colors = G::default();
    for _ in 0..n {
        let d = &mut o.data;
        let value = d.bd()?;
        d.bs()?;
        let rgb = d.bl()? as u32;
        d.rc()?;
        colors.r(463, value);
        colors.i(63, 256);
        colors.i(421, i64::from(rgb & 0xff_ffff));
    }
    let name = o.text()?;
    g.i(450, i64::from(on));
    g.i(451, i64::from(reserved));
    g.i(452, i64::from(one_color));
    g.i(453, n as i64);
    g.extend(colors);
    g.r(460, angle);
    g.r(461, shift);
    g.r(462, tint);
    g.s(470, name);
    Ok(g)
}

/// A loop's edges (`72` types 1 to 4).
fn edges(o: &mut Obj, g: &mut G) -> Result<(), DwgError> {
    let v = o.v;
    let n = o.data.bl()?;
    let n = count(o, n, 8)?;
    g.i(93, n as i64);
    for _ in 0..n {
        let kind = o.data.rc()?;
        g.i(72, i64::from(kind));
        let d = &mut o.data;
        match kind {
            1 => {
                g.p2(10, d.rd2()?);
                g.p2(11, d.rd2()?);
            }
            2 => {
                g.p2(10, d.rd2()?);
                g.r(40, d.bd()?);
                g.deg(50, d.bd()?);
                g.deg(51, d.bd()?);
                g.i(73, i64::from(d.bit()?));
            }
            3 => {
                g.p2(10, d.rd2()?);
                g.p2(11, d.rd2()?);
                g.r(40, d.bd()?);
                g.deg(50, d.bd()?);
                g.deg(51, d.bd()?);
                g.i(73, i64::from(d.bit()?));
            }
            4 => {
                let degree = d.bl()?;
                let rational = d.bit()?;
                let periodic = d.bit()?;
                let knots = d.bl()?;
                let controls = d.bl()?;
                let knots = count(o, knots, 2)?;
                let controls = count(o, controls, 8)?;
                g.i(94, i64::from(degree));
                g.i(73, i64::from(rational));
                g.i(74, i64::from(periodic));
                g.i(95, knots as i64);
                g.i(96, controls as i64);
                for _ in 0..knots {
                    let k = o.data.bd()?;
                    g.r(40, k);
                }
                for _ in 0..controls {
                    let p = o.data.rd2()?;
                    g.p2(10, p);
                    if rational {
                        let w = o.data.bd()?;
                        g.r(42, w);
                    }
                }
                if v >= Version::R2010 {
                    let fit = o.data.bl()?;
                    let fit = count(o, fit, 8)?;
                    if fit > 0 {
                        g.i(97, fit as i64);
                        for _ in 0..fit {
                            let p = o.data.rd2()?;
                            g.p2(11, p);
                        }
                        let start = o.data.rd2()?;
                        let end = o.data.rd2()?;
                        g.p2(12, start);
                        g.p2(13, end);
                    }
                }
            }
            other => {
                return Err(DwgError::Corrupt(format!(
                    "a hatch edge of the type {other}"
                )));
            }
        }
    }
    Ok(())
}

pub(super) fn hatch(o: &mut Obj, item: &mut Item, cx: &mut Cx) -> Result<(), DwgError> {
    let v = o.v;
    let gradient = if v >= Version::R2004 {
        Some(gradient(o)?)
    } else {
        None
    };
    let d = &mut o.data;
    let elevation = d.bd()?;
    let extrusion = d.bd3()?;
    let name = o.text()?;
    let d = &mut o.data;
    let solid = d.bit()?;
    let associative = d.bit()?;
    let paths = d.bl()?;
    let paths = count(o, paths, 8)?;
    let mut g = G::default();
    g.s(100, "AcDbHatch");
    g.p3(10, [0.0, 0.0, elevation]);
    g.p3(210, extrusion);
    g.s(2, name);
    g.i(70, i64::from(solid));
    g.i(71, i64::from(associative));
    g.i(91, paths as i64);
    let mut derived = false;
    let mut sources_per_path = Vec::with_capacity(paths.min(1024));
    for _ in 0..paths {
        let flags = o.data.bl()?;
        derived |= flags & 4 != 0;
        g.i(92, i64::from(flags));
        if flags & 2 == 0 {
            edges(o, &mut g)?;
        } else {
            let d = &mut o.data;
            let bulges = d.bit()?;
            let closed = d.bit()?;
            let n = d.bl()?;
            let n = count(o, n, 4)?;
            g.i(72, i64::from(bulges));
            g.i(73, i64::from(closed));
            g.i(93, n as i64);
            for _ in 0..n {
                let p = o.data.rd2()?;
                g.p2(10, p);
                if bulges {
                    let b = o.data.bd()?;
                    g.r(42, b);
                }
            }
        }
        let sources = o.data.bl()?;
        let sources = count(o, sources, 1)?;
        sources_per_path.push(sources);
        // The sources' handles come from the handle stream, at the end.
        g.i(97, sources as i64);
        g.s(330, "\u{0}");
    }
    let d = &mut o.data;
    let style = d.bs()?;
    let pattern_type = d.bs()?;
    let mut pattern = G::default();
    if !solid {
        let angle = d.bd()?;
        let scale = d.bd()?;
        let double = d.bit()?;
        let lines = d.bs()?;
        let lines = count(o, i32::from(lines), 6)?;
        pattern.deg(52, angle);
        pattern.r(41, scale);
        pattern.i(77, i64::from(double));
        pattern.i(78, lines as i64);
        for _ in 0..lines {
            let d = &mut o.data;
            pattern.deg(53, d.bd()?);
            let base = d.bd2()?;
            let offset = d.bd2()?;
            pattern.r(43, base[0]);
            pattern.r(44, base[1]);
            pattern.r(45, offset[0]);
            pattern.r(46, offset[1]);
            let dashes = d.bs()?;
            let dashes = count(o, i32::from(dashes), 2)?;
            pattern.i(79, dashes as i64);
            for _ in 0..dashes {
                let x = o.data.bd()?;
                pattern.r(49, x);
            }
        }
    }
    if derived {
        let pixel = o.data.bd()?;
        pattern.r(47, pixel);
    }
    let seeds = o.data.bl()?;
    let seeds = count(o, seeds, 4)?;
    pattern.i(98, seeds as i64);
    for _ in 0..seeds {
        let p = o.data.rd2()?;
        pattern.p2(10, p);
    }
    // The loops' sources: each loop's place holders filled in order.
    let mut handles = Vec::new();
    for n in &sources_per_path {
        let mut list = Vec::with_capacity((*n).min(1024));
        for _ in 0..*n {
            list.push(o.h()?);
        }
        handles.push(list);
    }
    let mut out = G::default();
    let mut path = 0usize;
    for (code, value) in g.0 {
        if code == 330 {
            for h in handles.get(path).into_iter().flatten() {
                out.h(330, *h);
            }
            path += 1;
        } else {
            out.0.push((code, value));
        }
    }
    out.i(75, i64::from(style));
    out.i(76, i64::from(pattern_type));
    out.extend(pattern);
    if let Some(gradient) = gradient {
        out.extend(gradient);
    }
    cx.lifted(&[elevation]);
    item.body = out;
    Ok(())
}
