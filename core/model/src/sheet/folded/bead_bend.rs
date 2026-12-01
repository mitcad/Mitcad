// SPDX-License-Identifier: MIT
//! A bead across bends (mitcad#2748). A bead's center line lies in its
//! panel's chart; where it reaches a bend of the panel it goes on through
//! the bend and the faces beyond as the sheet lies unfolded: the charts of
//! the other faces are laid into the panel's by the sheet's development
//! ([`chart_maps`], the maps the Flat Pattern lays the faces out with), so
//! the length of a line in a bend is the bend's developed length.
//!
//! **The parts.** Each line and arc is cut where it crosses a seam (an
//! edge where a face meets a bend) into parts, each on the face whose
//! material holds its middle. A part on a flat face (a panel, or a bend
//! unfolded now) is pressed as on the bead's own panel, in that face's
//! place. A part in a folded bend is the bead's section turned about the
//! bend's axis by the bend's angle ([`BendPlace::turn`]): `z` of the
//! section (the press direction) is radial, `s` along the axis, so the
//! face's curve and the other surface's curve, a thickness apart in the
//! section plane, become surfaces of revolution a thickness apart, and the
//! section follows the bend's inner and outer radii.
//!
//! **The checks** ([`across`]), each refused in words. A line crosses a
//! bend at right angles to it and right through it; arcs, corners and ends
//! keep clear of bends by half the bead's width (a run-out end by its
//! ramp as well). A bead pressed towards the inside of a bend needs an
//! inside radius larger than its depth (the material at its crown would
//! otherwise reach the bend's axis); pressed the other way any radius
//! above zero takes it. A bead across a bend keeps clear of the sheet's
//! free edges and holes by half its width, and of the other beads.
//! Instead of the volume it changed when it was made, a rebuild checks
//! that the bead changes the sheet as it changes the faces it runs on alone
//! (those faces and the bends between them, [`Across::faces_alone`]), so a
//! bend unfolded or refolded since is not taken for material in its way.

use std::collections::BTreeMap;

use super::*;
use crate::sheet::bead::{crossings, dot2, len2, unit2};
use crate::sheet::folded::develop::{inverse, planar_map, reconfigure};

/// A bead's center lines laid on the faces of the sheet.
#[derive(Debug, Clone)]
pub(crate) struct Across {
    /// Each face's chart to the bead's panel's chart, the sheet unfolded.
    pub maps: BTreeMap<SheetDomainRef, Isometry2>,
    /// For each chain, for each of its lines and arcs, its parts in order.
    pub parts: Vec<Vec<Vec<Part>>>,
    /// How far the tools reach past the faces' surfaces on the side away
    /// from the press direction: half a thickness, less in a bend whose
    /// inside radius is smaller.
    pub margin: f64,
    /// The faces the bead runs on.
    pub domains: Vec<SheetDomainRef>,
}

/// A part of a line or arc of a bead: from `from` to `to` (fractions along
/// it, [`BeadElement::along`]) on the face `domain`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Part {
    pub domain: SheetDomainRef,
    pub from: f64,
    pub to: f64,
}

/// A folded bend a part of a bead is turned about.
#[derive(Debug, Clone)]
pub(crate) struct BendPlace {
    cylinder: CylinderEmbedding,
    /// The bead's panel's chart to the bend's.
    to_chart: Isometry2,
    thickness: f64,
    /// The bead's face is the sheet's back.
    back: bool,
    /// The bead presses its face towards the sheet's back.
    towards_back: bool,
}

const NOT_FLAT: &str = "a bead across a bend needs a sheet that lies flat when it is unfolded";
const OFF_SHEET: &str = "a bead across a bend stays on the sheet: its center line runs off the \
                         sheet's edge or over a hole";
const FREE_EDGE: &str =
    "a bead across a bend keeps clear of the sheet's edges and holes by half its width";
const ENDS: &str = "the bead reaches a bend of its face at an end or a corner: a bead's ends \
                    and corners keep clear of bends by half its width (and by its run-out's \
                    ramp at a run-out end); a straight line of the bead may run across a bend";
const ALONG: &str = "the bead runs along a bend of its face: a bead keeps clear of bends by \
                     half its width, or crosses one along a straight line at right angles to it";
const SQUARE: &str = "a bead crosses a bend only along a straight line at right angles to the bend";
const CURVED: &str =
    "a bead lies on flat faces and the bends between them: it does not run onto a curved face";
const NO_RADIUS: &str = "a bend without an inside radius cannot carry a bead";

/// Fractions along a line or arc this close are one cut.
const ON: f64 = 1e-9;
/// How far from a right angle (the cosine) a line may cross a bend.
const SQUARE_COSINE: f64 = 1e-6;

/// A length for a message: at most four decimals.
fn mm(value: f64) -> String {
    let text = format!("{value:.4}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Whether the bead presses its face towards the sheet's back: pressed in
/// from the front, or standing out of the back.
pub(super) fn towards_back(bead: &SheetBead) -> bool {
    (bead.section.direction == crate::sheet::bead::BeadDirection::In)
        != (bead.side == SheetReferenceSide::Back)
}

/// The charts of the sheet's faces laid into the chart of `home`, the
/// sheet unfolded with `home` fixed: for each face, its chart to `home`'s.
pub(crate) fn chart_maps(
    state: &SheetState,
    home: PanelId,
    thickness: f64,
) -> Result<BTreeMap<SheetDomainRef, Isometry2>, String> {
    let mut flat = state.clone();
    let all: BTreeMap<BendId, bool> = state.bends.iter().map(|b| (b.id, true)).collect();
    reconfigure(&mut flat, thickness, home, &all).map_err(|_| NOT_FLAT.to_owned())?;
    let fixed = &flat
        .charts
        .iter()
        .find(|p| p.domain == SheetDomainRef::Panel(home))
        .ok_or(NOT_FLAT)?
        .embedding;
    Ok(flat
        .charts
        .iter()
        .filter_map(|p| planar_map(&p.embedding, fixed).ok().map(|m| (p.domain, m)))
        .collect())
}

fn moved(points: Vec<[f64; 2]>, map: Isometry2) -> Vec<[f64; 2]> {
    points.into_iter().map(|p| map.point(p)).collect()
}

/// A face of the sheet in the bead's panel's chart: its material as
/// polylines, and its edges' points with whether each is a seam.
struct Face {
    domain: SheetDomainRef,
    regions: Vec<Vec<Vec<[f64; 2]>>>,
    edges: Vec<(Vec<[f64; 2]>, bool)>,
}

/// The faces with a map, the bead's own panel first.
fn faces(
    state: &SheetState,
    maps: &BTreeMap<SheetDomainRef, Isometry2>,
    home: SheetDomainRef,
) -> Result<Vec<Face>, String> {
    let mut out = Vec::new();
    for patch in &state.charts {
        let Some(map) = maps.get(&patch.domain).copied() else {
            continue;
        };
        let regions = loops(&patch.regions)?
            .into_iter()
            .map(|region| region.into_iter().map(|l| moved(l, map)).collect())
            .collect();
        let mut edges = Vec::new();
        for edge in patch
            .regions
            .iter()
            .flat_map(|r| &r.loops)
            .flat_map(|l| &l.edges)
        {
            edges.push((
                moved(edge_points(edge)?, map),
                joined(state, patch.domain, edge),
            ));
        }
        out.push(Face {
            domain: patch.domain,
            regions,
            edges,
        });
    }
    out.sort_by_key(|f| f.domain != home);
    Ok(out)
}

/// Whether two sets of polylines come closer than `apart`.
fn closer(a: &[Vec<[f64; 2]>], b: &[Vec<[f64; 2]>], apart: f64) -> bool {
    a.iter().any(|p| {
        b.iter().any(|q| {
            segments(p).any(|(a0, a1)| {
                segments(q).any(|(b0, b1)| segment_distance(a0, a1, b0, b1) < apart)
            })
        })
    })
}

/// Whether a bead reaches a bend of its panel: a seam of the panel lies
/// within how far it reaches on its face (it then runs across the bend).
pub(crate) fn reaches_bend(
    state: &SheetState,
    bead: &SheetBead,
    section: &Section,
) -> Result<bool, String> {
    let home = SheetDomainRef::Panel(bead.panel);
    let Some(patch) = state.charts.iter().find(|p| p.domain == home) else {
        return Ok(false);
    };
    let reach = section.reach();
    let step = (reach / 4.0).clamp(0.05, 1.0);
    let paths = bead.polylines(step);
    for edge in patch
        .regions
        .iter()
        .flat_map(|r| &r.loops)
        .flat_map(|l| &l.edges)
    {
        if joined(state, home, edge) && closer(&[edge_points(edge)?], &paths, reach + 1e-6) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Where a line or arc crosses a seam, as a fraction along it.
fn crossing(e: &BeadElement, seam: &BeadElement) -> Option<f64> {
    crossings(e, seam).into_iter().find_map(|p| {
        let (k, on) = (e.along(p), seam.along(p));
        (k > ON && k < 1.0 - ON && on > -ON && on < 1.0 + ON).then_some(k)
    })
}

/// A bead that reaches a bend of its panel, laid across it with its checks
/// (`except`: the bead itself, when it is made again).
pub(super) fn across(
    state: &SheetState,
    bead: &SheetBead,
    section: &Section,
    except: Option<FeatureUid>,
) -> Result<Across, String> {
    let t = bead.section.thickness;
    let home = SheetDomainRef::Panel(bead.panel);
    let maps = chart_maps(state, bead.panel, t)?;
    let faces = faces(state, &maps, home)?;
    let reach = section.reach();
    let step = (reach / 4.0).clamp(0.05, 1.0);
    let seams: Vec<BeadElement> = faces
        .iter()
        .flat_map(|f| f.edges.iter().filter(|e| e.1))
        .flat_map(|e| segments(&e.0).collect::<Vec<_>>())
        .filter(|(a, b)| len2(sub2(*b, *a)) > 1e-12)
        .map(|(start, end)| BeadElement::Line { start, end })
        .collect();
    let face_of = |p: [f64; 2]| {
        faces
            .iter()
            .find(|f| in_material(&f.regions, p))
            .map(|f| f.domain)
    };
    // Each line and arc cut at the seams, each part on the face holding
    // its middle.
    let mut parts = Vec::new();
    for chain in &bead.chains {
        let mut chain_parts = Vec::new();
        for e in &chain.elements {
            let mut cuts = vec![0.0, 1.0];
            for seam in &seams {
                for p in crossings(e, seam) {
                    let (k, on) = (e.along(p), seam.along(p));
                    if k > ON && k < 1.0 - ON && on > -ON && on < 1.0 + ON {
                        cuts.push(k);
                    }
                }
            }
            cuts.sort_by(f64::total_cmp);
            // A seam is an edge of both faces it joins: one cut.
            let length = e.length().max(1e-9);
            cuts.dedup_by(|a, b| (*a - *b).abs() * length <= 1e-5);
            if let Some(last) = cuts.last_mut() {
                *last = 1.0;
            }
            let mut list: Vec<Part> = Vec::new();
            for pair in cuts.windows(2) {
                let middle = e.part(0.0, (pair[0] + pair[1]) / 2.0).end();
                let domain = face_of(middle).ok_or(OFF_SHEET)?;
                match list.last_mut() {
                    Some(last) if last.domain == domain => last.to = pair[1],
                    _ => list.push(Part {
                        domain,
                        from: pair[0],
                        to: pair[1],
                    }),
                }
            }
            chain_parts.push(list);
        }
        parts.push(chain_parts);
    }
    // Ends and corners on flat faces, clear of the bends.
    let ramp = match bead.section.ends {
        BeadEnd::RunOut => section.crown(),
        BeadEnd::Round => 0.0,
    };
    for chain in &bead.chains {
        let n = chain.elements.len();
        let mut points = Vec::new();
        let joints = if chain.closed { n } else { n - 1 };
        for j in 0..joints {
            if turn(&chain.elements[j], &chain.elements[(j + 1) % n]).abs() >= SMOOTH {
                points.push((chain.elements[j].end(), reach));
            }
        }
        if !chain.closed {
            points.push((chain.elements[0].start(), reach.max(ramp)));
            points.push((chain.elements[n - 1].end(), reach.max(ramp)));
        }
        for (p, clear) in points {
            match face_of(p) {
                None => return Err(OFF_SHEET.into()),
                Some(SheetDomainRef::Bend(_)) => return Err(ENDS.into()),
                Some(SheetDomainRef::Panel(_)) => {}
            }
            let near = seams.iter().any(|s| {
                let (a, b) = (s.start(), s.end());
                segment_distance(p, p, a, b) < clear + 1e-6
            });
            if near {
                return Err(ENDS.into());
            }
        }
    }
    // A seam within the bead's reach is crossed, by a line at right angles.
    for chain in &bead.chains {
        for e in &chain.elements {
            let polyline = [e.points(step)];
            for seam in &seams {
                let edge = [vec![seam.start(), seam.end()]];
                if !closer(&polyline, &edge, reach + 1e-6) {
                    continue;
                }
                if crossing(e, seam).is_none() {
                    return Err(ALONG.into());
                }
                let BeadElement::Line { start, end } = *e else {
                    return Err(SQUARE.into());
                };
                let along = unit2(sub2(end, start));
                let seam_along = unit2(sub2(seam.end(), seam.start()));
                if dot2(along, seam_along).abs() > SQUARE_COSINE {
                    return Err(SQUARE.into());
                }
            }
        }
    }
    // Clear of every free edge and hole.
    let paths = bead.polylines(step);
    for face in &faces {
        for (points, seam) in &face.edges {
            if !*seam && closer(std::slice::from_ref(points), &paths, reach + 1e-6) {
                return Err(FREE_EDGE.into());
            }
        }
    }
    // The bends it crosses: right through, and with room for its depth.
    let mut margin = t / 2.0;
    let pressed_back = towards_back(bead);
    let mut domains = vec![home];
    for (c, chain) in bead.chains.iter().enumerate() {
        for (i, e) in chain.elements.iter().enumerate() {
            for part in &parts[c][i] {
                if !domains.contains(&part.domain) {
                    domains.push(part.domain);
                }
                let SheetDomainRef::Bend(id) = part.domain else {
                    continue;
                };
                if !matches!(e, BeadElement::Line { .. }) {
                    return Err(SQUARE.into());
                }
                if part.from <= ON || part.to >= 1.0 - ON {
                    return Err(ENDS.into());
                }
                let record = state.bends.iter().find(|b| b.id == id).ok_or(UNMADE)?;
                let radius = record.radius;
                // The bend's inside is its front or its back.
                let towards_axis = pressed_back != record.folded_embedding.inner_is_front;
                if towards_axis {
                    if radius <= bead.section.depth + 1e-9 {
                        return Err(radius_refusal(radius, bead.section.depth));
                    }
                } else {
                    if radius <= 1e-9 {
                        return Err(NO_RADIUS.into());
                    }
                    margin = margin.min(radius / 2.0);
                }
            }
        }
    }
    for domain in &domains {
        let patch = state
            .charts
            .iter()
            .find(|p| p.domain == *domain)
            .ok_or(UNMADE)?;
        let flat = matches!(patch.embedding, SheetEmbedding::Plane { .. });
        let bend = matches!(
            (domain, &patch.embedding),
            (SheetDomainRef::Bend(_), SheetEmbedding::Cylinder(_))
        );
        if !flat && !bend {
            return Err(CURVED.into());
        }
    }
    // Clear of its own other center lines and of the sheet's other beads.
    for (i, a) in bead.chains.iter().enumerate() {
        for b in &bead.chains[i + 1..] {
            if chains_closer(a, b, 2.0 * reach, step) {
                return Err(OVERLAP.into());
            }
        }
    }
    for overlay in &state.overlays {
        let SheetOverlayKind::Bead(other) = &overlay.kind else {
            continue;
        };
        if Some(overlay.feature) == except {
            continue;
        }
        let (Some(map), Ok(other_section)) = (
            maps.get(&SheetDomainRef::Panel(other.panel)),
            other.section.section(),
        ) else {
            continue;
        };
        let theirs: Vec<Vec<[f64; 2]>> = other
            .polylines(step)
            .into_iter()
            .map(|l| moved(l, *map))
            .collect();
        if closer(&paths, &theirs, reach + other_section.reach() + 1e-6) {
            return Err(OVERLAP.into());
        }
    }
    Ok(Across {
        maps,
        parts,
        margin,
        domains,
    })
}

/// The refusal of a bead pressed towards the inside of a bend whose radius
/// cannot take its depth.
fn radius_refusal(radius: f64, depth: f64) -> String {
    format!(
        "the bend's inside radius of {} mm cannot take the bead's depth of {} mm: a bead \
         pressed towards the inside of a bend needs an inside radius larger than its depth; \
         make the bend's radius larger or the bead less deep, or press the bead the other way",
        mm(radius),
        mm(depth)
    )
}

/// Whether a bead of another panel that runs across a bend onto the
/// bead's panel comes closer to the bead than their reaches (`except`: the
/// bead itself).
pub(super) fn overlaps_across(
    state: &SheetState,
    bead: &SheetBead,
    section: &Section,
    except: Option<FeatureUid>,
    step: f64,
) -> bool {
    let mut maps: Option<BTreeMap<SheetDomainRef, Isometry2>> = None;
    let mine = bead.polylines(step);
    for overlay in &state.overlays {
        let SheetOverlayKind::Bead(other) = &overlay.kind else {
            continue;
        };
        if other.panel == bead.panel || Some(overlay.feature) == except {
            continue;
        }
        let Ok(other_section) = other.section.section() else {
            continue;
        };
        if !reaches_bend(state, other, &other_section).unwrap_or(false) {
            continue;
        }
        let maps = maps.get_or_insert_with(|| {
            chart_maps(state, bead.panel, bead.section.thickness).unwrap_or_default()
        });
        let Some(map) = maps.get(&SheetDomainRef::Panel(other.panel)) else {
            continue;
        };
        let theirs: Vec<Vec<[f64; 2]>> = other
            .polylines(step)
            .into_iter()
            .map(|l| moved(l, *map))
            .collect();
        if closer(
            &mine,
            &theirs,
            section.reach() + other_section.reach() + 1e-6,
        ) {
            return true;
        }
    }
    false
}

impl Across {
    /// Where a part on `domain` (a face other than the bead's panel) lies
    /// now.
    pub(super) fn place(
        &self,
        state: &SheetState,
        bead: &SheetBead,
        domain: SheetDomainRef,
    ) -> Result<Place, String> {
        let patch = state
            .charts
            .iter()
            .find(|p| p.domain == domain)
            .ok_or(UNMADE)?;
        let to_chart = inverse(*self.maps.get(&domain).ok_or(UNMADE)?);
        match (&patch.embedding, domain) {
            (SheetEmbedding::Plane { .. }, _) => {
                Ok(Place::Flat(Placed::on(patch, bead, to_chart)?))
            }
            (SheetEmbedding::Cylinder(c), SheetDomainRef::Bend(_)) => Ok(Place::Bend(BendPlace {
                cylinder: c.clone(),
                to_chart,
                thickness: bead.section.thickness,
                back: bead.side == SheetReferenceSide::Back,
                towards_back: towards_back(bead),
            })),
            _ => Err(CURVED.into()),
        }
    }

    /// The faces the bead runs on and the bends between them, alone: the
    /// sheet a bead changes as it changes the whole sheet when nothing else
    /// lies in its way.
    pub(super) fn faces_alone<K: Kernel>(
        &self,
        ctx: &EvalContext<'_, K>,
        state: &SheetState,
        thickness: f64,
        feature: FeatureUid,
    ) -> Result<K::Shape, String> {
        let patches: Vec<SheetPatch> = state
            .charts
            .iter()
            .filter(|p| self.domains.contains(&p.domain))
            .cloned()
            .collect();
        let ports: Vec<ShapePort> = state
            .joins
            .iter()
            .filter(|j| {
                self.domains.contains(&j.first.boundary.domain)
                    && self.domains.contains(&j.second.boundary.domain)
            })
            .cloned()
            .collect();
        let geometry = ctx
            .kernel
            .sheet_shape(
                &SheetShapeSpec {
                    thickness,
                    patches: &patches,
                    ports: &ports,
                    tolerance: TOLERANCE,
                },
                &format!("{feature}:bead"),
            )
            .map_err(|e| e.to_string())?;
        let mut solids = geometry.solids.into_iter();
        match (solids.next(), solids.next()) {
            (Some(solid), None) => Ok(solid.shape),
            _ => Err(UNMADE.into()),
        }
    }
}

impl BendPlace {
    /// The bead's section turned about the bend's axis for a line `piece`
    /// (in the bead's panel's chart) across the bend: the section's frame
    /// where the line enters the bend (`x` along the axis, `y` the press
    /// direction, radial), the axis, and the angle.
    pub(super) fn turn(&self, piece: &BeadElement) -> Result<(SketchFrame, Axis, f64), String> {
        let BeadElement::Line { start, end } = *piece else {
            return Err(SQUARE.into());
        };
        let (a, b) = (self.to_chart.point(start), self.to_chart.point(end));
        let c = &self.cylinder;
        // From the smaller developed length to the larger, at the axial
        // place where it starts.
        let (from, to) = if a[0] <= b[0] { (a, b) } else { (b, a) };
        let phi = from[0] / c.neutral_radius;
        let radial = add(
            scale(c.radial_start, phi.cos()),
            scale(c.angular_direction, phi.sin()),
        );
        let tangent = add(
            scale(c.radial_start, -phi.sin()),
            scale(c.angular_direction, phi.cos()),
        );
        let front_radius = if c.inner_is_front {
            c.inside_radius
        } else {
            c.inside_radius + self.thickness
        };
        // Front to back: outwards when the inside is the front.
        let to_back = if c.inner_is_front {
            radial
        } else {
            scale(radial, -1.0)
        };
        let depth = if self.back { self.thickness } else { 0.0 };
        let origin = add(
            add(c.centre, scale(radial, front_radius)),
            add(scale(c.axis, from[1]), scale(to_back, depth)),
        );
        let press = if self.towards_back {
            to_back
        } else {
            scale(to_back, -1.0)
        };
        Ok((
            SketchFrame {
                origin,
                x_axis: cross(press, tangent),
                y_axis: press,
            },
            Axis {
                origin: c.centre,
                direction: cross(radial, tangent),
            },
            (to[0] - from[0]) / c.neutral_radius,
        ))
    }
}

/// The lines and arcs of the Flat Pattern drawing of a bead across bends
/// (in its panel's chart) kept on the sheet's material: the faces laid
/// into the chart by `maps`; the seams between them do not cut the
/// drawing, the sheet's free edges and holes do.
pub(crate) fn on_sheet(
    drawing: &[SegmentGeometry],
    state: &SheetState,
    maps: &BTreeMap<SheetDomainRef, Isometry2>,
) -> Result<Vec<SegmentGeometry>, String> {
    let mut boundary = Vec::new();
    let mut polygons = Vec::new();
    for patch in &state.charts {
        let Some(map) = maps.get(&patch.domain).copied() else {
            continue;
        };
        for region in loops(&patch.regions)? {
            polygons.push(region.into_iter().map(|l| moved(l, map)).collect());
        }
        for edge in patch
            .regions
            .iter()
            .flat_map(|r| &r.loops)
            .flat_map(|l| &l.edges)
        {
            if joined(state, patch.domain, edge) {
                continue;
            }
            let exact = edge.curve.geometry_piece().ok().and_then(|g| {
                BeadElement::of_geometry(&crate::sheet::bead::mapped_geometry(&g, map))
            });
            match exact {
                Some(piece) => boundary.push(piece),
                None => {
                    for (start, end) in segments(&moved(edge_points(edge)?, map)) {
                        boundary.push(BeadElement::Line { start, end });
                    }
                }
            }
        }
    }
    Ok(crate::sheet::bead::kept_inside(drawing, &boundary, &|p| {
        in_material(&polygons, p)
    }))
}

#[cfg(test)]
#[path = "bead_bend_tests.rs"]
mod tests;
