// SPDX-License-Identifier: MIT
//! Features that use a curve of a 3D sketch that Break splits (mitcad#6979):
//! the paths and the lists of curves that name the curve take its pieces in
//! the same edit, so a Pipe still runs its whole path, a Loft still ends in
//! its whole section and a Boundary Surface still closes. A chain selection
//! finds the pieces by itself. A profile picked as a region finds it by its
//! curves, as after a Break in a planar sketch; a reference that takes one
//! curve only (an axis) stays on the curve's first piece.

use super::composite_curve::CompositePick;
use super::cut_tool::CutTool;
use super::intersection_curve::CurveSide;
use super::loft::LoftSectionDef;
use super::path::{CurvePath, HeldPath, SketchCurves, for_each_path};
use super::rib::RibCurves;
use super::sheet_curves::SheetCurves;
use super::sweep::SweptCurves;
use super::{FeatureDef, GeomRef, PathRef};
use crate::ids::{EntityUid, FeatureUid};

/// The pieces of each curve split, after the curve itself.
type Broken = [(EntityUid, Vec<EntityUid>)];

/// Adds each split curve's pieces after it in `curves`. True when any were.
fn with_pieces(curves: &mut Vec<EntityUid>, broken: &Broken) -> bool {
    let before = curves.len();
    for (curve, pieces) in broken {
        if let Some(at) = curves.iter().position(|c| c == curve) {
            let new: Vec<EntityUid> = pieces
                .iter()
                .copied()
                .filter(|p| !curves.contains(p))
                .collect();
            for (k, piece) in new.into_iter().enumerate() {
                curves.insert(at + 1 + k, piece);
            }
        }
    }
    curves.len() > before
}

/// The paths and curve lists of `feature` that name curves of `sketch` take
/// the pieces `broken` split them into. True when any did.
pub fn take_broken_curves(feature: &mut FeatureDef, sketch: FeatureUid, broken: &Broken) -> bool {
    let mut changed = false;
    let _ = for_each_path(feature, &mut |_: &str, held: HeldPath<'_>| {
        // A path of several sources (mitcad#8169).
        let held = match held {
            HeldPath::Curves(CurvePath::Joined(path)) => {
                if !path.chain {
                    changed |= picks_with_pieces(&mut path.joined, sketch, broken);
                }
                return Ok(());
            }
            held => held,
        };
        if let HeldPath::Curves(CurvePath::Spatial(path))
        | HeldPath::Curves(CurvePath::Path(PathRef::Spatial(path)))
        | HeldPath::Ref(PathRef::Spatial(path)) = held
            && path.sketch == sketch
            && !path.chain
        {
            changed |= with_pieces(&mut path.curves, broken);
        }
        Ok(())
    });
    let mut list = |of: FeatureUid, chain: bool, curves: &mut Vec<EntityUid>| {
        if of == sketch && !chain {
            changed |= with_pieces(curves, broken);
        }
    };
    let mut set = |s: &mut SketchCurves| list(s.sketch, s.chain, &mut s.curves);
    match feature {
        FeatureDef::Extrude(extrude) => {
            if let Some(SheetCurves::Sketch(s)) = &mut extrude.curves {
                set(s);
            }
            if let Some(s) = extrude.thin.as_mut().and_then(|t| t.curves.as_mut()) {
                set(s);
            }
            for entry in &mut extrude.profile_curves {
                list(entry.sketch, entry.chain, &mut entry.curves);
            }
        }
        FeatureDef::Revolve(revolve) => {
            if let Some(SheetCurves::Sketch(s)) = &mut revolve.curves {
                set(s);
            }
            for entry in &mut revolve.profile_curves {
                list(entry.sketch, entry.chain, &mut entry.curves);
            }
        }
        FeatureDef::Sweep(sweep) => {
            if let Some(SweptCurves::Sketch(s)) = &mut sweep.curves {
                set(s);
            }
            for entry in &mut sweep.profile_curves {
                list(entry.sketch, entry.chain, &mut entry.curves);
            }
        }
        FeatureDef::Loft(loft) => {
            for section in &mut loft.sections {
                match section {
                    LoftSectionDef::Curves {
                        sketch,
                        curves,
                        chain,
                    } => list(*sketch, *chain, curves),
                    LoftSectionDef::ProfileCurves { entries } => {
                        for entry in entries {
                            list(entry.sketch, entry.chain, &mut entry.curves);
                        }
                    }
                    _ => {}
                }
            }
        }
        FeatureDef::BoundarySurface(surface) => {
            let curves = surface
                .boundary
                .iter_mut()
                .chain(&mut surface.u)
                .chain(&mut surface.v)
                .chain(&mut surface.guides);
            for curve in curves {
                if let Some(of) = curve.sketch {
                    list(of, curve.chain, &mut curve.curves);
                }
            }
        }
        FeatureDef::Patch(patch) => {
            if let Some(filled) = &mut patch.boundary {
                filled.sketch_curves.iter_mut().for_each(set);
            }
        }
        FeatureDef::Rib(rib) => {
            if let RibCurves::Sketch(s) = &mut rib.curves {
                set(s);
            }
        }
        FeatureDef::Web(web) => {
            if let RibCurves::Sketch(s) = &mut web.curves {
                set(s);
            }
        }
        FeatureDef::Helix(helix) => {
            if let Some(s) = &mut helix.curves {
                set(s);
            }
        }
        // A box Envelope of the curve holds its pieces too (mitcad#7911),
        // each a pick of its own.
        FeatureDef::Envelope(envelope) => {
            for (curve, pieces) in broken {
                let held = |c: &EntityUid| {
                    envelope.geometry.iter().any(|picked| {
                        matches!(picked, GeomRef::SketchCurves { sketch: of, curves }
                            if *of == sketch && curves.contains(c))
                    })
                };
                if !held(curve) {
                    continue;
                }
                let new: Vec<GeomRef> = pieces
                    .iter()
                    .filter(|piece| !held(piece))
                    .map(|piece| GeomRef::SketchCurves {
                        sketch,
                        curves: vec![*piece],
                    })
                    .collect();
                changed |= !new.is_empty();
                envelope.geometry.extend(new);
            }
        }
        FeatureDef::IntersectionCurve(curve) => {
            for side in [&mut curve.first, &mut curve.second] {
                if let CurveSide::Sketch(s) = side {
                    set(s);
                }
            }
        }
        FeatureDef::TrimSurface(trim) => {
            if let CutTool::Tool(GeomRef::SketchCurves { sketch, curves }) = &mut trim.tool {
                list(*sketch, false, curves);
            }
        }
        FeatureDef::CompositeCurve(composite) if !composite.chain => {
            changed |= picks_with_pieces(&mut composite.curves, sketch, broken);
        }
        _ => {}
    }
    changed
}

/// A Composite Curve's picks, or a path's of several sources, with the pieces
/// of the broken curves of `sketch` after the piece that kept the id. True
/// when any were added.
fn picks_with_pieces(picks: &mut Vec<CompositePick>, sketch: FeatureUid, broken: &Broken) -> bool {
    let mut changed = false;
    let picked: Vec<EntityUid> = picks
        .iter()
        .filter_map(|pick| match pick {
            CompositePick::SketchCurve { sketch: of, curve } if *of == sketch => Some(*curve),
            _ => None,
        })
        .collect();
    for (curve, pieces) in broken {
        let at = picks.iter().position(|pick| {
            matches!(pick, CompositePick::SketchCurve { sketch: of, curve: c }
                if *of == sketch && c == curve)
        });
        if let Some(at) = at {
            let new: Vec<CompositePick> = pieces
                .iter()
                .filter(|p| !picked.contains(p))
                .map(|p| CompositePick::SketchCurve { sketch, curve: *p })
                .collect();
            changed |= !new.is_empty();
            for (k, pick) in new.into_iter().enumerate() {
                picks.insert(at + 1 + k, pick);
            }
        }
    }
    changed
}
