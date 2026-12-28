// SPDX-License-Identifier: MIT
//! Accessibility Analysis kept in the document (mitcad#2638): the faces of
//! bodies by whether a tool reaches them from a direction or from a plane,
//! with the rest of the design as obstacles, listed in the browser's
//! Analysis folder and saved in the design file as the other analyses
//! (`analyses.rs`). The faces are worked out by the
//! `accessibility_analysis` query (`crate::accessibility`); here are the
//! definition, its checks and what it refers to at the timeline marker:
//! where the tool comes from and which placed bodies are in its way.

use serde::{Deserialize, Serialize};

use super::{Document, MeasurePick};
use crate::accessibility::Approach;
use crate::features::geom_ref::GeomRef;
use crate::features::{OccurrencePath, is_false};
use crate::ids::{BodyUid, ComponentUid};
use crate::joints::path_component;
use crate::kernel::Kernel;
use crate::transform::Transform;

/// How an Accessibility Analysis' tool comes to the faces.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessMethod {
    /// From far away along a direction.
    #[default]
    Direction,
    /// From a plane, square to it, on either side.
    Plane,
}

fn is_direction(method: &AccessMethod) -> bool {
    *method == AccessMethod::Direction
}

fn is_zero(value: &f64) -> bool {
    *value == 0.0
}

/// An Accessibility Analysis (mitcad#2638): each face of `bodies` by
/// whether a ray (or, with a tool radius, a ball) reaches it from the
/// approach without meeting the obstacles: accessible, partly accessible or
/// not accessible ([`crate::accessibility`]). The bodies are analysed where
/// Print Analysis analyses them ([`Document::print_placements`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccessibilityAnalysis {
    pub bodies: Vec<BodyUid>,
    /// Direction (the default) or Plane.
    #[serde(default, skip_serializing_if = "is_direction")]
    pub method: AccessMethod,
    /// The direction method's direction, towards the tool: a plane's
    /// normal or a line's direction, as Draft Analysis' pull; none: the
    /// design's +Z. Follows the model by its topological name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<GeomRef>,
    /// The plane method's plane: an origin or construction plane, a planar
    /// face or a fixed plane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane: Option<GeomRef>,
    /// The direction's or the plane's occurrence, from the design root, as
    /// a section's `occurrence`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<OccurrencePath>,
    /// The direction reversed (the direction method only).
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip: bool,
    /// The tool's radius, mm, 0 or more: 0 is a ray.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub tool_radius: f64,
    /// The bodies in the way besides the analysed ones: bodies (a body, or
    /// a body as one occurrence places it) and components (an occurrence
    /// alone: every body it places); none: every shown body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub obstacles: Option<Vec<MeasurePick>>,
}

impl AccessibilityAnalysis {
    /// Why the settings cannot be kept, if they cannot (not the geometry).
    pub fn check(&self) -> Result<(), String> {
        if self.bodies.is_empty() {
            return Err("the accessibility analysis needs a body".to_owned());
        }
        check_tool_radius(self.tool_radius)?;
        match self.method {
            AccessMethod::Direction => {
                if self.plane.is_some() {
                    return Err(
                        "the direction method takes a direction, not a plane: pick the plane \
                         method for a plane"
                            .to_owned(),
                    );
                }
            }
            AccessMethod::Plane => {
                if self.plane.is_none() {
                    return Err("the plane method needs a plane".to_owned());
                }
                if self.direction.is_some() || self.flip {
                    return Err(
                        "the plane method reaches the faces from both sides of the plane: it \
                         takes no direction and no flip"
                            .to_owned(),
                    );
                }
            }
        }
        for pick in self.obstacles.iter().flatten() {
            check_obstacle_pick(pick)?;
        }
        Ok(())
    }
}

/// Why a tool radius (mm) is not one: finite and not negative.
pub fn check_tool_radius(radius: f64) -> Result<(), String> {
    if radius >= 0.0 && radius.is_finite() {
        Ok(())
    } else {
        Err(format!(
            "the tool radius must be zero or more, got {radius}"
        ))
    }
}

/// Why a pick cannot be an obstacle: an obstacle is a body or a component,
/// not a face, an edge, a vertex or a datum.
pub fn check_obstacle_pick(pick: &MeasurePick) -> Result<(), String> {
    if pick.face.is_some() || pick.edge.is_some() || pick.vertex.is_some() || pick.datum.is_some() {
        return Err(
            "an obstacle is a body or a component, not a face, an edge, a vertex or a datum"
                .to_owned(),
        );
    }
    if pick.body.is_none() && pick.occurrence.is_none() {
        return Err("an obstacle needs a body, or a component's occurrence".to_owned());
    }
    Ok(())
}

impl<K: Kernel> Document<K> {
    /// Where an Accessibility Analysis' tool comes from at the marker (a
    /// unit direction, or a plane with its unit normal, in design
    /// coordinates), or why its bodies or its reference are not there.
    pub fn accessibility_approach(&self, def: &AccessibilityAnalysis) -> Result<Approach, String> {
        for body in &def.bodies {
            if self.body_shape(*body).is_none() {
                return Err(format!("body {body} does not exist at the timeline marker"));
            }
        }
        match def.method {
            AccessMethod::Direction => {
                let direction = match &def.direction {
                    None => [0.0, 0.0, 1.0],
                    Some(reference) => self
                        .pull_direction(reference, def.occurrence.as_ref())
                        .map_err(|e| format!("the direction: {e}"))?,
                };
                // No -0 in the direction.
                Ok(Approach::Direction(direction.map(|c| {
                    if c == 0.0 {
                        0.0
                    } else if def.flip {
                        -c
                    } else {
                        c
                    }
                })))
            }
            AccessMethod::Plane => {
                let Some(reference) = &def.plane else {
                    return Err("the plane method needs a plane".to_owned());
                };
                let plane = self
                    .analysis_plane(reference, def.occurrence.as_ref())
                    .map_err(|e| format!("the plane: {e}"))?;
                let normal = mitcad_vec3::unit(plane.normal())
                    .ok_or_else(|| "the plane has no normal".to_owned())?;
                Ok(Approach::Plane {
                    origin: plane.origin,
                    normal,
                })
            }
        }
    }

    /// The bodies in an Accessibility Analysis' way at the marker, each
    /// where it is placed: every shown placement without `obstacles`, else
    /// the placements its picks name (a body's every placement, or the one
    /// of its occurrence; a component's every body, the components inside
    /// it included); the analysed bodies where they are analysed are left
    /// out (they are in the way of themselves anyway). Or why a pick is not
    /// there.
    pub fn accessibility_obstacles(
        &self,
        def: &AccessibilityAnalysis,
    ) -> Result<Vec<(BodyUid, Transform)>, String> {
        let instances = self.instances();
        let mut found: Vec<(BodyUid, Transform)> = Vec::new();
        let mut add = |body: BodyUid, transform: Transform| {
            if !found.iter().any(|(b, t)| *b == body && *t == transform) {
                found.push((body, transform));
            }
        };
        match &def.obstacles {
            None => {
                // What is inside a wing that is only its structure's
                // reference can be reached (mitcad#7196).
                for instance in instances
                    .iter()
                    .filter(|i| i.visible && !self.is_reference_body(i.body))
                {
                    add(instance.body, instance.transform);
                }
            }
            Some(picks) => {
                for pick in picks {
                    check_obstacle_pick(pick)?;
                    let path = match &pick.occurrence {
                        Some(path) => {
                            path_component(self.assembly(), ComponentUid::ROOT, &path.0)?;
                            Some(path)
                        }
                        None => None,
                    };
                    if let Some(body) = pick.body {
                        if self.body_shape(body).is_none() {
                            return Err(format!(
                                "body {body} does not exist at the timeline marker"
                            ));
                        }
                        let mut placed = false;
                        for instance in instances
                            .iter()
                            .filter(|i| i.body == body && path.is_none_or(|p| p.0 == i.path))
                        {
                            add(instance.body, instance.transform);
                            placed = true;
                        }
                        if !placed {
                            match path {
                                Some(path) => {
                                    return Err(format!(
                                        "occurrence {path} does not place body {body}"
                                    ));
                                }
                                // A body placed nowhere: where it is.
                                None => add(body, Transform::IDENTITY),
                            }
                        }
                    } else if let Some(path) = path {
                        for instance in self.physical_instances_in(&path.0) {
                            add(instance.body, instance.transform);
                        }
                    }
                }
            }
        }
        let analysed: Vec<(BodyUid, Transform)> = def
            .bodies
            .iter()
            .copied()
            .zip(self.print_placements(&def.bodies))
            .collect();
        found.retain(|(body, transform)| {
            self.body_shape(*body).is_some() && !analysed.contains(&(*body, *transform))
        });
        Ok(found)
    }

    /// Why an Accessibility Analysis cannot be worked out at the marker, if
    /// it cannot: a body, its reference or an obstacle that is not there;
    /// else where its tool comes from.
    pub fn accessibility_check(&self, def: &AccessibilityAnalysis) -> Result<Approach, String> {
        let approach = self.accessibility_approach(def)?;
        self.accessibility_obstacles(def)?;
        Ok(approach)
    }
}
