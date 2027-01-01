// SPDX-License-Identifier: MIT
//! What a propeller is (mitcad#7254), for its panel, the `propeller_blade`
//! query and a station put in between two others: its sizes and directions,
//! each station's section as the blade has it with its outline, and the
//! section at any radius. Worked out from the definition's values; nothing
//! of it is stored.
//!
//! Lengths are millimeters, angles degrees. With the frame the propeller
//! was placed in ([`super::MOUNT`]) the points and directions are the
//! model's (its component's); without one, those of a propeller at the
//! origin that pulls along z with its first blade along x.

use serde::Serialize;

use super::blade::{Blade, BladeAt};
use super::bodies::placed;
use super::definition::PropellerUse;
use super::{PropellerDef, Rotation};
use crate::notice::said;
use crate::profile::SketchFrame;
use crate::transform::Transform;

/// A section of the blade.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SectionReport {
    /// From the shaft's axis along the blade's, and its share of the outer
    /// radius.
    pub radius: f64,
    pub radius_ratio: f64,
    pub chord: f64,
    /// The greatest one, square to the chord.
    pub thickness: f64,
    /// Of the chord to the plane of rotation, the leading edge ahead.
    pub blade_angle_deg: f64,
    /// Back in the plane of rotation and along the shaft; not there where
    /// they are 0.
    #[serde(skip_serializing_if = "is_zero")]
    pub sweep: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub lean: f64,
}

fn is_zero(value: &f64) -> bool {
    *value == 0.0
}

/// A station of the first blade.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StationReport {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(flatten)]
    pub section: SectionReport,
    /// On the blade's axis.
    pub center: [f64; 3],
    pub leading_edge: [f64; 3],
    /// The middle of the trailing edge.
    pub trailing_edge: [f64; 3],
    /// Round the section, a closed line whose first point is not repeated.
    pub outline: Vec<[f64; 3]>,
}

/// See the module.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PropellerReport {
    pub blades: u32,
    pub rotation: Rotation,
    #[serde(skip_serializing_if = "PropellerUse::is_default")]
    pub used_as: PropellerUse,
    /// The one asked for, which the blades sweep with their tips.
    pub diameter: f64,
    pub hub_diameter: f64,
    pub hub_length: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bore_diameter: Option<f64>,
    /// Between neighboring blades.
    pub spacing_deg: f64,
    /// The middle of the hub.
    pub center: [f64; 3],
    /// The shaft's axis, the way the propeller pulls or from where a wind
    /// turbine's wind comes.
    pub axis: [f64; 3],
    /// Where a wind turbine's wind blows to (mitcad#8139).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wind_direction: Option<[f64; 3]>,
    /// Along the first blade, and the way it moves.
    pub blade_direction: [f64; 3],
    pub motion: [f64; 3],
    /// Where the first blade's axis leaves the hub and where it ends.
    pub root: [f64; 3],
    pub tip: [f64; 3],
    /// Where the tip starts, from the shaft's axis.
    pub tip_start_radius: f64,
    pub widest: SectionReport,
    pub stations: Vec<StationReport>,
    /// The sections asked for.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<SectionReport>,
}

impl SectionReport {
    /// The same with its radius as a share of a rotor of `diameter`, whose
    /// blades end inside a ring round them (mitcad#8138).
    pub(crate) fn in_rotor(mut self, diameter: f64) -> Self {
        self.radius_ratio = self.radius / (0.5 * diameter);
        self
    }
}

impl PropellerReport {
    /// See [`SectionReport::in_rotor`].
    pub(crate) fn in_rotor(mut self, diameter: f64) -> Self {
        self.diameter = diameter;
        self.widest = self.widest.in_rotor(diameter);
        for station in &mut self.stations {
            station.section = station.section.clone().in_rotor(diameter);
        }
        for section in &mut self.sections {
            *section = section.clone().in_rotor(diameter);
        }
        self
    }
}

fn section(blade: &Blade, at: BladeAt) -> SectionReport {
    SectionReport {
        radius: at.radius,
        radius_ratio: at.radius / blade.radius,
        chord: at.chord,
        thickness: at.thickness,
        blade_angle_deg: at.blade_angle.to_degrees(),
        sweep: at.sweep,
        lean: at.lean,
    }
}

/// The section at `radius`, refused outside the blade between the hub and
/// the start of its tip.
fn asked(blade: &Blade, radius: f64) -> Result<SectionReport, String> {
    if radius >= blade.hub_radius && radius <= blade.tip_start() {
        Ok(section(blade, blade.at(radius)))
    } else {
        Err(said(
            "the radius must lie on the blade, between the hub and the start of its tip",
            format!(
                "radius {radius} mm is not between {} and {} mm",
                blade.hub_radius,
                blade.tip_start()
            ),
        ))
    }
}

/// The section of a propeller's blade at `radius`, mm and degrees.
pub fn section_at(values: &PropellerDef<f64>, radius: f64) -> Result<SectionReport, String> {
    asked(&Blade::new(values)?, radius)
}

/// What a propeller with these values is, placed by `frame`, with the
/// sections at `radii`.
pub fn report(
    values: &PropellerDef<f64>,
    frame: Option<&Transform>,
    radii: &[f64],
) -> Result<PropellerReport, String> {
    let blade = Blade::new(values)?;
    let column = |frame: &Transform, k: usize| [0, 1, 2].map(|i| frame.linear[i][k]);
    let frame = frame.map_or(SketchFrame::XY, |frame| SketchFrame {
        origin: frame.translation,
        x_axis: column(frame, 0),
        y_axis: column(frame, 1),
    });
    let point = |place| placed(&frame, blade.hand, place);
    let direction = |place| mitcad_vec3::sub(point(place), frame.origin);
    let stations = values
        .stations
        .iter()
        .zip(blade.station_radii())
        .map(|(station, radius)| {
            let round = blade.round_at(*radius);
            let ends = [round[0], round[2 * blade.leading % round.len()]];
            let here = blade.at(*radius);
            StationReport {
                id: station.id.clone(),
                name: station.name.clone(),
                section: section(&blade, here),
                center: point([*radius, here.sweep, here.lean]),
                leading_edge: point(round[blade.leading]),
                trailing_edge: point([0, 1, 2].map(|k| 0.5 * (ends[0][k] + ends[1][k]))),
                outline: round.into_iter().map(point).collect(),
            }
        })
        .collect();
    let end = if blade.is_trimmed() {
        blade.radius
    } else {
        blade.round_at(blade.end())[0][0]
    };
    let [root, tip] = [blade.hub_radius, end].map(|r| blade.at(r));
    Ok(PropellerReport {
        blades: blade.count,
        rotation: values.rotation,
        used_as: values.used_as,
        diameter: values.diameter,
        hub_diameter: values.hub_diameter,
        hub_length: values.hub_length,
        bore_diameter: values.bore_diameter,
        spacing_deg: 360.0 / f64::from(blade.count),
        center: frame.origin,
        axis: frame.normal(),
        wind_direction: (values.used_as == PropellerUse::WindTurbine)
            .then(|| mitcad_vec3::scale(frame.normal(), -1.0)),
        blade_direction: frame.x_axis,
        motion: direction([0.0, -1.0, 0.0]),
        root: point([blade.hub_radius, root.sweep, root.lean]),
        tip: point([end, tip.sweep, tip.lean]),
        tip_start_radius: blade.tip_start(),
        widest: section(&blade, blade.widest()),
        stations,
        sections: radii
            .iter()
            .map(|radius| asked(&blade, *radius))
            .collect::<Result<_, _>>()?,
    })
}
