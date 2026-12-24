// SPDX-License-Identifier: MIT
//! The print time of a print's estimate (mitcad#5986): how long the nozzle
//! extrudes the filament of [`crate::print_analysis::estimate`], by the
//! speeds of the body's print settings.
//!
//! An extrusion of `line width × layer height` laid at the speed `v` gives
//! `line width × layer height × v` of filament a second, the filament's
//! highest volumetric speed holding the speed down to `highest volumetric
//! speed / cross-section` (Prusa Knowledge Base, "Max volumetric speed",
//! <https://help.prusa3d.com/article/max-volumetric-speed_127176>; its
//! stadium cross-section is taken as the rectangle the estimate's volumes
//! are of). The time is the volumes over these flows. It counts extrusion
//! only: no travel, acceleration, first layers, cooling, supports or
//! heating up, so a print takes longer.

use crate::document::EffectivePrint;
use crate::print_analysis::{Estimate, EstimateSettings};
use crate::print_keys::Value;

/// The speeds of the print settings, mm/s; none where they give none, or
/// one of 0 (chosen by the slicer).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PrintSpeeds {
    pub outer_wall: Option<f64>,
    pub inner_wall: Option<f64>,
    pub sparse_infill: Option<f64>,
    pub solid_infill: Option<f64>,
    /// The filament's highest volumetric speed, mm³/s; none: no limit.
    pub volumetric: Option<f64>,
}

impl PrintSpeeds {
    /// The speeds of the print settings: the outer wall's in percent is of
    /// the inner wall's, the solid infill's of the sparse infill's.
    pub fn of(print: &EffectivePrint) -> Self {
        let speed = |key: &str, base: Option<f64>| {
            match print.value(key) {
                Some(Value::Number(v)) => Some(v),
                Some(Value::Integer(i)) => Some(i as f64),
                Some(Value::Percent(p)) => base.map(|b| b * p / 100.0),
                _ => None,
            }
            .filter(|v| v.is_finite() && *v > 0.0)
        };
        let inner_wall = speed("perimeter_speed", None);
        let sparse_infill = speed("infill_speed", None);
        Self {
            outer_wall: speed("external_perimeter_speed", inner_wall),
            inner_wall,
            sparse_infill,
            solid_infill: speed("solid_infill_speed", sparse_infill),
            volumetric: speed("filament_max_volumetric_speed", None),
        }
    }
}

/// How long the estimate's filament is extruded, s: one wall loop at the
/// outer wall's speed, the others at the inner wall's, the infill at the
/// sparse infill's (an infill of 100 % at the solid infill's). None while a
/// speed it needs is not given.
pub fn extrusion_time(
    estimate: &Estimate,
    settings: &EstimateSettings,
    speeds: &PrintSpeeds,
) -> Option<f64> {
    let section = settings.line_width * settings.layer_height;
    let time = |volume: f64, speed: Option<f64>| {
        if volume <= 0.0 {
            return Some(0.0);
        }
        let flow = section * speed?;
        Some(volume / speeds.volumetric.map_or(flow, |limit| flow.min(limit)))
    };
    let outer = estimate.shell_volume / f64::from(settings.walls.max(1));
    let infill_speed = if settings.infill < 1.0 {
        speeds.sparse_infill
    } else {
        speeds.solid_infill
    };
    Some(
        time(outer, speeds.outer_wall)?
            + time(estimate.shell_volume - outer, speeds.inner_wall)?
            + time(estimate.infill_volume, infill_speed)?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::print_analysis::estimate;

    fn settings(infill: f64) -> EstimateSettings {
        EstimateSettings {
            line_width: 0.45,
            walls: 2,
            layer_height: 0.2,
            infill,
            ..EstimateSettings::default()
        }
    }

    const SPEEDS: PrintSpeeds = PrintSpeeds {
        outer_wall: Some(30.0),
        inner_wall: Some(60.0),
        sparse_infill: Some(80.0),
        solid_infill: Some(40.0),
        volumetric: None,
    };

    /// A bar 100 x 10 x 10: 10 000 mm³ and 4200 mm², its two walls of 0.45
    /// mm 3780 mm³, half at 30 and half at 60 mm/s (2.7 and 5.4 mm³/s):
    /// 700 s and 350 s; the rest, 6220 mm³, at 100 % at 40 mm/s (3.6
    /// mm³/s) or 20 % of it at 80 mm/s (7.2 mm³/s).
    #[test]
    fn the_time_is_the_volumes_over_the_flows() {
        let time = |infill: f64, speeds: &PrintSpeeds| {
            let settings = settings(infill);
            let bar = estimate(10_000.0, 4200.0, 1.27, &settings);
            extrusion_time(&bar, &settings, speeds)
        };
        let near = |value: Option<f64>, expected: f64| {
            let value = value.expect("every speed is given");
            assert!((value - expected).abs() < 1e-6, "{value} is not {expected}");
        };
        near(time(1.0, &SPEEDS), 1050.0 + 6220.0 / 3.6);
        near(time(0.2, &SPEEDS), 1050.0 + 1244.0 / 7.2);
        // The filament's highest volumetric speed holds the inner walls and
        // the infill down to 3 mm³/s.
        let slow = PrintSpeeds {
            volumetric: Some(3.0),
            ..SPEEDS
        };
        near(time(0.2, &slow), 700.0 + 1890.0 / 3.0 + 1244.0 / 3.0);
        // A speed it needs is missing; one it does not need may be.
        let no_sparse = PrintSpeeds {
            sparse_infill: None,
            ..SPEEDS
        };
        assert_eq!(time(0.2, &no_sparse), None);
        near(time(0.0, &no_sparse), 1050.0);
        assert_eq!(time(0.2, &PrintSpeeds::default()), None);
    }
}
