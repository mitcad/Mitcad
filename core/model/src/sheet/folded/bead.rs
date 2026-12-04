// SPDX-License-Identifier: MIT
//! Bead (mitcad#2645): ribs pressed into a flat panel of a sheet along
//! sketch lines and arcs, built on the sheet and kept in its state.
//!
//! The sketch must lie on a panel's front or back surface; its lines and
//! arcs, mapped into the panel's chart, are the center lines
//! ([`crate::sheet::bead::chains`]). A bead is kept clear of other beads
//! by how far it reaches on its face, and of the panel's bends (the edges
//! where it meets the rest of the sheet) unless it runs across them
//! (below, mitcad#2748); arcs must be wider than half
//! its width, and a run-out end needs a straight line that holds its ramp.
//! Corners join lines and arcs alike (mitcad#2682).
//!
//! **Free edges** (mitcad#2682). A bead may cross the panel's free edges:
//! run off its outline or across a hole or cutout, made before or after
//! it. It is then pressed only where the panel has material: the joined
//! tool is cut down to the panel's outline swept through the sheet, so the
//! form ends square to the face at the edge, as a hole punched through a
//! formed bead does. That the bead changes the sheet as it would change
//! its panel alone (a plate of the panel's outline and the thickness) is
//! checked instead of the volume it changed when it was made. A free edge
//! that runs along the bead's lip (within 0.01 mm of it without crossing
//! it) is refused.
//!
//! **The solid** (`sheet/bead.rs` has the section). Two tools are swept
//! along the center lines in the panel's current place: the region between
//! the face's plane and the face's curve, and the region between the other
//! surface's plane and its curve, each reaching half a thickness past its
//! plane on the side away from the press direction. Lines sweep a prism,
//! arcs turn about their centres, round ends and corners turn the half
//! section about the end or the corner (a corner on its outer side, by the
//! angle the line turns); a run-out's prism is cut down by its ramp (the
//! region under the ramp's curve, swept across). The pieces of each tool
//! are united. A bead standing out joins the face's tool and cuts the
//! other's; one pressed in joins the other's and cuts the face's: in both
//! the material left lies between the two curves, a thickness apart.
//!
//! The faces are named by the feature and section curve: element `k` of the
//! bead (its lines and arcs in order, then its ends and corners) sweeps the
//! face's curve pieces as `c<1000(k+1)+j>` and the other's as
//! `c<1000(k+1)+500+j>` (`j` from 1, the lips first), so a round bead's
//! crown on its first line is `<feature>:side(c1002)` and the surface
//! under it `<feature>:side(c1502)`. A line across bends counts as one
//! element for each face it runs on (a panel, a bend, the next panel), so
//! a round bead's crown in the bend its first line crosses is
//! `<feature>:side(c2002)`.
//!
//! The bead is a [`SheetOverlayKind::Bead`] of the sheet, made again on
//! every rebuilt solid where its panel lies then ([`remade`]): Unfold and
//! Refold move it with the panel, and the Flat Pattern draws its outline
//! and center lines (`flat.rs`), on the face's material. A Fold whose line
//! leaves a bead on its moving side gives the bead to the moving panel
//! ([`folded_beads`]). A rebuild that brings a bend near the bead, or
//! changes another volume than the bead did, is refused in words.
//!
//! **Across bends** (mitcad#2748, `bead_bend.rs`). A bead that reaches a
//! bend of its face runs across it: its center line, in its panel's chart,
//! goes on through the bend and the faces beyond as the sheet lies
//! unfolded, and each part is pressed on the face it runs on, in that
//! face's place now; in a folded bend the section is turned about the
//! bend's axis.

use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};

use super::*;
use crate::features::sheet_bead::{DEFAULT_ANGLE, SheetBeadDef};
use crate::kernel::{Axis, BooleanOp, BooleanOutput, ExtrudeSpec, RevolveSpec};
use crate::profile::{ProfileLoop, ProfileRegion, ProfileSegment};
use crate::sheet::bead::{
    BeadChain, BeadElement, BeadEnd, BeadSection, Piece, SMOOTH, Section, SheetBead, UNMADE,
    chains, scale2, segment_distance, segments, sub2, turn,
};
use crate::sketch::geometry::Curve2;
use crate::topo::{RegionKey, SegmentKey};
use mitcad_vec3::{add, cross, dot, scale, sub};

/// The bead feature: the bead built on the sheet's current body and kept
/// in its state.
pub(crate) fn bead<K: Kernel>(
    d: &SheetBeadDef<f64>,
    ctx: &mut EvalContext<'_, K>,
) -> Result<FeatureOutput<K::Shape>, String> {
    let (mut state, rules) = read(ctx, d.body)?;
    let t = rules.thickness;
    let values = BeadSection {
        profile: d.profile,
        width: d.width,
        depth: d.depth,
        radius: d.radius.unwrap_or(rules.bend_radius),
        angle: d.angle.unwrap_or(DEFAULT_ANGLE),
        direction: d.direction,
        ends: d.ends,
        run_out: d.run_out.unwrap_or(d.width),
        thickness: t,
    };
    let section = values.section()?;
    let sketch = ctx.sketch(d.sketch)?;
    let mut pieces = Vec::with_capacity(d.curves.len());
    for id in &d.curves {
        let curve = crate::features::sketch::curve_of(&sketch.solved, *id)
            .ok_or("a line or arc of the bead is no longer in its sketch")?;
        pieces.push(match *curve {
            Curve2::Line { a, b } => BeadElement::Line { start: a, end: b },
            Curve2::Arc {
                center,
                radius,
                start,
                end,
            } => BeadElement::Arc {
                center,
                radius,
                start,
                sweep: if end > start {
                    end - start
                } else {
                    (end - start).rem_euclid(TAU)
                },
            },
            Curve2::Circle {
                center,
                radius,
                start,
            } => BeadElement::Arc {
                center,
                radius,
                start,
                sweep: TAU,
            },
            _ => return Err("a bead's center lines are made of sketch lines and arcs".into()),
        });
    }
    let (panel, side, mapped) = on_panel(&state, &sketch.frame, t, &pieces)?;
    let bead = SheetBead {
        panel,
        side,
        chains: chains(&mapped)?,
        section: values,
    };
    check_path(&bead, &section)?;
    let layout = check_clear(&state, &bead, &section, None)?;
    let before = ctx.body(d.body)?;
    let press = pressed(ctx, &state, &bead, &section, ctx.uid, before, &layout)?;
    if let Some(alone) = press.alone
        && !same_change(press.change, alone, press.before)
    {
        return Err(IN_THE_WAY.into());
    }
    state.overlays.push(SheetOverlay {
        feature: ctx.uid,
        kind: SheetOverlayKind::Bead(bead),
        removed: press.change,
    });
    let shape = press.shape;
    let mut output = FeatureOutput::default();
    finish(&mut output, state, &rules, shape)?;
    Ok(output)
}

/// The panel whose front or back surface holds the sketch and whose
/// material holds the middle of its first line or arc (or, for a line
/// drawn across a bend of an unfolded sheet whose middle lies in the bend,
/// mitcad#2748, another point of it): the panel, the surface, and the
/// lines and arcs in its chart.
fn on_panel(
    state: &SheetState,
    sketch: &SketchFrame,
    thickness: f64,
    pieces: &[BeadElement],
) -> Result<(PanelId, SheetReferenceSide, Vec<BeadElement>), String> {
    let first = pieces
        .first()
        .ok_or("a bead needs at least one line or arc of a sketch")?;
    // First the panel holding the middle, then one holding any point.
    for any_point in [false, true] {
        for patch in &state.charts {
            let SheetDomainRef::Panel(panel) = patch.domain else {
                continue;
            };
            let Ok((frame, parity)) = plane(patch) else {
                continue;
            };
            let Some(map) = super::cut::sketch_surface_map(*sketch, frame, parity, thickness)
            else {
                continue;
            };
            let offset = dot(sub(sketch.origin, frame.origin), frame.normal()) * parity.sign();
            let side = if offset.abs() <= 1e-6 {
                SheetReferenceSide::Front
            } else {
                SheetReferenceSide::Back
            };
            let on_chart = mapped(first, map);
            let held = if any_point {
                let polygons = loops(&patch.regions)?;
                on_chart
                    .points(1.0)
                    .iter()
                    .any(|p| in_material(&polygons, *p))
            } else {
                let middle = on_chart.part(0.0, 0.5).end();
                inside(&patch.regions, middle)?
            };
            if !held {
                continue;
            }
            return Ok((panel, side, pieces.iter().map(|e| mapped(e, map)).collect()));
        }
    }
    Err(
        "a bead's sketch must lie on a flat face of the sheet, with its lines and arcs on that \
         face"
            .into(),
    )
}

/// A line or arc moved by an isometry of the plane (a reflection runs an
/// arc the other way).
fn mapped(e: &BeadElement, map: Isometry2) -> BeadElement {
    match *e {
        BeadElement::Line { start, end } => BeadElement::Line {
            start: map.point(start),
            end: map.point(end),
        },
        BeadElement::Arc {
            center,
            radius,
            start,
            sweep,
        } => {
            let sign = map.x_axis[0] * map.y_axis[1] - map.x_axis[1] * map.y_axis[0];
            let rotation = map.x_axis[1].atan2(map.x_axis[0]);
            BeadElement::Arc {
                center: map.point(center),
                radius,
                start: rotation + sign.signum() * start,
                sweep: sign.signum() * sweep,
            }
        }
    }
}

/// The center lines' own checks: corners (between lines and arcs alike,
/// mitcad#2682) not doubling back, arcs wider than the bead's half,
/// run-outs on lines long enough for their ramps, and an outline that
/// closes at every corner.
fn check_path(bead: &SheetBead, section: &Section) -> Result<(), String> {
    for chain in &bead.chains {
        let n = chain.elements.len();
        let joints = if chain.closed { n } else { n - 1 };
        for j in 0..joints {
            let (a, b) = (&chain.elements[j], &chain.elements[(j + 1) % n]);
            let bend = turn(a, b);
            if bend.abs() < SMOOTH {
                continue;
            }
            if bend.abs() > PI - 1e-3 {
                return Err("a bead's center line doubles back on itself at a corner".into());
            }
        }
        for e in &chain.elements {
            if let BeadElement::Arc { radius, .. } = e
                && *radius <= section.half + 1e-6
            {
                return Err(
                    "an arc of the bead's center line is tighter than half the bead's width: \
                     make the arc larger or the bead narrower"
                        .into(),
                );
            }
        }
        if !chain.closed && bead.section.ends == BeadEnd::RunOut {
            let ramp = section.crown();
            let (first, last) = (&chain.elements[0], &chain.elements[n - 1]);
            let lines = matches!(first, BeadElement::Line { .. })
                && matches!(last, BeadElement::Line { .. });
            let room = if n == 1 { 2.0 * ramp } else { ramp };
            if !lines || first.length() < room - 1e-9 || last.length() < room - 1e-9 {
                return Err(
                    "a bead's run-out ends on a straight line that holds its ramp: make the \
                     lines at its ends longer or the run-out shorter"
                        .into(),
                );
            }
        }
    }
    bead.outline(section).map(|_| ())
}

/// Points along an edge of a chart (arcs within a sag of 1e-4 mm).
pub(super) fn edge_points(edge: &MaterialEdge) -> Result<Vec<[f64; 2]>, String> {
    let curve = &edge.curve;
    let (t0, t1) = (curve.range.first, curve.range.last);
    let n = match &curve.geometry {
        SegmentGeometry::Line { .. } => 1,
        SegmentGeometry::Circle { radius, .. } | SegmentGeometry::Arc { radius, .. } => {
            let step = 2.0 * (1.0 - (1e-4 / radius).min(1.0)).acos();
            ((t1 - t0).abs() / step.max(1e-6)).ceil().clamp(8.0, 4096.0) as usize
        }
        _ => 512,
    };
    (0..=n)
        .map(|k| curve.point(t0 + (t1 - t0) * k as f64 / n as f64))
        .collect()
}

/// A region's loops as polylines (points along each edge).
pub(super) fn loops(regions: &[MaterialRegion]) -> Result<Vec<Vec<Vec<[f64; 2]>>>, String> {
    let mut out = Vec::new();
    for region in regions {
        let mut polylines = Vec::new();
        for l in &region.loops {
            let mut points = Vec::new();
            for edge in &l.edges {
                points.extend(edge_points(edge)?);
            }
            polylines.push(points);
        }
        out.push(polylines);
    }
    Ok(out)
}

/// Whether a point lies in the material of regions given as polylines
/// ([`loops`]).
pub(super) fn in_material(polygons: &[Vec<Vec<[f64; 2]>>], p: [f64; 2]) -> bool {
    polygons.iter().any(|region| {
        region
            .iter()
            .filter(|l| crate::sketch::geometry::polygon_contains(l, p))
            .count()
            % 2
            == 1
    })
}

/// Whether a point lies in the material of a chart's regions.
fn inside(regions: &[MaterialRegion], p: [f64; 2]) -> Result<bool, String> {
    Ok(in_material(&loops(regions)?, p))
}

/// Whether an edge of a panel is joined to the rest of the sheet (a bend's
/// seam), rather than free (its outline or a hole).
pub(super) fn joined(state: &SheetState, domain: SheetDomainRef, edge: &MaterialEdge) -> bool {
    state.joins.iter().any(|port| {
        [&port.first, &port.second]
            .iter()
            .any(|side| side.boundary.domain == domain && side.boundary.piece == edge.piece)
    })
}

/// The lines and arcs of a bead's Flat Pattern drawing (in its panel's
/// chart) kept on its panel's material (mitcad#2682): what runs off the
/// face's edge or over a hole is left out.
pub(crate) fn on_material(
    drawing: &[SegmentGeometry],
    regions: &[MaterialRegion],
) -> Result<Vec<SegmentGeometry>, String> {
    let mut boundary = Vec::new();
    for edge in regions.iter().flat_map(|r| &r.loops).flat_map(|l| &l.edges) {
        let exact = edge
            .curve
            .geometry_piece()
            .ok()
            .and_then(|g| BeadElement::of_geometry(&g));
        match exact {
            Some(piece) => boundary.push(piece),
            // Other curves by their points.
            None => {
                for (start, end) in segments(&edge_points(edge)?) {
                    boundary.push(BeadElement::Line { start, end });
                }
            }
        }
    }
    let polygons = loops(regions)?;
    Ok(crate::sheet::bead::kept_inside(drawing, &boundary, &|p| {
        in_material(&polygons, p)
    }))
}

/// How near a free edge may run along a bead's lip without crossing it.
const LIP_BAND: f64 = 0.01;

const IN_THE_WAY: &str = "other material of the sheet lies in the bead's way: keep flanges, hems \
                          and other parts of the sheet clear of the bead";

const OVERLAP: &str =
    "beads overlap: keep the center lines of beads on a face apart by their widths";

/// How a bead lies on the sheet.
enum Layout {
    /// On its panel alone; `crosses` when it crosses free edges of the
    /// panel (it is then pressed only on the material, [`pressed`]).
    Panel { crosses: bool },
    /// Across bends of its panel (mitcad#2748).
    Across(across::Across),
}

/// The bead must lie on its panel's material, clear of the panel's other
/// beads (`except`: the bead itself, when it is made again). It may cross
/// the panel's free edges (its outline, holes and cutouts, mitcad#2682),
/// but not run along one at its lip. A bead that reaches a bend of its
/// panel runs across it, with the checks of [`across::across`].
fn check_clear(
    state: &SheetState,
    bead: &SheetBead,
    section: &Section,
    except: Option<FeatureUid>,
) -> Result<Layout, String> {
    let patch = state
        .charts
        .iter()
        .find(|p| p.domain == SheetDomainRef::Panel(bead.panel))
        .ok_or("a bead's flat face is no longer a face of the sheet")?;
    let reach = section.reach();
    let step = (reach / 4.0).clamp(0.05, 1.0);
    let paths = bead.polylines(step);
    if paths.iter().all(|p| p.is_empty()) {
        return Err("a bead needs at least one line or arc of a sketch".into());
    }
    let polygons = loops(&patch.regions)?;
    if !paths.iter().flatten().any(|p| in_material(&polygons, *p)) {
        return Err("the bead does not lie on its face: its center lines run off the face".into());
    }
    let along_edge = "an edge or hole of the face runs along the bead's lip: move the bead so \
                      that the edge crosses it or stays clear of it by half its width";
    let mut crosses = false;
    for edge in patch
        .regions
        .iter()
        .flat_map(|r| &r.loops)
        .flat_map(|l| &l.edges)
    {
        let points = edge_points(edge)?;
        let mut nearest = f64::INFINITY;
        for (a, b) in segments(&points) {
            for path in &paths {
                for (c, e) in segments(path) {
                    nearest = nearest.min(segment_distance(a, b, c, e));
                }
            }
        }
        if nearest >= reach + 1e-6 {
            continue;
        }
        if joined(state, patch.domain, edge) {
            return Ok(Layout::Across(across::across(
                state, bead, section, except,
            )?));
        }
        // Along the lip (or a run-out's foot) without crossing it.
        let near = |at: f64| nearest > at - LIP_BAND && nearest < at + 1e-6;
        if near(section.half) || near(reach) {
            return Err(along_edge.into());
        }
        crosses = true;
    }
    // Its own center lines apart, and the other beads of the panel.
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
        if other.panel != bead.panel || Some(overlay.feature) == except {
            continue;
        }
        let Ok(other_section) = other.section.section() else {
            continue;
        };
        let apart = reach + other_section.reach();
        for a in &bead.chains {
            for b in &other.chains {
                if chains_closer(a, b, apart, step) {
                    return Err(OVERLAP.into());
                }
            }
        }
    }
    // Beads of other panels that run across a bend onto this one
    // (mitcad#2748).
    if across::overlaps_across(state, bead, section, except, step) {
        return Err(OVERLAP.into());
    }
    Ok(Layout::Panel { crosses })
}

fn chains_closer(a: &BeadChain, b: &BeadChain, apart: f64, step: f64) -> bool {
    let polylines = |c: &BeadChain| -> Vec<Vec<[f64; 2]>> {
        c.elements.iter().map(|e| e.points(step)).collect()
    };
    let (pa, pb) = (polylines(a), polylines(b));
    pa.iter().any(|p| {
        pb.iter().any(|q| {
            segments(p).any(|(a0, a1)| {
                segments(q).any(|(b0, b1)| segment_distance(a0, a1, b0, b1) < apart + 1e-6)
            })
        })
    })
}

/// The bead's place in 3D on a flat face: the face's chart, the press
/// direction. Points and directions are given in the bead's panel's chart
/// and taken to the face's by `to_chart` (the identity on the panel
/// itself; for a face across a bend, mitcad#2748, the map of the sheet
/// laid flat).
#[derive(Debug, Clone, Copy)]
struct Placed {
    frame: SketchFrame,
    /// From the chart's front plane to the bead's face.
    lift: [f64; 3],
    /// The press direction (`z` of the section).
    press: [f64; 3],
    to_chart: Isometry2,
}

impl Placed {
    fn new(patch: &SheetPatch, bead: &SheetBead) -> Result<Self, String> {
        Self::on(patch, bead, Isometry2::IDENTITY)
    }

    pub(super) fn on(
        patch: &SheetPatch,
        bead: &SheetBead,
        to_chart: Isometry2,
    ) -> Result<Self, String> {
        let (frame, parity) = plane(patch)?;
        let t = bead.section.thickness;
        let material = scale(frame.normal(), parity.sign());
        let back = bead.side == SheetReferenceSide::Back;
        let lift = if back { scale(material, t) } else { [0.0; 3] };
        // Pressed in from the front: towards the back; from the back:
        // towards the front; standing out, the other way.
        let press = scale(
            material,
            if across::towards_back(bead) {
                1.0
            } else {
                -1.0
            },
        );
        Ok(Self {
            frame,
            lift,
            press,
            to_chart,
        })
    }

    pub(super) fn point(&self, p: [f64; 2]) -> [f64; 3] {
        add(self.frame.point(self.to_chart.point(p)), self.lift)
    }

    pub(super) fn vector(&self, v: [f64; 2]) -> [f64; 3] {
        let m = self.to_chart;
        let v = [
            v[0] * m.x_axis[0] + v[1] * m.y_axis[0],
            v[0] * m.x_axis[1] + v[1] * m.y_axis[1],
        ];
        add(
            scale(self.frame.x_axis, v[0]),
            scale(self.frame.y_axis, v[1]),
        )
    }

    /// The frame a line's section is swept from: at `start`, across the
    /// line and along the press direction.
    pub(super) fn line_frame(
        &self,
        start: [f64; 2],
        end: [f64; 2],
        start_ext: f64,
    ) -> Result<(SketchFrame, [f64; 3]), String> {
        let along = unit3(self.vector(sub2(end, start)))?;
        let across = cross(self.press, along);
        Ok((
            SketchFrame {
                origin: sub(self.point(start), scale(along, start_ext)),
                x_axis: across,
                y_axis: self.press,
            },
            along,
        ))
    }
}

/// Where a part of a bead lies now: on a flat face, or in a folded bend.
enum Place {
    Flat(Placed),
    Bend(across::BendPlace),
}

/// The flat face a part, corner or end of a bead lies on.
fn flat_place(
    places: &BTreeMap<SheetDomainRef, Place>,
    domain: SheetDomainRef,
) -> Result<&Placed, String> {
    match places.get(&domain) {
        Some(Place::Flat(placed)) => Ok(placed),
        _ => Err(UNMADE.to_owned()),
    }
}

pub(super) fn unit3(v: [f64; 3]) -> Result<[f64; 3], String> {
    mitcad_vec3::unit(v).ok_or_else(|| UNMADE.to_owned())
}

/// A closed region of section curve pieces and the straight lines through
/// `closing` back to the first piece's start, its segments keyed from
/// `base + 1`.
pub(super) fn region(
    pieces: &[Piece],
    closing: &[[f64; 2]],
    base: u32,
) -> Result<ProfileRegion, String> {
    let mut geometry: Vec<SegmentGeometry> = pieces.iter().map(Piece::geometry).collect();
    let mut at = pieces.last().ok_or(UNMADE)?.end();
    let first = pieces[0].start();
    for &p in closing.iter().chain(std::iter::once(&first)) {
        geometry.push(SegmentGeometry::Line { start: at, end: p });
        at = p;
    }
    let segments: Vec<ProfileSegment> = geometry
        .into_iter()
        .enumerate()
        .map(|(j, geometry)| {
            let key: SegmentKey = format!("c{}", base + 1 + j as u32)
                .parse()
                .map_err(|_| UNMADE.to_owned())?;
            Ok(ProfileSegment { key, geometry })
        })
        .collect::<Result<_, String>>()?;
    let key = RegionKey::new(segments.iter().map(|s| s.key.clone())).ok_or(UNMADE)?;
    Ok(ProfileRegion {
        key,
        loops: vec![ProfileLoop { segments }],
    })
}

/// The two tools of a bead in its panel's current place (and, across
/// bends, in the current places of the faces it runs on): the one joined
/// and the one cut.
fn tools<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    state: &SheetState,
    patch: &SheetPatch,
    bead: &SheetBead,
    section: &Section,
    feature: FeatureUid,
    layout: &Layout,
) -> Result<(K::Shape, K::Shape), String> {
    let k = ctx.kernel;
    let kernel = |e: crate::kernel::KernelError| e.to_string();
    let home = SheetDomainRef::Panel(bead.panel);
    let across = match layout {
        Layout::Across(a) => Some(a),
        Layout::Panel { .. } => None,
    };
    let mut places = BTreeMap::new();
    places.insert(home, Place::Flat(Placed::new(patch, bead)?));
    if let Some(a) = across {
        for domain in &a.domains {
            if *domain != home {
                places.insert(*domain, a.place(state, bead, *domain)?);
            }
        }
    }
    let flat = |domain: SheetDomainRef| flat_place(&places, domain);
    let t = bead.section.thickness;
    // A tight bend leaves less room past the face's surface (mitcad#2748).
    let e = across.map_or(t / 2.0, |a| a.margin);
    let (half, level) = (section.half, section.other_level);
    let face_full = |base| region(&section.face, &[[half, -e], [-half, -e]], base);
    let other_full = |base| {
        region(
            &section.other,
            &[[half, level - e], [-half, level - e]],
            base,
        )
    };
    let face_half = |base| region(&section.face_half, &[[half, -e], [0.0, -e]], base);
    let other_half = |base| {
        region(
            &section.other_half,
            &[[half, level - e], [0.0, level - e]],
            base,
        )
    };
    let mut face_tools = Vec::new();
    let mut other_tools = Vec::new();
    let mut element = 0u32;
    let mut next = || {
        element += 1;
        1000 * element
    };
    let run_out = bead.section.ends == BeadEnd::RunOut;
    let foot = section.foot();
    let whole = [across::Part {
        domain: home,
        from: 0.0,
        to: 1.0,
    }];
    for (c, chain) in bead.chains.iter().enumerate() {
        let n = chain.elements.len();
        // Each element's parts, by the face each runs on.
        let parts_of: Vec<&[across::Part]> = (0..n)
            .map(|i| across.map_or(&whole[..], |a| a.parts[c][i].as_slice()))
            .collect();
        for (i, element) in chain.elements.iter().enumerate() {
            let parts = parts_of[i];
            for (j, part) in parts.iter().enumerate() {
                let piece = &if part.from == 0.0 && part.to == 1.0 {
                    *element
                } else {
                    element.part(part.from, part.to)
                };
                let base = next();
                let (face, other) = (face_full(base)?, other_full(base + 500)?);
                // Turned about a folded bend's axis (mitcad#2748).
                if let Some(Place::Bend(bend)) = places.get(&part.domain) {
                    let (frame, axis, angle) = bend.turn(piece)?;
                    for (region, into) in [(&face, &mut face_tools), (&other, &mut other_tools)] {
                        into.push(
                            k.revolve(&RevolveSpec {
                                feature,
                                frame,
                                regions: std::slice::from_ref(region),
                                axis,
                                angle1: angle,
                                angle2: None,
                                target: None,
                            })
                            .map_err(kernel)?,
                        );
                    }
                    continue;
                }
                let placed = flat(part.domain)?;
                let tool = |region: &ProfileRegion,
                            start_ext: f64,
                            end_ext: f64|
                 -> Result<K::Shape, String> {
                    match *piece {
                        BeadElement::Line { start, end } => {
                            let (frame, along) = placed.line_frame(start, end, start_ext)?;
                            k.extrude(&ExtrudeSpec {
                                feature,
                                frame,
                                regions: std::slice::from_ref(region),
                                direction: along,
                                start: 0.0,
                                end: piece.length() + start_ext + end_ext,
                            })
                            .map_err(kernel)
                        }
                        BeadElement::Arc {
                            center,
                            radius,
                            start,
                            sweep,
                        } => {
                            let from = [
                                center[0] + radius * start.cos(),
                                center[1] + radius * start.sin(),
                            ];
                            let radial = unit3(placed.vector(sub2(from, center)))?;
                            let along = unit3(placed.vector(piece.start_tangent()))?;
                            k.revolve(&RevolveSpec {
                                feature,
                                frame: SketchFrame {
                                    origin: placed.point(from),
                                    x_axis: radial,
                                    y_axis: placed.press,
                                },
                                regions: std::slice::from_ref(region),
                                axis: Axis {
                                    origin: placed.point(center),
                                    direction: cross(radial, along),
                                },
                                angle1: sweep.abs().min(TAU),
                                angle2: None,
                                target: None,
                            })
                            .map_err(kernel)
                        }
                    }
                };
                // A run-out's line reaches past its end to the ramp's foot; a
                // line across bends has its ends in its first and last parts.
                let open_start = run_out && !chain.closed && i == 0 && j == 0;
                let open_end = run_out && !chain.closed && i == n - 1 && j + 1 == parts.len();
                let start_ext = if open_start { foot + e } else { 0.0 };
                let end_ext = if open_end { foot + e } else { 0.0 };
                let mut face_tool = tool(&face, start_ext, end_ext)?;
                let mut other_tool = tool(&other, start_ext, end_ext)?;
                for (end, (open, point, into_bead)) in [
                    (open_start, piece.start(), piece.start_tangent()),
                    (open_end, piece.end(), scale2(piece.end_tangent(), -1.0)),
                ]
                .into_iter()
                .enumerate()
                {
                    if !open {
                        continue;
                    }
                    let length = piece.length() + foot + 2.0 * t;
                    // The ramps at the two ends of one line are named apart.
                    let keys = base + 100 * end as u32;
                    let (lf, lo) = ramps(
                        ctx, placed, section, feature, point, into_bead, length, keys,
                    )?;
                    face_tool = common(ctx, &face_tool, &lf)?;
                    other_tool = common(ctx, &other_tool, &lo)?;
                }
                face_tools.push(face_tool);
                other_tools.push(other_tool);
            }
        }
        // The face a corner or an end lies on: its part's.
        let start_face = parts_of[0].first().map_or(home, |p| p.domain);
        let end_face = parts_of[n - 1].last().map_or(home, |p| p.domain);
        // Corners and round ends: the half section turned about the point.
        let mut dish = |placed: &Placed,
                        point: [f64; 2],
                        from: [f64; 3],
                        axis: [f64; 3],
                        angle: f64|
         -> Result<(), String> {
            let base = next();
            for (region, into) in [
                (face_half(base)?, &mut face_tools),
                (other_half(base + 500)?, &mut other_tools),
            ] {
                into.push(
                    k.revolve(&RevolveSpec {
                        feature,
                        frame: SketchFrame {
                            origin: placed.point(point),
                            x_axis: from,
                            y_axis: placed.press,
                        },
                        regions: std::slice::from_ref(&region),
                        axis: Axis {
                            origin: placed.point(point),
                            direction: axis,
                        },
                        angle1: angle,
                        angle2: None,
                        target: None,
                    })
                    .map_err(kernel)?,
                );
            }
            Ok(())
        };
        let joints = if chain.closed { n } else { n - 1 };
        for (j, parts) in parts_of.iter().enumerate().take(joints) {
            let (a, b) = (&chain.elements[j], &chain.elements[(j + 1) % n]);
            let bend = turn(a, b);
            if bend.abs() < SMOOTH {
                continue;
            }
            let placed = flat(parts.last().map_or(home, |p| p.domain))?;
            let (t1, t2) = (
                unit3(placed.vector(a.end_tangent()))?,
                unit3(placed.vector(b.start_tangent()))?,
            );
            let left = dot(cross(t1, t2), placed.press).signum();
            // From the end of `a` on the corner's outer side, round to the
            // start of `b`.
            let outer = scale(cross(placed.press, t1), -left);
            dish(
                placed,
                a.end(),
                outer,
                scale(placed.press, left),
                bend.abs(),
            )?;
        }
        if !chain.closed && !run_out {
            let (first, last) = (&chain.elements[0], &chain.elements[n - 1]);
            for (face, point, outward) in [
                (end_face, last.end(), last.end_tangent()),
                (
                    start_face,
                    first.start(),
                    scale2(first.start_tangent(), -1.0),
                ),
            ] {
                let placed = flat(face)?;
                let outward = unit3(placed.vector(outward))?;
                let side = cross(placed.press, outward);
                dish(placed, point, side, cross(side, outward), PI)?;
            }
        }
    }
    let unite = |tools: &[K::Shape]| -> Result<K::Shape, String> {
        let refs: Vec<&K::Shape> = tools.iter().collect();
        k.unite(&refs).map_err(kernel)
    };
    let (face, other) = (unite(&face_tools)?, unite(&other_tools)?);
    Ok(match bead.section.direction {
        crate::sheet::bead::BeadDirection::Out => (face, other),
        crate::sheet::bead::BeadDirection::In => (other, face),
    })
}

/// The regions under a run-out's ramp, for the face's tool and the
/// other's, swept across the bead at the end `point` (`into_bead` the
/// center line's direction from it into the bead), `length` along it.
#[allow(clippy::too_many_arguments)]
fn ramps<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    placed: &Placed,
    section: &Section,
    feature: FeatureUid,
    point: [f64; 2],
    into_bead: [f64; 2],
    length: f64,
    base: u32,
) -> Result<(K::Shape, K::Shape), String> {
    let t = section.other_level.abs();
    let x0 = -section.foot();
    let depth = section.ramp.last().ok_or(UNMADE)?.end()[1];
    let level = section.other_level;
    let far = length.max(section.crown() + t);
    let face = region(
        &section.ramp,
        &[[far, depth], [far, -t], [x0 - t, -t], [x0 - t, 0.0]],
        base + 200,
    )?;
    let other = region(
        &section.ramp_other,
        &[
            [far, depth + level],
            [far, level - t],
            [x0 - t, level - t],
            [x0 - t, level],
        ],
        base + 700,
    )?;
    let along = unit3(placed.vector(into_bead))?;
    let across = cross(along, placed.press);
    let wide = section.half + t;
    let mut out = Vec::new();
    for region in [face, other] {
        out.push(
            ctx.kernel
                .extrude(&ExtrudeSpec {
                    feature,
                    frame: SketchFrame {
                        origin: placed.point(point),
                        x_axis: along,
                        y_axis: placed.press,
                    },
                    regions: std::slice::from_ref(&region),
                    direction: across,
                    start: -wide,
                    end: wide,
                })
                .map_err(|e| e.to_string())?,
        );
    }
    let other = out.pop().expect("two ramps");
    let face = out.pop().expect("two ramps");
    Ok((face, other))
}

/// The common part of a tool and a ramp.
fn common<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    tool: &K::Shape,
    ramp: &K::Shape,
) -> Result<K::Shape, String> {
    let result = ctx
        .kernel
        .boolean(BooleanOp::Intersect, &[tool], ramp)
        .map_err(|e| e.to_string())?;
    single(result, "the bead's run-out could not be made")
}

/// The one solid a boolean leaves of one target.
pub(super) fn single<S>(result: BooleanOutput<S>, failed: &str) -> Result<S, String> {
    if !result.touched.first().copied().unwrap_or(false) {
        return Err(failed.into());
    }
    let mut pieces = result.pieces.into_iter();
    match (pieces.next(), pieces.next()) {
        (Some(piece), None) if !piece.sources.is_empty() => Ok(piece.shape),
        _ => Err(failed.into()),
    }
}

/// The pieces an intersection leaves of a tool cut down to the panel's
/// material: one solid, or several as one compound (a bead across a hole
/// leaves a piece on each side).
fn clipped<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    tool: &K::Shape,
    material: &K::Shape,
    missed: &str,
) -> Result<K::Shape, String> {
    let result = ctx
        .kernel
        .boolean(BooleanOp::Intersect, &[tool], material)
        .map_err(|e| e.to_string())?;
    if !result.touched.first().copied().unwrap_or(false) {
        return Err(missed.into());
    }
    let mut pieces: Vec<K::Shape> = result
        .pieces
        .into_iter()
        .filter(|p| !p.sources.is_empty())
        .map(|p| p.shape)
        .collect();
    match pieces.len() {
        0 => Err(missed.into()),
        1 => Ok(pieces.pop().expect("one piece")),
        _ => ctx.kernel.compound(&pieces).map_err(|e| e.to_string()),
    }
}

/// The panel's chart regions as profiles, their segments keyed apart from
/// the bead's section curves.
fn panel_regions(patch: &SheetPatch) -> Result<Vec<ProfileRegion>, String> {
    let mut key = 990_000u32;
    let mut out = Vec::new();
    for region in &patch.regions {
        let mut loops = Vec::new();
        for l in &region.loops {
            let mut segments = Vec::new();
            for edge in &l.edges {
                key += 1;
                segments.push(ProfileSegment {
                    key: format!("c{key}").parse().map_err(|_| UNMADE.to_owned())?,
                    geometry: edge.curve.geometry_piece()?,
                });
            }
            loops.push(ProfileLoop { segments });
        }
        let keys = loops
            .iter()
            .flat_map(|l: &ProfileLoop| l.segments.iter().map(|s| s.key.clone()));
        out.push(ProfileRegion {
            key: RegionKey::new(keys).ok_or(UNMADE)?,
            loops,
        });
    }
    Ok(out)
}

/// The panel's outline swept through the sheet well past the bead on both
/// sides (what a tool is cut down to), and the panel alone as a plate of
/// the sheet's thickness, in its current place.
fn panel_solids<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    patch: &SheetPatch,
    bead: &SheetBead,
    feature: FeatureUid,
) -> Result<(K::Shape, K::Shape), String> {
    let (frame, parity) = plane(patch)?;
    let regions = panel_regions(patch)?;
    let t = bead.section.thickness;
    let reach = bead.section.depth + 4.0 * t + 1.0;
    let extrude = |direction: [f64; 3], start: f64, end: f64| {
        ctx.kernel
            .extrude(&ExtrudeSpec {
                feature,
                frame,
                regions: &regions,
                direction,
                start,
                end,
            })
            .map_err(|e| e.to_string())
    };
    let prism = extrude(frame.normal(), -reach, reach)?;
    let plate = extrude(scale(frame.normal(), parity.sign()), 0.0, t)?;
    Ok((prism, plate))
}

/// A bead pressed into a sheet ([`pressed`]).
struct Press<S> {
    /// The new solid.
    shape: S,
    /// The volume it removed less the volume it added.
    change: f64,
    /// The volume of the sheet before it.
    before: f64,
    /// For a bead crossing free edges of its panel: the change it makes in
    /// the panel alone (a plate of the panel's outline), which must be the
    /// same; nothing else of the sheet lies in its way then.
    alone: Option<f64>,
}

/// Whether two changes of volume are the same: the volumes are integrals
/// of the whole body, so within a millionth of it.
fn same_change(change: f64, expected: f64, before: f64) -> bool {
    let scale = before.abs().max(expected.abs()).max(1.0);
    (change - expected).abs() <= 1e-6 * scale
}

/// The bead pressed into `shape` (the sheet in its current place). A bead
/// that crosses free edges of its panel (`crosses`, mitcad#2682) has its
/// joined tool cut down to the panel's material first, and is pressed into
/// the panel alone as well. A bead across bends (mitcad#2748) is pressed
/// into the faces it runs on alone as well: the sheet of those faces and
/// the bends between them, without the rest of the sheet.
#[allow(clippy::too_many_arguments)]
fn pressed<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    state: &SheetState,
    bead: &SheetBead,
    section: &Section,
    feature: FeatureUid,
    shape: K::Shape,
    layout: &Layout,
) -> Result<Press<K::Shape>, String> {
    let patch = state
        .charts
        .iter()
        .find(|p| p.domain == SheetDomainRef::Panel(bead.panel))
        .ok_or("a bead's flat face is no longer a face of the sheet")?;
    let (mut join, cut) = tools(ctx, state, patch, bead, section, feature, layout)?;
    let missed = "the bead does not meet its face: the sheet is not where its sketch is";
    let apart = "the bead would cut the sheet apart";
    let volume = |s: &K::Shape| -> Result<f64, String> {
        Ok(ctx
            .kernel
            .mass_properties(s)
            .map_err(|e| e.to_string())?
            .volume)
    };
    let press = |target: &K::Shape, join: &K::Shape| -> Result<K::Shape, String> {
        let joined = single(
            ctx.kernel
                .boolean(BooleanOp::Join, &[target], join)
                .map_err(|e| e.to_string())?,
            missed,
        )?;
        single(
            ctx.kernel
                .boolean(BooleanOp::Cut, &[&joined], &cut)
                .map_err(|e| e.to_string())?,
            apart,
        )
    };
    let mut alone = None;
    match layout {
        Layout::Panel { crosses: true } => {
            let (prism, plate) = panel_solids(ctx, patch, bead, feature)?;
            join = clipped(ctx, &join, &prism, missed)?;
            let pressed_plate = press(&plate, &join)?;
            alone = Some(volume(&plate)? - volume(&pressed_plate)?);
        }
        Layout::Across(across) => {
            let faces = across.faces_alone(ctx, state, bead.section.thickness, feature)?;
            let pressed_faces = press(&faces, &join)?;
            alone = Some(volume(&faces)? - volume(&pressed_faces)?);
        }
        Layout::Panel { crosses: false } => {}
    }
    let result = press(&shape, &join)?;
    let before = volume(&shape)?;
    let change = before - volume(&result)?;
    Ok(Press {
        shape: result,
        change,
        before,
        alone,
    })
}

/// A bead of the sheet made again on a rebuilt solid (the sheet's
/// [`super::cut::with_overlays`]): in its panel's place now, still clear
/// of its face's bends, changing the volume it changed when it was made
/// or, where it crosses free edges of its face (a later cut or hole
/// through it, mitcad#2682), the volume it changes in its panel alone.
/// A bead across bends (mitcad#2748) changes the volume it changes in the
/// faces it runs on alone, which a bend folded or unfolded since changes.
pub(crate) fn remade<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    state: &SheetState,
    overlay: &SheetOverlay,
    bead: &SheetBead,
    shape: K::Shape,
) -> Result<K::Shape, String> {
    let section = bead.section.section()?;
    let layout = check_clear(state, bead, &section, Some(overlay.feature))?;
    let press = pressed(ctx, state, bead, &section, overlay.feature, shape, &layout)?;
    let expected = press.alone.unwrap_or(overlay.removed);
    if !same_change(press.change, expected, press.before) {
        return Err(IN_THE_WAY.into());
    }
    Ok(press.shape)
}

/// A Fold of `panel` along a line (mitcad#2682): its beads on the moving
/// side go to the moving panel `moving`, whose chart keeps the panel's
/// coordinates, so they fold with it; those on the stationary side or
/// beside the line's extent stay. `to_operation` maps the panel's chart to
/// the fold's frame (`x` across the line towards the moving side, `y`
/// along it), the bend strip lies between `tangent` and `far_tangent` in
/// `x`, and the fold cuts across `extent` in `y`. A bead the strip runs
/// through is refused in words.
pub(crate) fn folded_beads(
    state: &mut SheetState,
    panel: PanelId,
    moving: PanelId,
    to_operation: Isometry2,
    tangent: f64,
    far_tangent: f64,
    extent: [f64; 2],
) -> Result<(), String> {
    for overlay in &mut state.overlays {
        let SheetOverlayKind::Bead(bead) = &mut overlay.kind else {
            continue;
        };
        if bead.panel != panel {
            continue;
        }
        let section = bead.section.section()?;
        let reach = section.reach();
        let step = (reach / 4.0).clamp(0.05, 1.0);
        let points: Vec<[f64; 2]> = bead
            .polylines(step)
            .into_iter()
            .flatten()
            .map(|p| to_operation.point(p))
            .collect();
        let low = |k: usize| points.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min);
        let high = |k: usize| {
            points
                .iter()
                .map(|p| p[k])
                .fold(f64::NEG_INFINITY, f64::max)
        };
        let beside =
            high(1) + reach <= extent[0] + TOLERANCE || low(1) - reach >= extent[1] - TOLERANCE;
        if beside || high(0) + reach <= tangent + TOLERANCE {
            continue;
        }
        if low(0) - reach >= far_tangent - TOLERANCE {
            bead.panel = moving;
            continue;
        }
        return Err(
            "the fold's bend runs through a bead: fold clear of the bead by half its width".into(),
        );
    }
    Ok(())
}

// A bead across bends (mitcad#2748).
#[path = "bead_bend.rs"]
mod across;
pub(crate) use across::{on_sheet, reaches_bend};
