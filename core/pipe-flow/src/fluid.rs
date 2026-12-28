// SPDX-License-Identifier: MIT
//! Fluids over temperature: density, kinematic viscosity and specific heat.
//!
//! - Water at 0.1 MPa: the values of the IAPWS formulations (IAPWS-95,
//!   IAPWS 2008 for the viscosity) as steam tables print them.
//! - Air at 101.325 kPa: Cengel, Heat and Mass Transfer, table A-15.
//! - Propylene glycol in water, by mass, 15 % to 57 %, -45 °C to 40 °C:
//!   Melinder, Properties of Secondary Working Fluids for Indirect Systems
//!   (IIR, 2010), his polynomials in the temperature and the share.

/// A fluid at a temperature.
#[derive(Debug, Clone, PartialEq)]
pub struct Medium {
    pub name: String,
    /// °C.
    pub temperature: f64,
    /// kg/m³.
    pub density: f64,
    /// Kinematic, mm²/s.
    pub viscosity: f64,
    /// kJ/(kg K).
    pub specific_heat: f64,
}

impl Medium {
    /// The heat `flow` (m³/h) moves when its temperature changes by
    /// `difference` (K), in kW.
    pub fn heat(&self, flow: f64, difference: f64) -> f64 {
        self.density * self.specific_heat * flow / 3600.0 * difference
    }
}

/// A fluid whose properties are known over temperature.
#[derive(Debug, Clone, PartialEq)]
pub enum Fluid {
    Water,
    /// At atmospheric pressure.
    Air,
    /// Propylene glycol in water: its share by mass, 0.15 to 0.57.
    PropyleneGlycol(f64),
}

/// Temperature, density, viscosity, specific heat.
type Row = [f64; 4];

const WATER: [Row; 11] = [
    [0.0, 999.84, 1.7918, 4.220],
    [10.0, 999.70, 1.3063, 4.196],
    [20.0, 998.21, 1.0034, 4.184],
    [30.0, 995.65, 0.8007, 4.180],
    [40.0, 992.22, 0.6578, 4.179],
    [50.0, 988.04, 0.5531, 4.181],
    [60.0, 983.20, 0.4740, 4.185],
    [70.0, 977.76, 0.4127, 4.190],
    [80.0, 971.79, 0.3643, 4.197],
    [90.0, 965.31, 0.3255, 4.205],
    [100.0, 958.35, 0.2938, 4.216],
];

const AIR: [Row; 6] = [
    [0.0, 1.292, 13.38, 1.006],
    [10.0, 1.246, 14.26, 1.006],
    [20.0, 1.204, 15.16, 1.007],
    [30.0, 1.164, 16.08, 1.007],
    [40.0, 1.127, 17.02, 1.007],
    [50.0, 1.092, 17.98, 1.007],
];

/// Melinder's polynomials: the coefficients of (T - 270.65 K)^i times
/// (share - 0.36)^j, row i.
type Fit = [[f64; 6]; 4];

const GLYCOL_DENSITY: Fit = [
    [1039.228, 102.8391, -123.5976, 144.4155, 1100.783, -6033.0],
    [-0.3643274, -1.363253, 2.190903, 2.141699, -29.15, 0.0],
    [-0.003519521, 0.01436973, -0.05431317, -0.03025999, 0.0, 0.0],
    [3.065674e-6, -0.0001320439, 0.001153, 0.0, 0.0, 0.0],
];
/// J/(kg K).
const GLYCOL_HEAT: Fit = [
    [3800.663, -1873.36, -1929.321, 7895.204, 7505.431, -106800.0],
    [0.4621305, 13.36663, 1.929735, -43.96823, -9.049997, 0.0],
    [0.02279298, -0.1520443, 0.08836986, 1.286, 0.0, 0.0],
    [-4.755331e-5, 0.000918551, -0.003148, 0.0, 0.0, 0.0],
];
/// The natural logarithm of the dynamic viscosity in Pa s.
const GLYCOL_VISCOSITY: Fit = [
    [-4.519264, 5.137488, -1.330753, -5.819563, 38.6891, 109.2],
    [-0.05858686, -0.06918172, 0.1133354, 0.003009531, -1.43, 0.0],
    [0.000638754, 0.0005412841, -0.004588068, -0.001212, 0.0, 0.0],
    [-5.369558e-6, 3.294494e-7, 8.562e-5, 0.0, 0.0, 0.0],
];

fn fitted(fit: &Fit, temperature: f64, share: f64) -> f64 {
    let (dt, dx) = (temperature + 273.15 - 270.65, share - 0.36);
    fit.iter().rev().fold(0.0, |sum, row| {
        sum * dt + row.iter().rev().fold(0.0, |s, c| s * dx + c)
    })
}

fn between(rows: &[Row], temperature: f64) -> Option<[f64; 3]> {
    let last = rows.len() - 1;
    if !(rows[0][0]..=rows[last][0]).contains(&temperature) {
        return None;
    }
    let i = rows.partition_point(|r| r[0] <= temperature).clamp(1, last);
    let (a, b) = (rows[i - 1], rows[i]);
    let t = (temperature - a[0]) / (b[0] - a[0]);
    let line = |k: usize| a[k] + t * (b[k] - a[k]);
    // The viscosity falls by a share of itself per degree.
    let viscosity = a[2] * (b[2] / a[2]).powf(t);
    Some([line(1), viscosity, line(3)])
}

impl Fluid {
    /// The fluid a flow block's reference names; None for a name that is
    /// not known here.
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "water" => Some(Self::Water),
            "air" => Some(Self::Air),
            _ => None,
        }
    }

    pub fn name(&self) -> String {
        match self {
            Self::Water => "water".to_owned(),
            Self::Air => "air".to_owned(),
            Self::PropyleneGlycol(share) => {
                format!(
                    "propylene glycol {} % by mass",
                    (share * 1000.0).round() / 10.0
                )
            }
        }
    }

    /// The fluid at `temperature` (°C), or why its properties are not known
    /// there.
    pub fn at(&self, temperature: f64) -> Result<Medium, String> {
        let outside = || match self {
            Self::Water => format!("the properties of water are not known at {temperature} °C"),
            Self::Air => format!("the properties of air are not known at {temperature} °C"),
            Self::PropyleneGlycol(_) => format!(
                "the properties of {} are not known at {temperature} °C",
                self.name()
            ),
        };
        let [density, viscosity, specific_heat] = match self {
            Self::Water => between(&WATER, temperature).ok_or_else(outside)?,
            Self::Air => between(&AIR, temperature).ok_or_else(outside)?,
            Self::PropyleneGlycol(share) => {
                if !(0.15..=0.57).contains(share) || !(-45.0..=40.0).contains(&temperature) {
                    return Err(outside());
                }
                let density = fitted(&GLYCOL_DENSITY, temperature, *share);
                let dynamic = fitted(&GLYCOL_VISCOSITY, temperature, *share).exp();
                [
                    density,
                    dynamic / density * 1e6,
                    fitted(&GLYCOL_HEAT, temperature, *share) / 1000.0,
                ]
            }
        };
        Ok(Medium {
            name: self.name(),
            temperature,
            density,
            viscosity,
            specific_heat,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn water_between_two_temperatures() {
        let water = Fluid::Water.at(20.0).unwrap();
        assert_eq!(
            [water.density, water.viscosity, water.specific_heat],
            [998.21, 1.0034, 4.184]
        );
        let warm = Fluid::Water.at(65.0).unwrap();
        assert!((warm.density - 980.48).abs() < 0.01, "{warm:?}");
        // The geometric mean of 0.4740 and 0.4127 mm²/s.
        assert!((warm.viscosity - 0.4423).abs() < 1e-4, "{warm:?}");
        assert!(Fluid::Water.at(-5.0).is_err());
        assert!(Fluid::Water.at(100.0).is_ok());
    }

    /// The polynomials evaluated apart from this code.
    #[test]
    fn glycol_follows_the_published_polynomials() {
        let glycol = Fluid::PropyleneGlycol(0.3).at(20.0).unwrap();
        assert!((glycol.density - 1024.26).abs() < 0.01, "{glycol:?}");
        assert!((glycol.specific_heat - 3.9122).abs() < 1e-4, "{glycol:?}");
        let dynamic = glycol.viscosity * glycol.density * 1e-3;
        assert!((dynamic - 3.0098).abs() < 1e-3, "{glycol:?}");
        assert!(Fluid::PropyleneGlycol(0.7).at(20.0).is_err());
        assert!(Fluid::PropyleneGlycol(0.3).at(60.0).is_err());
    }
}
