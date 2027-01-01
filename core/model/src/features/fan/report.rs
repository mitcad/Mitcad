// SPDX-License-Identifier: MIT
//! What a fan is (mitcad#8138), for its panel, the `fan` query and a study
//! of it: its sizes and directions, where its blades stand, and what is
//! worth knowing about them. Worked out from the definition's values;
//! nothing of it is stored.
//!
//! Lengths are millimeters, areas square millimeters, angles degrees. With
//! the frame the fan was placed in the points and directions are the
//! model's (its component's); without one, those of a fan at the origin
//! whose air comes along z, its first blade along x.

use std::f64::consts::{PI, TAU};

use serde::Serialize;

use super::blower::{Scroll, Wheel};
use super::rotor::Rotor;
use super::{FanDef, FanKind, FanPart, Plan, Rotation, Standing, Turning, spacing};
use crate::profile::SketchFrame;
use crate::transform::Transform;

/// A radial wheel's own.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WheelReport {
    pub inlet_diameter: f64,
    pub inlet_width: f64,
    pub outlet_width: f64,
    pub inlet_angle_deg: f64,
    pub outlet_angle_deg: f64,
    pub shrouded: bool,
    /// Between every two blades.
    pub splitters: bool,
}

/// A spiral housing's own.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ScrollReport {
    pub tongue_gap: f64,
    /// From the shaft to the spiral at the tongue and after its turn.
    pub start_radius: f64,
    pub end_radius: f64,
    pub width: f64,
    pub outlet_height: f64,
    pub inlets: u32,
    /// The middle of the outlet's end.
    pub outlet: [f64; 3],
}

/// See the module.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FanReport {
    pub kind: FanKind,
    pub rotation: Rotation,
    /// The bodies it makes, by their numbers.
    pub parts: Vec<FanPart>,
    pub diameter: f64,
    pub blades: u32,
    /// Of each blade from the first one.
    pub blade_angles_deg: Vec<f64>,
    pub evenly_spaced: bool,
    pub hub_diameter: f64,
    /// Of the hub's cylinder.
    pub hub_length: f64,
    /// Of the opening the rotor turns in, and the gap round it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opening_diameter: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tip_gap: Option<f64>,
    pub tip_ring: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stator_blades: Option<u32>,
    /// What the blades sweep between the hub and the diameter; not of a
    /// blower.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub swept_area: Option<f64>,
    /// The free area at the end of a duct or a spiral's outlet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outlet_area: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wheel: Option<WheelReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scroll: Option<ScrollReport>,
    /// Of the placement: the middle of the hub, of a blower the wheel's
    /// back.
    pub center: [f64; 3],
    /// The shaft's axis, to where the air comes from.
    pub axis: [f64; 3],
    /// The way the air leaves: along the shaft, or out of a spiral's outlet;
    /// none of a wheel without a housing, which blows all round.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flow: Option<[f64; 3]>,
    /// Along the first blade, and the way it moves.
    pub blade_direction: [f64; 3],
    pub motion: [f64; 3],
    /// The rotor's back and front ends on the shaft.
    pub back: [f64; 3],
    pub front: [f64; 3],
    /// What is worth knowing and no error, a sentence each.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// The greatest number that divides both.
fn common_factor(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { common_factor(b, a % b) }
}

fn notes(blades: u32, stator: Option<u32>) -> Vec<String> {
    let mut notes = Vec::new();
    if let Some(stator) = stator {
        let factor = common_factor(blades, stator);
        if factor > 1 {
            notes.push(format!(
                "{blades} rotor blades and {stator} stator blades are both divisible by {factor}: \
                 several blades pass stator blades at the same moment, which makes the tone \
                 louder. Numbers without a common factor are quieter."
            ));
        }
    }
    notes
}

fn wheel_report(values: &FanDef<f64>) -> Option<WheelReport> {
    let wheel = values.wheel.as_ref()?;
    Some(WheelReport {
        inlet_diameter: wheel.inlet_diameter,
        inlet_width: wheel.inlet_width,
        outlet_width: wheel.outlet_width,
        inlet_angle_deg: wheel.inlet_angle.to_degrees(),
        outlet_angle_deg: wheel.outlet_angle.to_degrees(),
        shrouded: wheel.shroud.is_some(),
        splitters: wheel.splitter_ratio.is_some(),
    })
}

/// What a fan with these values is, placed by `frame` (its x axis along the
/// first blade).
pub fn report(values: &FanDef<f64>, frame: Option<&Transform>) -> Result<FanReport, String> {
    let plan = Plan::new(values)?;
    let column = |frame: &Transform, k: usize| [0, 1, 2].map(|i| frame.linear[i][k]);
    let frame = frame.map_or(SketchFrame::XY, |frame| SketchFrame {
        origin: frame.translation,
        x_axis: column(frame, 0),
        y_axis: column(frame, 1),
    });
    let axis = frame.normal();
    let on_axis = |z: f64| mitcad_vec3::add_scaled(frame.origin, axis, z);
    // The plane's own axes, which a housing keeps to.
    let plane = super::turned(&frame, -values.start_angle.unwrap_or(0.0));
    let (count, hub, ends) = match &plan.turning {
        Turning::Blades(rotor) => {
            let rotor: &Rotor = rotor;
            (rotor.laid.blade.count, &rotor.hub, rotor.reach())
        }
        Turning::Wheel(wheel) => {
            let wheel: &Wheel = wheel;
            (wheel.count, &wheel.hub, [0.0, wheel.front_end()])
        }
    };
    let angles = spacing::angles(count, values.spacing_angle)?;
    let even = angles
        .iter()
        .enumerate()
        .all(|(i, a)| (a - TAU * i as f64 / f64::from(count)).abs() < 1e-9);
    let stator = values
        .stator
        .as_ref()
        .map(|stator| stator.count.round() as u32);
    let swept = PI * (0.25 * values.diameter * values.diameter - hub.radius * hub.radius);
    let blower = values.kind == FanKind::Blower;
    let mut flow = (!blower).then(|| mitcad_vec3::scale(axis, -1.0));
    let mut opening = None;
    let mut outlet_area = None;
    let mut spiral = None;
    match &plan.standing {
        Standing::Nothing => {}
        Standing::Frame(frame) => opening = Some(2.0 * frame.duct),
        Standing::Duct(duct) => {
            opening = Some(2.0 * duct.duct);
            outlet_area = Some(duct.outlet_area());
        }
        Standing::Scroll(scroll) => {
            let scroll: &Scroll = scroll;
            let (mouth, blows) = scroll.mouth();
            let [start, end] = scroll.radii();
            let origin = plane.point([0.0; 2]);
            flow = Some(mitcad_vec3::sub(plane.point(blows), origin));
            if let Some(given) = &values.scroll {
                outlet_area = Some(given.outlet_width * given.outlet_height);
                spiral = Some(ScrollReport {
                    tongue_gap: given.tongue_gap,
                    start_radius: start,
                    end_radius: end,
                    width: given.outlet_width,
                    outlet_height: given.outlet_height,
                    inlets: if given.both_inlets { 2 } else { 1 },
                    outlet: mitcad_vec3::add_scaled(plane.point(mouth), axis, scroll.middle()),
                });
            }
        }
    }
    Ok(FanReport {
        kind: values.kind,
        rotation: values.rotation,
        parts: FanPart::ALL
            .into_iter()
            .filter(|part| values.makes(*part))
            .collect(),
        diameter: values.diameter,
        blades: count,
        blade_angles_deg: angles.iter().map(|a| a.to_degrees()).collect(),
        evenly_spaced: even,
        hub_diameter: 2.0 * hub.radius,
        hub_length: hub.span[1] - hub.span[0],
        opening_diameter: opening,
        tip_gap: values.tip_gap,
        tip_ring: values.ring.is_some(),
        stator_blades: stator,
        swept_area: (!blower).then_some(swept),
        outlet_area,
        wheel: wheel_report(values),
        scroll: spiral,
        center: frame.origin,
        axis,
        flow,
        blade_direction: frame.x_axis,
        motion: mitcad_vec3::scale(frame.y_axis, values.rotation.sign()),
        back: on_axis(ends[0]),
        front: on_axis(ends[1]),
        notes: notes(count, stator),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blade_counts_with_a_common_factor_are_pointed_out() {
        assert!(notes(6, Some(5)).is_empty());
        assert!(notes(7, None).is_empty());
        let said = notes(6, Some(9));
        assert_eq!(said.len(), 1);
        assert!(said[0].contains("divisible by 3"), "{said:?}");
    }
}
