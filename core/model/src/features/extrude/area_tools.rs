// SPDX-License-Identifier: MIT
//! An Extrude's New Bodies and New Components (mitcad#7513): the tool of
//! each selected area, as an extrusion of that area alone would make it,
//! with the feature's start, extents, tapers, profile offset, wrap and thin
//! walls. Which area is which, and the bodies made of the tools, are
//! [`super::super::areas`]', shared with Revolve.

use std::borrow::Cow;

use super::super::areas::{
    self, AreaDef, AreaRegions, AreaTools, Labels, Pick, box_of, checked, distinct, numbers_or,
    segment_names,
};
use super::super::path::{self, SketchCurves};
use super::super::{EvalContext, FeatureOutput, SketchOutput};
use super::profile_edges::EXTRUDE_SURFACE_ONLY;
use super::taper_edges::{self, CURVE_GONE, TaperPicks};
use super::thin_source::{edge_frame, edge_pieces};
use super::{Extent, ExtrudeDef, Operation, ProfileRef, Side};
use crate::ids::FeatureUid;
use crate::kernel::Kernel;
use crate::notice::{NoticePlace, said};
use crate::profile::ProfileRegion;
use crate::sweeps::PathCurve;
use crate::topo::EdgeName;
use crate::transform::Transform;
use mitcad_model_base::curves::{curve_ends, join_tolerance_of};
use mitcad_vec3::distance;

impl<P> AreaDef for ExtrudeDef<P> {
    fn area_operation(&self) -> Operation {
        self.operation
    }

    fn area_profiles(&self) -> &[ProfileRef] {
        &self.profiles
    }

    fn area_profiles_mut(&mut self) -> &mut Vec<ProfileRef> {
        &mut self.profiles
    }

    fn picks(&self) -> Vec<Pick<'_>> {
        if let Some(walls) = self.wall_curves() {
            walls
                .curves
                .iter()
                .map(|curve| Pick::Curve {
                    sketch: walls.sketch,
                    curve: *curve,
                })
                .collect()
        } else if let Some(edges) = self.wall_edges().or(self.profile_edges.as_ref()) {
            Pick::of_edges(edges)
        } else {
            Pick::of_curves(&self.profile_curves)
        }
    }

    fn retain_picks(&mut self, stays: &mut dyn FnMut() -> bool) {
        let (mut walls, mut edges) = (None, None);
        if let Some(thin) = &mut self.thin {
            (walls, edges) = (thin.curves.as_mut(), thin.edges.as_mut());
        }
        if let Some(walls) = walls {
            walls.curves.retain(|_| stays());
        } else if let Some(edges) = edges.or(self.profile_edges.as_mut()) {
            edges.edges.retain(|_| stays());
        } else {
            areas::retain_curves(&mut self.profile_curves, stays);
        }
    }

    fn area_store(&self) -> (&[u32], u32) {
        (&self.areas, self.next_area)
    }

    fn area_store_mut(&mut self) -> (&mut Vec<u32>, &mut u32) {
        (&mut self.areas, &mut self.next_area)
    }

    /// The taper edges only the removed areas had go with them.
    fn areas_removed(&mut self, curves: &[String], edges: &[EdgeName]) {
        self.drop_taper_picks(&|curve| curves.iter().any(|c| c == curve), &|edge| {
            edges.contains(edge)
        });
    }
}

impl<P> ExtrudeDef<P> {
    /// Takes picks out of Taper Edges. A side left without any leans no
    /// wall: its taper goes with them.
    fn drop_taper_picks(
        &mut self,
        curve_gone: &dyn Fn(&str) -> bool,
        edge_gone: &dyn Fn(&EdgeName) -> bool,
    ) {
        let Some(taper_edges) = &mut self.taper_edges else {
            return;
        };
        let mut straight = [false; 2];
        for (side, straight) in [&mut taper_edges.side1, &mut taper_edges.side2]
            .into_iter()
            .zip(&mut straight)
        {
            let Some(sets) = side else {
                continue;
            };
            for set in sets.iter_mut() {
                set.curves.retain(|c| !curve_gone(c));
                set.edges.retain(|e| !edge_gone(e));
            }
            sets.retain(|s| !s.curves.is_empty() || !s.edges.is_empty());
            if sets.is_empty() {
                *side = None;
                *straight = true;
            }
        }
        if taper_edges.side1.is_none() && taper_edges.side2.is_none() {
            self.taper_edges = None;
        }
        for (k, straight) in straight.into_iter().enumerate() {
            if straight {
                self.straighten(k);
            }
        }
    }

    /// Takes the taper of side `k` (0 or 1) off; side one's is both sides'
    /// where the extent has one taper.
    fn straighten(&mut self, k: usize) {
        fn side_taper<P>(side: &mut Side<P>) -> &mut Option<P> {
            match side {
                Side::Distance { taper, .. }
                | Side::ToObject { taper, .. }
                | Side::ThroughAll { taper }
                | Side::ToNext { taper } => taper,
            }
        }
        match (&mut self.extent, k) {
            (Extent::TwoSides { side1, .. }, 0) => *side_taper(side1) = None,
            (Extent::TwoSides { side2, .. }, _) => *side_taper(side2) = None,
            (
                Extent::Distance { taper, .. }
                | Extent::ToObject { taper, .. }
                | Extent::ThroughAll { taper, .. }
                | Extent::ToNext { taper }
                | Extent::Symmetric { taper, .. },
                0,
            ) => *taper = None,
            _ => {}
        }
    }
}

impl ExtrudeDef {
    /// The bodies of the areas ([`areas::output`]).
    pub(super) fn areas_output<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
    ) -> Result<FeatureOutput<K::Shape>, String> {
        let uid = ctx.uid;
        let (made, labels) = self.area_tools(ctx, uid, None)?;
        areas::output(ctx, made, labels)
    }

    /// The tools of the areas rebuilt with their profiles moved by
    /// `placement`, together.
    pub(super) fn placed_areas<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        feature: FeatureUid,
        placement: &Transform,
    ) -> Result<K::Shape, String> {
        let (made, _) = self.area_tools(ctx, feature, Some(placement))?;
        areas::together(ctx.kernel, made)
    }

    /// Each area's tool, its faces named after `feature`, for a pattern's
    /// copy moved by `placement`; and for picks without numbers the areas
    /// they make ([`Labels`]), which are then the numbers.
    fn area_tools<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        feature: FeatureUid,
        placement: Option<&Transform>,
    ) -> Result<AreaTools<K::Shape>, String> {
        if let Some(curves) = self.wall_curves() {
            return self.curve_wall_areas(ctx, curves, feature, placement);
        }
        if self.wall_edges().is_some() {
            return self.edge_wall_areas(ctx, feature, placement);
        }
        if let Some(edges) = &self.profile_edges {
            // (Without Taper Edges and a profile offset: its check.)
            let body = Self::source_body(ctx, edges.body, feature, placement)?;
            let (frame, areas, labels) =
                areas::edge_areas(ctx, self, edges, &body, EXTRUDE_SURFACE_ONLY)?;
            let made = areas::make_each(ctx, areas, |ctx, regions| {
                self.tool_with(
                    ctx,
                    &frame,
                    regions,
                    &[],
                    placement.unwrap_or(&Transform::IDENTITY),
                    feature,
                    None,
                    None,
                    None,
                )
            })?;
            return Ok((made, labels));
        }
        let (sketch, areas, labels) = if self.profile_curves.is_empty() {
            let (sketch, areas) = areas::profile_areas(ctx, self)?;
            (sketch, areas, Vec::new())
        } else {
            areas::curve_areas(ctx, self, &self.profile_curves)?
        };
        self.check_taper_curves(&|curve| bounds_one(&areas, curve))?;
        let made = areas::make_each(ctx, areas, |ctx, regions| {
            let def = self.leaning_on(&|curve| {
                regions
                    .iter()
                    .any(|r| segment_names(r).any(|name| name == *curve))
            });
            let regions = match &self.profile_offset {
                None => Cow::Borrowed(regions),
                Some(_) if sketch.developed.is_some() => {
                    return Err(super::OFFSET_ON_CURVED_FACE.to_owned());
                }
                Some(offset) => {
                    Cow::Owned(areas::offset_regions(ctx, &sketch.frame, regions, offset)?)
                }
            };
            def.region_tool(ctx, &sketch, &regions, placement, feature)
        })?;
        Ok((made, labels))
    }

    /// One area's tool of a sketch's `regions`: wrapped onto a face or
    /// raised from the curved face the sketch lies on (not again at a
    /// pattern's copy, which moves such a tool), else swept from the
    /// sketch's plane.
    fn region_tool<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        sketch: &SketchOutput,
        regions: &[ProfileRegion],
        placement: Option<&Transform>,
        feature: FeatureUid,
    ) -> Result<K::Shape, String> {
        if placement.is_none() {
            if let Some(development) = &sketch.developed {
                self.check_developed()?;
                return self.developed_tool(ctx, development, regions);
            }
            if let (Some(face), Extent::Distance { distance, .. }) = (&self.wrap, &self.extent) {
                return self.wrap_tool(ctx, sketch, regions, face, *distance);
            }
        }
        self.tool(
            ctx,
            sketch,
            regions,
            &[],
            placement.unwrap_or(&Transform::IDENTITY),
            feature,
        )
    }

    /// Thin walls along sketch curves: each connected run of the picked
    /// curves by itself.
    fn curve_wall_areas<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        curves: &SketchCurves,
        feature: FeatureUid,
        placement: Option<&Transform>,
    ) -> Result<AreaTools<K::Shape>, String> {
        let sketch = ctx.sketch(curves.sketch)?;
        // (The listed curves first, then those Chain adds.)
        let pieces = curves.curves_on(ctx, &sketch.frame)?;
        let (numbers, labels) = numbers_or(self, || connected(&pieces, curves.curves.len()));
        self.check_taper_curves(&|curve| pieces.iter().any(|p| p.name == *curve))?;
        let areas = distinct(&numbers);
        let several = areas.len() > 1;
        let mut made = Vec::with_capacity(areas.len());
        for area in areas {
            let mut def = self.clone();
            if let Some(own) = def.thin.as_mut().and_then(|t| t.curves.as_mut()) {
                let mut number = numbers.iter();
                own.curves.retain(|_| number.next() == Some(&area));
            }
            let own: Vec<PathCurve> = match def.wall_curves() {
                Some(own) => own.curves_on(ctx, &sketch.frame)?,
                None => Vec::new(),
            };
            let def = def.leaning_on(&|curve| own.iter().any(|p| p.name == *curve));
            let tool = def.tool(
                ctx,
                &sketch,
                &[],
                &[],
                placement.unwrap_or(&Transform::IDENTITY),
                feature,
            );
            made.push(checked(ctx, area, tool, several, || vec![around(&own)])?);
        }
        Ok((made, labels))
    }

    /// Thin walls along body edges: each connected run of the picked edges
    /// by itself, in the plane all of them lie in.
    fn edge_wall_areas<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        feature: FeatureUid,
        placement: Option<&Transform>,
    ) -> Result<AreaTools<K::Shape>, String> {
        let edges = self.wall_edges().ok_or("no edges selected")?;
        let body = Self::source_body(ctx, edges.body, feature, placement)?;
        let (found, pieces) = edge_pieces(ctx, edges, &body)?;
        let frame = edge_frame(ctx, &body, &pieces)?;
        let picks = taper_edges::body_picks(
            self,
            ctx,
            edges.body,
            &body,
            &taper_edges::WallSource::Edges(&found),
        )?;
        let (numbers, labels) = numbers_or(self, || connected(&pieces, pieces.len()));
        let areas = distinct(&numbers);
        let several = areas.len() > 1;
        let mut made = Vec::with_capacity(areas.len());
        for area in areas {
            let mine = |i: usize| numbers.get(i) == Some(&area);
            let own: Vec<PathCurve> = pieces
                .iter()
                .enumerate()
                .filter(|(i, _)| mine(*i))
                .map(|(_, p)| p.clone())
                .collect();
            let (def, picks) = self.leaning_edges(picks.as_ref(), &own);
            let tool = def.tool_with(
                ctx,
                &frame,
                &[],
                &[],
                placement.unwrap_or(&Transform::IDENTITY),
                feature,
                None,
                Some(own.as_slice()),
                picks.as_ref(),
            );
            made.push(checked(ctx, area, tool, several, || {
                let own = edges.edges.iter().enumerate().filter(|(i, _)| mine(*i));
                own.map(|(_, e)| NoticePlace::edge(e.to_string()).in_body(&edges.body.to_string()))
                    .collect()
            })?);
        }
        Ok((made, labels))
    }

    /// Refuses a taper edge that is an edge of no area (`on_an_area`), as
    /// one of no profile is.
    fn check_taper_curves(&self, on_an_area: &dyn Fn(&String) -> bool) -> Result<(), String> {
        for k in 0..2 {
            let picks = self.taper_sets(k).unwrap_or_default();
            for curve in picks.iter().flat_map(|set| &set.curves) {
                if !on_an_area(curve) {
                    return Err(said(
                        CURVE_GONE,
                        format!("curve {curve} bounds none of the extrusion's profiles"),
                    ));
                }
            }
        }
        Ok(())
    }

    /// The definition as an area with the curves `has` says yes to sees it:
    /// with the taper edges it has, and a side with none of them straight.
    fn leaning_on(&self, has: &dyn Fn(&String) -> bool) -> Cow<'_, Self> {
        if self.taper_edges.is_none() {
            return Cow::Borrowed(self);
        }
        let mut def = self.clone();
        def.drop_taper_picks(&|curve| !has(&curve.to_owned()), &|_| false);
        Cow::Owned(def)
    }

    /// [`Self::leaning_on`] for the walls along the edges `own`: the sides'
    /// picks among their curves, and the definition with a side that has
    /// none of them straight.
    fn leaning_edges(
        &self,
        picks: Option<&TaperPicks>,
        own: &[PathCurve],
    ) -> (Cow<'_, Self>, Option<TaperPicks>) {
        let Some(picks) = picks else {
            return (Cow::Borrowed(self), None);
        };
        let mut def = self.clone();
        let mut picks = picks.clone();
        for (k, side) in picks.iter_mut().enumerate() {
            let Some(sets) = side else {
                continue;
            };
            for set in sets.iter_mut() {
                set.curves.retain(|c| own.iter().any(|p| p.name == *c));
            }
            sets.retain(|s| !s.curves.is_empty());
            if sets.is_empty() {
                *side = None;
                def.straighten(k);
            }
        }
        (Cow::Owned(def), Some(picks))
    }
}

/// Whether the curve `name` bounds one of the areas.
fn bounds_one(areas: &[AreaRegions], name: &str) -> bool {
    areas
        .iter()
        .flat_map(|a| &a.regions)
        .any(|r| segment_names(r).any(|segment| segment == *name))
}

/// Which connected run each of the first `listed` curves belongs to: curves
/// that share an end, directly or through others of `pieces`, are one.
fn connected(pieces: &[PathCurve], listed: usize) -> Labels {
    let tolerance = join_tolerance_of(pieces.iter().flat_map(|p| path::samples(&p.curve)));
    let ends: Vec<Option<([f64; 3], [f64; 3])>> =
        pieces.iter().map(|p| curve_ends(&p.curve)).collect();
    let touch = |i: usize, j: usize| match (&ends[i], &ends[j]) {
        (Some((a, b)), Some((c, d))) => [(a, c), (a, d), (b, c), (b, d)]
            .iter()
            .any(|(p, q)| distance(**p, **q) <= tolerance),
        // A closed curve is a run of its own.
        _ => false,
    };
    let mut run: Vec<Option<u32>> = vec![None; pieces.len()];
    let mut runs = 0;
    for first in 0..pieces.len() {
        if run[first].is_some() {
            continue;
        }
        run[first] = Some(runs);
        let mut todo = vec![first];
        while let Some(i) = todo.pop() {
            let next: Vec<usize> = (0..pieces.len())
                .filter(|j| run[*j].is_none() && touch(i, *j))
                .collect();
            for j in next {
                run[j] = Some(runs);
                todo.push(j);
            }
        }
        runs += 1;
    }
    run.into_iter()
        .take(listed)
        .map(Option::unwrap_or_default)
        .collect()
}

/// The box around the curves, as a place.
fn around(pieces: &[PathCurve]) -> NoticePlace {
    box_of(pieces.iter().flat_map(|p| path::samples(&p.curve)))
}
