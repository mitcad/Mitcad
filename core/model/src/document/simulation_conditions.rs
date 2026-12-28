// SPDX-License-Identifier: MIT
//! A study's areas and liquids in the design (mitcad#6151): the outline of
//! the sketch profiles a force or a pressure acts on, where the sketch's
//! component is placed, or that they had when it went with its component's
//! features (mitcad#6653), the faces it lies on, and the level a liquid's
//! surface is at. Found when the study is keyed, checked, solved and drawn,
//! so a load follows its sketch and its liquid the face or plane picked.

use mitcad_fea::LoadArea;
use mitcad_model_base::segments;
use mitcad_tetmesh::{LocalRegion, LocalSize};

use super::Document;
use crate::features::GeomRef;
use crate::ids::{ComponentUid, FeatureUid};
use crate::joints::path_component;
use crate::kernel::Kernel;
use crate::profile::{ProfileLoop, SegmentGeometry};
use crate::simulation::conditions::{
    AreaOutline, LiquidSpec, StudyArea, area_mesh_size, gravity_of, liquid_in_design,
};
use crate::simulation::mesher::AnalysisBody;
use crate::simulation::{LoadSpec, SimulationStudy, StudyKind, StudyLoad};
use crate::topo::{FaceName, RegionKey};

/// The largest turn of an area's outline between its corners: one degree
/// leaves a circle's area 0.005 % small.
const TURN: f64 = std::f64::consts::PI / 180.0;

/// The corners a free curve of an outline is given.
const CURVE_CORNERS: usize = 128;

/// Whether a load of the study acts on an area or by a liquid.
pub(super) fn has_conditions(study: &SimulationStudy) -> bool {
    study
        .loads
        .iter()
        .any(|load| load.area.is_some() || liquid_of(load).is_some())
}

fn liquid_of(load: &StudyLoad) -> Option<&LiquidSpec> {
    match &load.kind {
        LoadSpec::Pressure { liquid, .. } => liquid.as_ref(),
        _ => None,
    }
}

/// Points along a segment of an outline, its ends included, in its own
/// direction.
fn along(geometry: &SegmentGeometry) -> Vec<[f64; 2]> {
    use std::f64::consts::TAU;
    let on_ellipse = |center: [f64; 2], [a, b]: [f64; 2], rotation: f64, from: f64, to: f64| {
        let to = if to <= from { to + TAU } else { to };
        let count = ((to - from) / TURN).ceil().max(1.0) as usize;
        let (sin, cos) = rotation.sin_cos();
        (0..=count)
            .map(|i| {
                let t = from + (to - from) * i as f64 / count as f64;
                let (x, y) = (a * t.cos(), b * t.sin());
                [center[0] + x * cos - y * sin, center[1] + x * sin + y * cos]
            })
            .collect()
    };
    match geometry {
        SegmentGeometry::Line { start, end } => vec![*start, *end],
        SegmentGeometry::Arc {
            center,
            radius,
            start_angle,
            end_angle,
        } => on_ellipse(*center, [*radius; 2], 0.0, *start_angle, *end_angle),
        SegmentGeometry::Circle {
            center,
            radius,
            start,
        } => on_ellipse(*center, [*radius; 2], 0.0, *start, *start + TAU),
        SegmentGeometry::Ellipse {
            center,
            major_radius,
            minor_radius,
            rotation,
        } => on_ellipse(*center, [*major_radius, *minor_radius], *rotation, 0.0, TAU),
        SegmentGeometry::EllipseArc {
            center,
            major_radius,
            minor_radius,
            rotation,
            start_angle,
            end_angle,
        } => on_ellipse(
            *center,
            [*major_radius, *minor_radius],
            *rotation,
            *start_angle,
            *end_angle,
        ),
        SegmentGeometry::BSpline { .. } => segments::sample(geometry, CURVE_CORNERS),
    }
}

/// The curves of a loop, in order round it.
fn curves(outline: &ProfileLoop) -> Vec<SegmentGeometry> {
    let segments = outline.segments.iter();
    segments.map(|segment| segment.geometry.clone()).collect()
}

/// A closed outline as the corners of a polygon.
fn polygon(outline: &[SegmentGeometry]) -> Vec<[f64; 2]> {
    let mut corners = Vec::new();
    let reversed = SegmentGeometry::reversed_round(&outline.iter().collect::<Vec<_>>());
    for (curve, reversed) in outline.iter().zip(reversed) {
        let mut points = along(curve);
        if reversed {
            points.reverse();
        }
        // The next segment begins where this one ends.
        points.pop();
        corners.append(&mut points);
    }
    corners
}

/// Makes a body's mesh finer on the areas of the loads that lie on it,
/// unless the study gives the faces a size of their own.
/// So it is where a drop study's ball hits it (mitcad#6432) and under the
/// heads of bolt connectors (mitcad#6634).
pub(super) fn finer_on_areas(study: &SimulationStudy, body: &mut AnalysisBody) {
    crate::simulation::drop::finer_where_hit(study, body);
    crate::simulation::bolt_mesh::finer_under_heads(study, body);
    for load in &study.loads {
        let Some(area) = load.area.as_ref().and_then(|a| a.applied.as_ref()) else {
            continue;
        };
        let sized = study
            .mesh
            .local
            .iter()
            .any(|local| local.at.faces.iter().any(|f| load.at.faces.contains(f)));
        let surface = &body.surface.triangulation;
        let lies = surface
            .triangles
            .iter()
            .any(|t| area.covers(&t.map(|i| surface.points[i as usize])) > 0.0);
        if sized || !lies {
            continue;
        }
        let (size, places) = area_mesh_size(area);
        let size = size.max(body.sizes.min_size.unwrap_or(0.0));
        body.sizes.local.push(LocalSize {
            region: LocalRegion::Points(places),
            size,
        });
    }
}

impl<K: Kernel> Document<K> {
    /// Finds the study's areas and liquids in the design. One that cannot
    /// be found stays unfound: the check names it, and the solve refuses
    /// through the check.
    pub(super) fn apply_simulation_conditions(&self, study: &mut SimulationStudy) {
        let gravity = gravity_of(study);
        let tolerance = study.contact_tolerance;
        for load in &mut study.loads {
            if let Some(area) = &mut load.area {
                area.applied = self.area_in_design(area, tolerance).ok();
            }
            if let LoadSpec::Pressure {
                liquid: Some(liquid),
                ..
            } = &mut load.kind
            {
                liquid.applied = self.liquid_level(liquid, gravity).ok();
            }
        }
    }

    /// The outline of a sketch's profiles, in its component's coordinates.
    pub(super) fn area_outline(
        &self,
        sketch: FeatureUid,
        regions: &[RegionKey],
    ) -> Result<AreaOutline, String> {
        let mut frame = None;
        let mut loops = Vec::new();
        for region in regions {
            let (own, pieces, _) = self
                .profile_pieces(sketch, region)
                .ok_or("its profile is no longer in its sketch; pick the area again")?;
            frame = Some(own);
            loops.extend(pieces.iter().flat_map(|p| &p.loops).map(curves));
        }
        let frame = frame.ok_or("its area names no profile")?;
        Ok(AreaOutline {
            origin: frame.origin,
            x_axis: frame.x_axis,
            y_axis: frame.y_axis,
            loops,
        })
    }

    /// An area's outline where its sketch, or what it kept of one, is in
    /// the design.
    fn area_in_design(&self, area: &StudyArea, tolerance: f64) -> Result<LoadArea, String> {
        let (path, outline) = match (area.sketch, &area.outline) {
            (Some(sketch), _) => {
                let given = Some(&area.occurrence).filter(|path| !path.is_empty());
                let path =
                    self.analysis_occurrence(&GeomRef::Datum(sketch), given, "area's sketch")?;
                (path, self.area_outline(sketch, &area.regions)?)
            }
            (None, Some(outline)) => {
                path_component(self.assembly(), ComponentUid::ROOT, &area.occurrence.0).map_err(
                    |_| "the component its area was drawn in is gone; pick the area again",
                )?;
                (area.occurrence.clone(), outline.clone())
            }
            (None, None) => return Err("its area names no sketch".to_owned()),
        };
        let placed = outline.placed(&self.path_transform(&path.0));
        LoadArea::new(
            placed.origin,
            placed.x_axis,
            placed.y_axis,
            &placed.loops.iter().map(|l| polygon(l)).collect::<Vec<_>>(),
            tolerance.max(1e-6),
        )
        .ok_or_else(|| "its profile encloses no area".to_owned())
    }

    /// A liquid with its surface in the design.
    fn liquid_level(
        &self,
        liquid: &LiquidSpec,
        gravity: [f64; 3],
    ) -> Result<mitcad_fea::Liquid, String> {
        let surface = match &liquid.surface {
            Some(reference) => {
                let plane = self
                    .analysis_plane(reference, liquid.occurrence.as_ref())
                    .map_err(|why| format!("the liquid's surface: {why}"))?;
                let normal = mitcad_vec3::cross(plane.x_axis, plane.y_axis);
                Some((plane.origin, normal))
            }
            None => None,
        };
        liquid_in_design(liquid, surface, gravity)
    }

    /// Gives each load on an area that names no faces those it lies on; why
    /// a load's area cannot act, in words.
    pub(super) fn fill_area_faces(&self, study: &mut SimulationStudy) -> Vec<String> {
        let mut problems = Vec::new();
        if study
            .loads
            .iter()
            .all(|l| l.area.as_ref().is_none_or(|a| a.applied.is_none()))
        {
            return problems;
        }
        let bodies: Vec<_> = study
            .bodies
            .iter()
            .map(|body| {
                self.simulation_body_shape(body)
                    .and_then(Result::ok)
                    .and_then(|shape| self.glyph_body(&shape, &[]))
                    .unwrap_or_default()
            })
            .collect();
        for load in &mut study.loads {
            let Some(area) = load.area.as_ref().and_then(|a| a.applied.as_ref()) else {
                continue;
            };
            let mut found: Vec<FaceName> = Vec::new();
            let mut on_bodies = 0;
            let mut unnamed = false;
            for body in &bodies {
                let mut faces: Vec<u32> = body
                    .triangles
                    .iter()
                    .zip(&body.faces)
                    .filter(|(t, _)| {
                        area.covers(&t.map(|i| body.points[i as usize])) > 1e-9 * area.area()
                    })
                    .map(|(_, face)| *face)
                    .collect();
                faces.sort_unstable();
                faces.dedup();
                let before = found.len();
                for face in faces {
                    let names = body.face_names.get(face as usize);
                    match names.and_then(|names| {
                        names
                            .iter()
                            .find(|n| load.at.faces.is_empty() || load.at.faces.contains(n))
                    }) {
                        Some(name) => found.push(name.clone()),
                        None => unnamed |= load.at.faces.is_empty(),
                    }
                }
                on_bodies += usize::from(found.len() > before);
            }
            let name = &load.name;
            if found.is_empty() {
                problems.push(if !load.at.faces.is_empty() {
                    format!(
                        "load {name}: its area does not lie on its faces; pick the face the sketch lies on"
                    )
                } else if unnamed {
                    format!("load {name}: its area lies on a face without a name")
                } else {
                    format!(
                        "load {name}: its area lies on no face of the study's bodies; draw the sketch on the face it loads"
                    )
                });
            } else if load.at.faces.is_empty() {
                if on_bodies > 1 {
                    problems.push(format!(
                        "load {name}: its area lies on faces of more than one body; pick the face it acts on too"
                    ));
                }
                load.at.faces = found;
            }
        }
        problems
    }

    /// The faces a load's area lies on, for a load that names none; none
    /// when the area is not in the design or lies on no face.
    pub(super) fn faces_under_area(
        &self,
        study: &SimulationStudy,
        load: &StudyLoad,
    ) -> Vec<FaceName> {
        let mut alone = study.clone();
        alone.loads = vec![load.clone()];
        self.apply_simulation_conditions(&mut alone);
        self.fill_area_faces(&mut alone);
        alone.loads.swap_remove(0).at.faces
    }

    /// `study` with its loads' areas in the design and the faces they lie
    /// on, for a mesh made finer there ([`finer_on_areas`]); none when no
    /// load has an area, no ball hits the bodies and no head presses them.
    pub(super) fn study_on_areas(&self, study: &SimulationStudy) -> Option<SimulationStudy> {
        let struck = study.kind == StudyKind::Drop && study.drop.ball.is_some();
        let bolted = crate::simulation::bolt_mesh::has_heads(study);
        if !struck && !bolted && study.loads.iter().all(|load| load.area.is_none()) {
            return None;
        }
        let mut placed = study.clone();
        self.apply_simulation_conditions(&mut placed);
        self.fill_area_faces(&mut placed);
        Some(placed)
    }

    /// Why a study cannot be kept for an area or a liquid given now. Loads
    /// the design's studies have as they are do not count: when the design
    /// has moved away from one, the study can still be edited.
    pub(super) fn simulation_condition_refusal(&self, study: &SimulationStudy) -> Option<String> {
        if !has_conditions(study) {
            return None;
        }
        let mut given = study.clone();
        given.loads.retain(|load| {
            // Liquids press along it.
            matches!(load.kind, LoadSpec::Gravity { .. })
                || !self
                    .simulation_studies()
                    .iter()
                    .any(|kept| kept.loads.contains(load))
        });
        self.simulation_condition_problems(&given)
            .into_iter()
            .next()
    }

    /// Why the study's areas and liquids cannot be applied, in words.
    pub(super) fn simulation_condition_problems(&self, study: &SimulationStudy) -> Vec<String> {
        if !has_conditions(study) {
            return Vec::new();
        }
        let mut placed = self.simulation_study_in_design(study).into_owned();
        let gravity = gravity_of(&placed);
        let tolerance = placed.contact_tolerance;
        let mut problems = Vec::new();
        for load in &placed.loads {
            let area = load
                .area
                .as_ref()
                .and_then(|area| self.area_in_design(area, tolerance).err());
            let liquid = liquid_of(load).and_then(|l| self.liquid_level(l, gravity).err());
            for why in area.into_iter().chain(liquid) {
                problems.push(format!("load {}: {why}", load.name));
            }
        }
        problems.extend(self.fill_area_faces(&mut placed));
        problems
    }
}
