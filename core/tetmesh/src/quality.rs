// SPDX-License-Identifier: MIT
//! FieldCraft's quality mesher on MitCad's own size field
//! (mitcad#sim-mend-mesh).
//!
//! FieldCraft's `tet::quality_mesh` makes its size field itself, on a grid
//! too coarse for a small fillet on a large body ([`crate::field`]), and
//! takes none from outside; the vendored copy is not changed
//! (`third_party/fieldcraft/README.md`). Its stages are public, so this
//! runs them in its order with the same settings: the constrained
//! tetrahedralisation as a complex, the flat elements first, coarsening,
//! rounds of refinement and smoothing, the improvement, the boundary onto
//! the exact surfaces, the validity gate and the quadratic elements. Edge
//! seeds, which MitCad gives none, are left out. The coarsening, the
//! smoothing, the improvement, the snapping and the quadratic elements are
//! FieldCraft's as well, written again to work on several cores with the same
//! mesh ([`crate::improving`], [`crate::smoothing`], [`crate::quadratic`],
//! mitcad#7201). When the vendored copy is updated, its
//! `quality_mesh` is compared with this.

use fieldcraft_mesh::cdt::TetMesh as CdtMesh;
use fieldcraft_mesh::predicates::Point3;
use fieldcraft_mesh::quality::enclosed_volume;
use fieldcraft_mesh::surface::BoundarySurface;
use fieldcraft_mesh::tet::complex::{IdMap, TetComplex, VertexKind, face_toward, sorted2};
use fieldcraft_mesh::tet::geometry::{AnalyticSurface, Tessellation};
use fieldcraft_mesh::tet::refine::{Context, RefineOptions};
use fieldcraft_mesh::tet::{
    QualityMesh, QualityOptions, QualityReport, TaggedFace, complex_from_cdt, improve, linear_gate,
    ops, refine, smooth,
};
use fieldcraft_mesh::{Error, Result};
use fieldcraft_model::{ElementKind, progress};
use mitcad_vec3::{self as v3, Vec3};

use crate::field::{FieldSettings, local_field, size_field};
use crate::improving::{self, Coarsening};
use crate::smoothing::{self, Boundary, Ground};
use crate::{quadratic, stages};

/// An element of a quality below this is flat, as FieldCraft takes it.
const FLAT: f64 = 1e-6;

/// FieldCraft's coarsening: edges shorter than the first share of the size
/// go, the new ones stay below the second, the worst element round them
/// above the third, in at most six passes.
const COARSEN: Coarsening = Coarsening {
    short: 0.6,
    long: 1.4,
    floor: 0.05,
    passes: 6,
};

/// The most sweeps over the boundary's points when they go onto their
/// surfaces.
const SNAP_SWEEPS: usize = 16;

/// The boundary's points one task finds the place of.
const PLACES: usize = 256;

/// A point this near its place, against `1 + |x|`, is on it.
const ON_SURFACE: f64 = 1e-12;

/// `other` on a thread of its own while this one does `own`; both results.
/// The steps of either see a cancel.
fn beside<A: Send, B>(other: impl FnOnce() -> A + Send, own: impl FnOnce() -> B) -> (A, B) {
    let watched = progress::current();
    std::thread::scope(|scope| {
        let other = scope.spawn(move || progress::scoped(watched, other));
        let own = own();
        match other.join() {
            Ok(other) => (other, own),
            Err(fault) => std::panic::resume_unwind(fault),
        }
    })
}

/// The quality mesh of a constrained tetrahedralisation of `surface`, whose
/// faces' exact surfaces are `analytic` by tag, `global` the largest size,
/// `hollow` the hollow faces' angle ([`FieldSettings::hollow`]).
pub(crate) fn quality_mesh(
    surface: &BoundarySurface,
    cdt: &CdtMesh,
    analytic: Vec<Option<AnalyticSurface>>,
    global: f64,
    options: &QualityOptions,
    hollow: Option<f64>,
) -> Result<QualityMesh> {
    let mut report = QualityReport {
        input: quadratic::stats(&cdt.points, &cdt.tets)?,
        size: global,
        ..QualityReport::default()
    };
    let settings = FieldSettings {
        global,
        options,
        hollow,
    };
    let (made, (geometry, size, controls, plain)) = beside(
        || complex_from_cdt(surface, cdt, &analytic, options),
        || {
            let geometry = Tessellation::new(surface, analytic.clone());
            let size = size_field(surface, &geometry, &settings);
            let controls = local_field(surface, global, options);
            // The faces' points stay on the triangles while the mesh is
            // refined and improved, the curves' go onto the exact ones at
            // once; the finished mesh's all go onto the exact surfaces.
            let plain = Tessellation::new(surface, Vec::new());
            (geometry, size, controls, plain)
        },
    );
    let (mut cx, curve_faces) = made?;
    let ground = Ground {
        size: &size,
        controls: controls.as_ref(),
        boundary: Boundary {
            faces: &plain,
            curves: &geometry,
        },
        curve_faces: &curve_faces,
        cell: global,
    };
    let context = ground.context();
    let exact = Ground {
        boundary: Boundary {
            faces: &geometry,
            curves: &geometry,
        },
        ..ground
    };
    take_out_flat(&mut cx, &context)?;
    smoothing::index_skin(&mut cx, global)?;
    report.collapsed = improving::coarsen(&mut cx, &ground, COARSEN)?;
    stages::mark("coarsened");
    smoothing::index_skin(&mut cx, global)?;
    let refinement = RefineOptions {
        radius_edge: options.radius_edge,
        ..RefineOptions::default()
    };
    progress::stage("Refinement round", Some(options.rounds as f64), "");
    for round in 0..options.rounds {
        progress::count((round + 1) as f64);
        progress::check()?;
        let stats = {
            let _piece = stages::piece("points");
            refine::refine(&mut cx, &context, &refinement)?
        };
        let quiet = stats.interior + stats.boundary == 0;
        let stopped = stats.stopped.clone();
        report.refine.push(stats);
        {
            let _piece = stages::piece("smoothing");
            report.odt_moves += smoothing::delaunay_passes(&mut cx, &ground, options.odt_passes)?;
        }
        if let Some(why) = stopped {
            report.stopped.push(why);
            break;
        }
        if quiet {
            break;
        }
    }
    stages::mark("refined");
    if options.improve {
        // By the faces as they are now.
        smoothing::index_skin(&mut cx, global)?;
        report.improve = improving::improve(&mut cx, &ground, &options.improve_options)?;
        report.stopped.extend(report.improve.stopped.clone());
        stages::mark("improved");
    }
    progress::check()?;
    progress::stage("Snapping to the geometry", None, "");
    {
        let _piece = stages::piece("snapping");
        snap(&mut cx, &exact, &mut report)?;
    }
    let _piece = stages::piece("checks");
    let made = cx.compact()?;
    let boundary: Vec<TaggedFace> = made
        .boundary
        .iter()
        .map(|&(tet, opposite, face)| TaggedFace {
            tet,
            opposite: opposite as u8,
            face,
        })
        .collect();
    report.boundary_volume = boundary_volume(&made.points, &made.tets, &boundary)?;
    let curves: IdMap<(u32, u32), u32> = made
        .curves
        .iter()
        .map(|&((a, b), curve)| (sorted2(a, b), curve))
        .collect();
    // The gate proves the linear mesh while the quadratic one is made of it;
    // what it refuses comes first.
    let (gate, (output, quadratic)) = beside(
        || linear_gate(&made.points, &made.tets, &boundary, report.boundary_volume),
        || {
            (
                quadratic::stats(&made.points, &made.tets),
                quadratic::tet10(
                    &made.points,
                    &made.tets,
                    &boundary,
                    &curves,
                    &curve_faces,
                    &geometry,
                ),
            )
        },
    );
    report.output = output?;
    let gate = gate?;
    report.volume = gate.volume;
    gate.into_result()?;
    let quadratic = quadratic?;
    report.straightened = quadratic.straightened;
    Ok(QualityMesh {
        points: quadratic.points,
        elements: quadratic.elements,
        kind: ElementKind::Tet10,
        boundary,
        report,
    })
}

/// The elements rounding left flat, taken out by flips and else by moving
/// their corners, so that the refinement starts from a valid mesh.
pub(crate) fn take_out_flat(cx: &mut TetComplex, context: &Context<'_>) -> Result<()> {
    let flat = |cx: &TetComplex| -> Vec<(u32, [u32; 4])> {
        cx.live_tets()
            .filter(|(_, corners)| ops::tet_quality(cx, *corners).is_ok_and(|q| q < FLAT))
            .collect()
    };
    let bad: Vec<u32> = flat(cx).into_iter().map(|(tet, _)| tet).collect();
    if bad.is_empty() {
        return Ok(());
    }
    improve::topological_pass(cx, &bad)?;
    for (_, corners) in flat(cx) {
        for v in corners {
            smooth::smooth_vertex(cx, context, v)?;
        }
    }
    Ok(())
}

/// Moves the boundary's points onto their faces' exact surfaces and curves,
/// all the way or part of it, while anything moves; counts in `report`
/// those left off.
pub(crate) fn snap(
    cx: &mut TetComplex,
    exact: &Ground<'_>,
    report: &mut QualityReport,
) -> Result<()> {
    // Where each point belongs, how far off it is and how far counts as on
    // it.
    let places = |cx: &TetComplex, points: &[u32]| {
        fieldcraft_parallel::map_grained(
            points.len(),
            PLACES,
            |i| -> Result<Option<(Point3, f64, f64)>> {
                let x = cx.xyz(points[i])?;
                Ok(exact.context().place(cx.kind(points[i]), x).map(|p| {
                    (
                        p,
                        v3::distance(p.coords(), x),
                        ON_SURFACE * (1.0 + v3::norm(x)),
                    )
                }))
            },
        )
    };
    let mut off: Vec<u32> = (0..cx.point_count() as u32)
        .filter(|&v| {
            cx.is_used(v) && matches!(cx.kind(v), VertexKind::Face(_) | VertexKind::Curve(_))
        })
        .collect();
    let mut settled = false;
    for sweep in 0..SNAP_SWEEPS {
        let mut wanted: Vec<Option<Point3>> = vec![None; cx.point_count()];
        for (&v, place) in off.iter().zip(places(cx, &off)) {
            // The first sweep takes out the last roundings as well.
            wanted[v as usize] = place?
                .filter(|&(_, gap, on)| gap > if sweep == 0 { 0.0 } else { on })
                .map(|(place, ..)| place);
        }
        let moved = smoothing::onto_pass(cx, exact, &wanted)?;
        let mut still = Vec::new();
        for v in off {
            if let Some(place) = wanted[v as usize]
                && cx.xyz(v)? != place.coords()
            {
                still.push(v);
            }
        }
        off = still;
        if moved == 0 {
            settled = true;
            break;
        }
    }
    for place in places(cx, &off) {
        if let Some((_, gap, on)) = place?
            && gap > on
        {
            report.unsnapped += 1;
            report.snap_gap = report.snap_gap.max(gap);
        }
    }
    if !settled && report.unsnapped > 0 {
        report.stopped.push(format!(
            "snapping to the geometry stopped after {SNAP_SWEEPS} sweeps with {} vertices still off it",
            report.unsnapped
        ));
    }
    Ok(())
}

/// The volume the boundary's faces enclose.
fn boundary_volume(points: &[Vec3], tets: &[[u32; 4]], boundary: &[TaggedFace]) -> Result<f64> {
    let mut triangles = Vec::with_capacity(boundary.len());
    for b in boundary {
        let tet = tets
            .get(b.tet as usize)
            .ok_or_else(|| Error::Failed("boundary face of no tetrahedron".into()))?;
        // The face seen from inside its element: outward the other way.
        let [p, q, r] = face_toward(*tet, usize::from(b.opposite));
        triangles.push([p as usize, r as usize, q as usize]);
    }
    enclosed_volume(points, &triangles)
}
