// SPDX-License-Identifier: MIT
//! Stock Contours on a Pocket (steps 4 and 5 of the 2D pocket
//! plan): the picked areas as regions open to the outside of the stock,
//! for the engine's clearing from the outside in
//! ([`engine::ops::pocket_outside`]). Kept apart from the Pocket so that
//! 2D adaptive clearing can take the same areas.
//!
//! Each picked area's outline is read against the setup's part: a
//! stretch the part rises beside (above the bottom, just outside it) is a
//! wall and kept; one where the part drops away is open. An area open all
//! round is the floor round bosses: all of those share one region, the
//! stock's far box with all their islands. An area with walls and open
//! stretches is an open pocket: each open stretch is replaced by its
//! ends run out to the far box (Extension Method) and the box
//! between them. An area with no open stretch is an ordinary pocket.
//! Only the islands the part stands in above the bottom are kept (a hole
//! going down is cut over); and nothing of the part may stand above the
//! bottom inside an open area but its islands, within the tool's reach.

use super::super::Document;
use crate::cam::ExtensionMethod;
use crate::cam::{CamSetup, engine};
use crate::exchange::MeshTolerance;
use crate::kernel::Kernel;
use mitcad_cam::geom::{Contour, Region, Vertex};

use super::{CAM_SURFACE_DEVIATION, SetupFrame};

/// An area to clear: its region, its floor's height, and whether it is
/// open (cleared from outside the stock in) or an ordinary pocket.
pub(super) struct Area {
    pub region: Region,
    pub z: f64,
    pub open: bool,
}

/// The setup's part as triangles in the work coordinates, within the
/// tool's reach of the stock.
struct Part {
    triangles: Vec<[[f64; 3]; 3]>,
}

impl Part {
    /// The highest the part is above `q`, if it is there at all.
    fn top_at(&self, q: [f64; 2]) -> Option<f64> {
        let mut top: Option<f64> = None;
        for [a, b, c] in &self.triangles {
            let d = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
            if d.abs() < 1e-12 {
                continue;
            }
            let u = ((q[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (q[1] - a[1])) / d;
            let v = ((b[0] - a[0]) * (q[1] - a[1]) - (q[0] - a[0]) * (b[1] - a[1])) / d;
            if u < -1e-9 || v < -1e-9 || u + v > 1.0 + 1e-9 {
                continue;
            }
            let z = a[2] + u * (b[2] - a[2]) + v * (c[2] - a[2]);
            top = Some(top.map_or(z, |t: f64| t.max(z)));
        }
        top
    }

    /// The part's corners above `bottom`, in the plane.
    fn standing(&self, bottom: f64) -> Vec<[f64; 2]> {
        self.triangles
            .iter()
            .flatten()
            .filter(|p| p[2] > bottom + 1e-4)
            .map(|p| [p[0], p[1]])
            .collect()
    }
}

/// Whether `q` is in or on the outline `c`.
fn on(c: &Contour, q: [f64; 2]) -> bool {
    c.contains(q) || c.distance_to(q) < 1e-3
}

impl<K: Kernel> Document<K> {
    /// The setup's part within `reach` of the stock's outline.
    fn stock_contours_part(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        reach: f64,
    ) -> Result<Part, String> {
        let (lo, hi) = (
            [sf.stock_min[0] - reach, sf.stock_min[1] - reach],
            [sf.stock_max[0] + reach, sf.stock_max[1] + reach],
        );
        let tolerance = MeshTolerance {
            deviation: CAM_SURFACE_DEVIATION,
            angle: 10.0_f64.to_radians(),
            face_triangles: 0,
            max_edge: 0.0,
        };
        let mut triangles = Vec::new();
        for (body, placement) in self.cam_setup_bodies(setup)? {
            let shape = self.body_shape(body).ok_or_else(|| {
                "A body the operation reads is not in the design at the timeline marker.".to_owned()
            })?;
            let mesh = self
                .kernel()
                .triangle_mesh(shape, &tolerance)
                .map_err(|_| "A body of the setup cannot be meshed.".to_owned())?;
            let work: Vec<[f64; 3]> = mesh
                .vertices
                .iter()
                .map(|p| sf.frame.to_work(placement.apply_point(*p)))
                .collect();
            for t in &mesh.triangles {
                let tri = t.map(|i| work[i as usize]);
                let out =
                    |k: usize| tri.iter().all(|p| p[k] < lo[k]) || tri.iter().all(|p| p[k] > hi[k]);
                if !(out(0) || out(1)) {
                    triangles.push(tri);
                }
            }
        }
        Ok(Part { triangles })
    }

    /// The areas a Pocket with Stock Contours clears (the module's
    /// comment): `bottom_of` gives the bottom of an area at a floor's
    /// height; `radius` is the tool's (and the Stock Offset). Each open
    /// chain of edges or sketch curves in `chains` is an open pocket: its
    /// stretches are walls, the way straight across between its ends the
    /// open side.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn stock_contours_areas(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        picked: &[(Region, f64)],
        chains: &[(Contour, f64)],
        bottom_of: &dyn Fn(f64) -> Result<f64, String>,
        radius: f64,
        method: ExtensionMethod,
    ) -> Result<Vec<Area>, String> {
        let stock = [
            [sf.stock_min[0], sf.stock_min[1]],
            [sf.stock_max[0], sf.stock_max[1]],
        ];
        let reach = 2.0 * radius + engine::ops::pocket_outside::OUTSIDE;
        let part = self.stock_contours_part(setup, sf, reach)?;
        let [flo, fhi] = engine::ops::pocket_outside::far_box(stock, radius);
        let far = Contour::rectangle(flo, fhi);
        let mut areas = Vec::new();
        let mut bosses: Vec<Contour> = Vec::new();
        let mut boss_floor: Option<(f64, f64)> = None;
        // The open chains closed across their ends; a closed outline picked
        // inside one is its island (a boss in the open pocket).
        let mut opened: Vec<(Contour, Vec<bool>, f64, Vec<Contour>)> = Vec::new();
        for (chain, z) in chains {
            let (outer, open) = open_chain_outline(chain)?;
            opened.push((outer, open, *z, Vec::new()));
        }
        let mut rest: Vec<&(Region, f64)> = Vec::new();
        for picked_area in picked {
            let inside = opened.iter_mut().find(|(outer, ..)| {
                picked_area
                    .0
                    .outer
                    .vertices
                    .iter()
                    .all(|v| outer.contains(v.pos()) && outer.distance_to(v.pos()) > 1e-6)
            });
            match inside {
                Some((.., islands)) => islands.push(picked_area.0.outer.clone()),
                None => rest.push(picked_area),
            }
        }
        for (region, z) in rest {
            let bottom = bottom_of(*z)?;
            let standing = part.standing(bottom);
            let islands: Vec<Contour> = region
                .islands
                .iter()
                .filter(|i| standing.iter().any(|&q| on(i, q)))
                .cloned()
                .collect();
            let outer = region.outer.oriented(true);
            let open = open_stretches(&outer, &part, bottom);
            if open.iter().all(|o| !o) {
                areas.push(Area {
                    region: Region::new(outer, islands),
                    z: *z,
                    open: false,
                });
            } else if open.iter().all(|o| *o) {
                if let Some((b, _)) = boss_floor
                    && (b - bottom).abs() > 1e-6
                {
                    return Err(
                        "Stock Contours clears round every picked boss at one depth: \
                                the areas round them are at different heights, so set the bottom."
                            .to_owned(),
                    );
                }
                boss_floor = Some((bottom, *z));
                bosses.extend(islands);
            } else {
                let open = ways_in(&outer, &open, method, stock, [flo, fhi], |c| {
                    stray(
                        &part,
                        bottom,
                        stock,
                        reach,
                        &Region::new(c.clone(), islands.clone()),
                    )
                    .is_none()
                });
                let extended = extend(&outer, &open, method, stock, [flo, fhi])
                    .map_err(|r| refusal_text(sf, r, bottom))?;
                areas.push(Area {
                    region: Region::new(extended, islands),
                    z: *z,
                    open: true,
                });
            }
        }
        for (outer, open, z, islands) in opened {
            let bottom = bottom_of(z)?;
            let extended = extend(&outer, &open, method, stock, [flo, fhi])
                .map_err(|r| refusal_text(sf, r, bottom))?;
            areas.push(Area {
                region: Region::new(extended, islands),
                z,
                open: true,
            });
        }
        if let Some((_, z)) = boss_floor {
            if bosses.is_empty() {
                return Err(
                    "Nothing of the part stands above the bottom in the picked area: Stock \
                     Contours clears round bosses and into open pockets; use Facing to clear the \
                     stock flat."
                        .to_owned(),
                );
            }
            areas.push(Area {
                region: Region::new(far.clone(), bosses),
                z,
                open: true,
            });
        }
        // Nothing of the part may stand inside an open area but its islands.
        for area in areas.iter().filter(|a| a.open) {
            let bottom = bottom_of(area.z)?;
            if let Some(q) = stray(&part, bottom, stock, reach, &area.region) {
                return Err(placed_refusal(
                    sf,
                    "The part stands above the bottom inside the area Stock Contours would \
                     clear: the tool would cut into it. Pick the floor round the bosses or of \
                     the open pocket, or set the bottom higher.",
                    q,
                    bottom,
                ));
            }
        }
        Ok(areas)
    }
}

/// A place where the part stands above `bottom` inside `region` (not on
/// its outline or one of its islands), within `reach` of the stock: where
/// clearing `region` would cut into the part. Its corners first; then
/// along its edges and at its faces' middles, as a wall can cross the
/// region with all its corners outside it or on its outline (a channel
/// as wide as the pocket behind it). Those points may be off the true
/// faces by the mesh's deviation (a chord of a curved wall is inside its
/// arc): they count only farther than twice that inside.
fn stray(
    part: &Part,
    bottom: f64,
    stock: [[f64; 2]; 2],
    reach: f64,
    region: &Region,
) -> Option<[f64; 2]> {
    let inside = |q: [f64; 2], tolerance: f64| {
        let near = q[0] > stock[0][0] - reach
            && q[0] < stock[1][0] + reach
            && q[1] > stock[0][1] - reach
            && q[1] < stock[1][1] + reach;
        near && region.outer.contains(q)
            && region.outer.distance_to(q) >= tolerance
            && !region
                .islands
                .iter()
                .any(|i| i.contains(q) || i.distance_to(q) < tolerance)
    };
    // The outline's lines stand for curved walls within their tolerance,
    // and the mesh's points for the faces within its deviation: a point
    // of a curved wall can be that far inside the outline it bounds.
    let off_mesh = 2.0 * CAM_SURFACE_DEVIATION + 1e-3;
    if let Some(q) = part
        .standing(bottom)
        .into_iter()
        .find(|&q| inside(q, off_mesh))
    {
        return Some(q);
    }
    let (lo, hi) = region.outer.bounds()?;
    let above = |p: [f64; 3]| {
        (p[2] > bottom + 1e-4 && inside([p[0], p[1]], off_mesh)).then_some([p[0], p[1]])
    };
    for t in &part.triangles {
        let off = |k: usize| t.iter().all(|p| p[k] < lo[k]) || t.iter().all(|p| p[k] > hi[k]);
        if t.iter().all(|p| p[2] <= bottom + 1e-4) || off(0) || off(1) {
            continue;
        }
        let middle = [0, 1, 2].map(|k| (t[0][k] + t[1][k] + t[2][k]) / 3.0);
        if let Some(q) = above(middle) {
            return Some(q);
        }
        for e in 0..3 {
            let (a, b) = (t[e], t[(e + 1) % 3]);
            let steps = ((b[0] - a[0]).hypot(b[1] - a[1]) / 0.5).ceil().max(1.0) as usize;
            for k in 1..steps {
                let s = k as f64 / steps as f64;
                if let Some(q) = above([0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * s)) {
                    return Some(q);
                }
            }
        }
    }
    None
}

/// Which stretches of the anticlockwise outline stay open: those of the
/// open runs that are ways in from outside the stock. A run is one when
/// it alone can be run out to the far box by `method` and `clear` finds
/// nothing of the part in the outline it makes. A run that is not (the
/// part drops away there into a recess or a hole, closed round by the
/// part) is kept as a wall: the tool stays on this side of it. When no
/// run is a way in, all stay open, so the outline is refused as before.
fn ways_in(
    outer: &Contour,
    open: &[bool],
    method: ExtensionMethod,
    stock: [[f64; 2]; 2],
    far: [[f64; 2]; 2],
    clear: impl Fn(&Contour) -> bool,
) -> Vec<bool> {
    let n = open.len();
    let Some(first) = (0..n).find(|&i| !open[i] && open[(i + n - 1) % n]) else {
        return open.to_vec();
    };
    // Each run's stretches, from a wall on.
    let mut runs: Vec<Vec<usize>> = Vec::new();
    for k in 0..n {
        let i = (first + k) % n;
        if open[i] {
            if !open[(i + n - 1) % n] {
                runs.push(Vec::new());
            }
            runs.last_mut().expect("a run started").push(i);
        }
    }
    if runs.len() < 2 {
        return open.to_vec();
    }
    let mut kept = vec![false; n];
    for run in &runs {
        let mut alone = vec![false; n];
        for &i in run {
            alone[i] = true;
        }
        if extend(outer, &alone, method, stock, far).is_ok_and(|c| clear(&c)) {
            for &i in run {
                kept[i] = true;
            }
        }
    }
    if kept.iter().any(|&k| k) {
        kept
    } else {
        open.to_vec()
    }
}

/// An open chain closed by the straight way between its ends, turned
/// anticlockwise, with which of its stretches is open (only that way).
fn open_chain_outline(chain: &Contour) -> Result<(Contour, Vec<bool>), String> {
    let close = |c: &Contour| {
        let mut v = c.vertices.clone();
        if let Some(last) = v.last_mut() {
            last.bulge = 0.0;
        }
        Contour::closed(v)
    };
    let mut outer = close(chain);
    if outer.area() < 0.0 {
        outer = close(&chain.reversed());
    }
    let n = outer.vertices.len();
    if n < 2 || outer.area() <= 1e-9 {
        return Err(
            "An open chain of the operation encloses no area between its ends: pick the walls \
             round the open pocket."
                .to_owned(),
        );
    }
    Ok((outer, (0..n).map(|i| i + 1 == n).collect()))
}

/// For each stretch of the anticlockwise outline, whether it is open: the
/// part nowhere above `bottom` just outside it.
fn open_stretches(outer: &Contour, part: &Part, bottom: f64) -> Vec<bool> {
    let n = outer.vertices.len();
    (0..n)
        .map(|i| {
            let (a, b) = (outer.vertices[i], outer.vertices[(i + 1) % n]);
            let samples = (chord(a.pos(), b.pos()) / 2.0).ceil().clamp(3.0, 40.0) as usize;
            (1..samples).all(|k| {
                let t = k as f64 / samples as f64;
                let (p, dir) = point_and_tangent(a, b, t);
                // Outside an anticlockwise outline is on its right.
                let q = [p[0] + dir[1] * 0.05, p[1] - dir[0] * 0.05];
                part.top_at(q).is_none_or(|top| top <= bottom + 1e-4)
            })
        })
        .collect()
}

fn chord(a: [f64; 2], b: [f64; 2]) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

/// The point `t` of the way along the stretch from `a` (with its bulge) to
/// `b`, and the unit direction there.
fn point_and_tangent(a: Vertex, b: Vertex, t: f64) -> ([f64; 2], [f64; 2]) {
    let (p, q) = (a.pos(), b.pos());
    let len = chord(p, q).max(1e-12);
    let u = [(q[0] - p[0]) / len, (q[1] - p[1]) / len];
    if a.bulge.abs() < 1e-12 {
        return ([p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t], u);
    }
    // The arc's sweep is four times the bulge's angle; the direction at
    // the start is the chord's turned back by half of it.
    let sweep = 4.0 * a.bulge.atan();
    let radius = len / (2.0 * (sweep / 2.0).sin());
    let start = rotate(u, -sweep / 2.0);
    // The center is to the left of the start direction (right for a
    // clockwise arc, where the radius is negative).
    let c = [p[0] - start[1] * radius, p[1] + start[0] * radius];
    let angle = sweep * t;
    let from = [p[0] - c[0], p[1] - c[1]];
    let at = rotate(from, angle);
    ([c[0] + at[0], c[1] + at[1]], rotate(start, angle))
}

fn rotate(v: [f64; 2], angle: f64) -> [f64; 2] {
    let (s, c) = angle.sin_cos();
    [v[0] * c - v[1] * s, v[0] * s + v[1] * c]
}

/// The anticlockwise outline with each run of open stretches replaced by
/// its ends run out to the far box by `method` and the box between them
/// (Extension Method).
fn extend(
    outer: &Contour,
    open: &[bool],
    method: ExtensionMethod,
    stock: [[f64; 2]; 2],
    far: [[f64; 2]; 2],
) -> Result<Contour, Refusal> {
    let v = &outer.vertices;
    let n = v.len();
    // Start at a wall that follows an open stretch.
    let first = (0..n)
        .find(|&i| !open[i] && open[(i + n - 1) % n])
        .expect("a wall after an open stretch");
    let walls: Vec<Contour> = (0..n)
        .filter(|&i| !open[i])
        .map(|i| Contour::open(vec![v[i], Vertex::line(v[(i + 1) % n].x, v[(i + 1) % n].y)]))
        .collect();
    let mut out: Vec<Vertex> = Vec::new();
    let mut i = first;
    let mut done = 0;
    while done < n {
        if !open[i] {
            out.push(v[i]);
            i = (i + 1) % n;
            done += 1;
            continue;
        }
        // An open run from vertex `i` (A) to `j` (B).
        let mut j = i;
        while open[j % n] {
            j += 1;
        }
        let run = j - i;
        let (a, b) = (v[i], v[j % n]);
        let (pa, pb) = (a.pos(), b.pos());
        let normal = {
            let len = chord(pa, pb).max(1e-12);
            [(pb[1] - pa[1]) / len, -(pb[0] - pa[0]) / len]
        };
        let (da, db) = match method {
            ExtensionMethod::Parallel => (normal, normal),
            ExtensionMethod::ClosestBoundary => (closest_side(pa, stock), closest_side(pb, stock)),
            ExtensionMethod::Tangent => {
                let before = v[(i + n - 1) % n];
                let (_, end) = point_and_tangent(before, a, 1.0);
                let (_, start) = point_and_tangent(b, v[(j + 1) % n], 0.0);
                (end, [-start[0], -start[1]])
            }
        };
        let (ea, eb) = (to_box(pa, da, far), to_box(pb, db, far));
        // An extension turned back across the open side runs into the
        // pocket, unless it never enters it: from an end on the stock's
        // edge, Closest Boundary runs straight out of the stock whichever
        // way the open side faces.
        for (p, d, e) in [(pa, da, ea), (pb, db, eb)] {
            if d[0] * normal[0] + d[1] * normal[1] <= 1e-6 && enters(outer, p, e) {
                return Err(Refusal {
                    message: "An end of the open side's extension runs back into the pocket: \
                              try another Extension Method.",
                    at: Some(p),
                });
            }
        }
        // The extensions must not cross the walls.
        for (p, e) in [(pa, ea), (pb, eb)] {
            let steps = (chord(p, e) / 0.25).ceil().max(1.0) as usize;
            for k in 1..=steps {
                let t = k as f64 / steps as f64;
                let q = [p[0] + (e[0] - p[0]) * t, p[1] + (e[1] - p[1]) * t];
                if chord(q, p) > 0.1 && walls.iter().any(|w| w.distance_to(q) < 1e-3) {
                    return Err(Refusal {
                        message: "The open side's extension crosses the pocket's walls: try \
                                  another Extension Method.",
                        at: Some(q),
                    });
                }
            }
        }
        if crosses(pa, ea, pb, eb) {
            return Err(Refusal {
                message: "The open side's two extensions cross each other: try another \
                          Extension Method.",
                at: Some(pa),
            });
        }
        out.push(Vertex::line(pa[0], pa[1]));
        out.push(Vertex::line(ea[0], ea[1]));
        for c in box_corners_between(ea, eb, far) {
            out.push(Vertex::line(c[0], c[1]));
        }
        out.push(Vertex::line(eb[0], eb[1]));
        i = j % n;
        done += run;
    }
    let c = Contour::closed(out);
    if c.area() <= 0.0 {
        return Err(Refusal {
            message: "The open pocket's extended outline turns the wrong way: try another \
                      Extension Method.",
            at: None,
        });
    }
    Ok(c)
}

/// Whether the extension from `p` (on the outline) to `e` passes inside
/// the outline, past its first tenth of a millimetre.
fn enters(outer: &Contour, p: [f64; 2], e: [f64; 2]) -> bool {
    let steps = (chord(p, e) / 0.25).ceil().max(1.0) as usize;
    (1..=steps).any(|k| {
        let t = k as f64 / steps as f64;
        let q = [p[0] + (e[0] - p[0]) * t, p[1] + (e[1] - p[1]) * t];
        chord(q, p) > 0.1 && outer.contains(q) && outer.distance_to(q) > 1e-3
    })
}

/// Why an open pocket's outline cannot be extended, in words, and the
/// place it is about (work X and Y), when there is one.
struct Refusal {
    message: &'static str,
    at: Option<[f64; 2]>,
}

/// A refusal of [`extend`] as the operation's message: placed at the
/// bottom `z` when it is about a place.
fn refusal_text(sf: &SetupFrame, refusal: Refusal, z: f64) -> String {
    match refusal.at {
        Some(at) => placed_refusal(sf, refusal.message, at, z),
        None => refusal.message.to_owned(),
    }
}

/// A refusal about a place (work X and Y at height `z`): `message` for
/// the person, the place shown in the model, its coordinates only in the
/// detail for agents.
fn placed_refusal(sf: &SetupFrame, message: &str, at: [f64; 2], z: f64) -> String {
    let w = [at[0], at[1], z];
    crate::notice::placed(
        message,
        crate::notice::NoticePlace::point(sf.frame.to_model(w)),
        format!(
            "{message} At work X {:.3}, Y {:.3}, Z {:.3}.",
            w[0], w[1], w[2]
        ),
    )
}

/// Whether the segments `a`-`b` and `c`-`d` cross (inside both).
fn crosses(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let side = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| {
        (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
    };
    let (d1, d2) = (side(a, b, c), side(a, b, d));
    let (d3, d4) = (side(c, d, a), side(c, d, b));
    d1 * d2 < -1e-12 && d3 * d4 < -1e-12
}

/// The direction from `p` straight out to the nearest side of the stock.
fn closest_side(p: [f64; 2], stock: [[f64; 2]; 2]) -> [f64; 2] {
    let [lo, hi] = stock;
    [
        (p[0] - lo[0], [-1.0, 0.0]),
        (hi[0] - p[0], [1.0, 0.0]),
        (p[1] - lo[1], [0.0, -1.0]),
        (hi[1] - p[1], [0.0, 1.0]),
    ]
    .into_iter()
    .min_by(|x, y| x.0.total_cmp(&y.0))
    .map(|(_, d)| d)
    .expect("four sides")
}

/// Where the ray from `p` (inside the box) along `d` leaves the box.
fn to_box(p: [f64; 2], d: [f64; 2], b: [[f64; 2]; 2]) -> [f64; 2] {
    let mut t = f64::INFINITY;
    for k in 0..2 {
        if d[k] > 1e-12 {
            t = t.min((b[1][k] - p[k]) / d[k]);
        } else if d[k] < -1e-12 {
            t = t.min((b[0][k] - p[k]) / d[k]);
        }
    }
    [p[0] + d[0] * t, p[1] + d[1] * t]
}

/// The box's corners passed going anticlockwise round its edge from `a`
/// to `b` (both on it).
fn box_corners_between(a: [f64; 2], b: [f64; 2], bx: [[f64; 2]; 2]) -> Vec<[f64; 2]> {
    let [lo, hi] = bx;
    let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
    let perimeter = 2.0 * (w + h);
    let along = |p: [f64; 2]| -> f64 {
        let tol = 1e-6;
        if (p[1] - lo[1]).abs() < tol {
            p[0] - lo[0]
        } else if (p[0] - hi[0]).abs() < tol {
            w + p[1] - lo[1]
        } else if (p[1] - hi[1]).abs() < tol {
            w + h + hi[0] - p[0]
        } else {
            2.0 * w + h + hi[1] - p[1]
        }
    };
    let (sa, sb) = (along(a), along(b));
    let gone = (sb - sa).rem_euclid(perimeter);
    let mut corners: Vec<(f64, [f64; 2])> = [
        (0.0, lo),
        (w, [hi[0], lo[1]]),
        (w + h, hi),
        (2.0 * w + h, [lo[0], hi[1]]),
    ]
    .into_iter()
    .map(|(s, c)| ((s - sa).rem_euclid(perimeter), c))
    .filter(|&(d, _)| d > 1e-9 && d < gone - 1e-9)
    .collect();
    corners.sort_by(|x, y| x.0.total_cmp(&y.0));
    corners.into_iter().map(|(_, c)| c).collect()
}

#[cfg(test)]
#[path = "stock_contours_tests.rs"]
mod stock_contours_tests;
