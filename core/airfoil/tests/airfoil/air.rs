// SPDX-License-Identifier: MIT
//! The air against the tables of the U.S. Standard Atmosphere, 1976.

use mitcad_airfoil::air::{Air, standard_temperature, water};

#[test]
fn the_standard_atmosphere_is_met() {
    // Geopotential height, density (kg/m³), viscosity (Pa·s), speed of sound
    // (m/s). (0.36480 kg/m³ is the table's row for 11,000 geometric metres,
    // which are 10,981 geopotential ones.)
    for (height, density, viscosity, sound) in [
        (0.0, 1.2250, 1.7894e-5, 340.29),
        (2000.0, 1.0066, 1.7260e-5, 332.53),
        (11_000.0, 0.36392, 1.4216e-5, 295.07),
    ] {
        let air = Air::at(height, standard_temperature(height)).expect("air");
        assert!((air.density / density - 1.0).abs() < 2e-3, "{air:?}");
        assert!((air.viscosity / viscosity - 1.0).abs() < 2e-3, "{air:?}");
        assert!((air.sound / sound - 1.0).abs() < 2e-3, "{air:?}");
    }
    // Warmer air at the same height is thinner by the absolute temperature.
    let (cold, warm) = (Air::at(0.0, 0.0), Air::at(0.0, 27.315));
    let ratio = cold.expect("air").density / warm.expect("air").density;
    assert!((ratio - 1.1).abs() < 1e-9);
}

#[test]
fn values_outside_are_refused() {
    assert!(Air::at(30_000.0, 15.0).unwrap_err().contains("height"));
    assert!(Air::at(0.0, 200.0).unwrap_err().contains("temperature"));
    assert!(Air::at(f64::NAN, 15.0).is_err());
}

/// Water at 20 °C: 998.2 kg/m³ and 1.0016 mPa·s (ISO/TR 3666 gives 1.002),
/// sound at 1482 m/s; at 60 °C 983.2 kg/m³ and 0.466 mPa·s.
#[test]
fn water_is_met() {
    let cool = water(20.0).expect("water");
    assert!((cool.density - 998.2).abs() < 0.1, "{cool:?}");
    assert!((cool.viscosity / 1.0016e-3 - 1.0).abs() < 0.01, "{cool:?}");
    assert!((cool.sound - 1482.0).abs() < 2.0, "{cool:?}");
    let warm = water(60.0).expect("water");
    assert!((warm.density - 983.2).abs() < 0.2, "{warm:?}");
    assert!((warm.viscosity / 0.466e-3 - 1.0).abs() < 0.02, "{warm:?}");
    assert!(water(-5.0).unwrap_err().contains("temperature"));
}
