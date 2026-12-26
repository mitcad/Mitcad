// SPDX-License-Identifier: MIT
//! A material that is a rubber (mitcad#6434): its law and where the law's
//! constants come from. A nonlinear study calculates a body of such a
//! material by the law (`mitcad_fea::rubber`); the other studies take the
//! law's stiffness at a small stretch.
//!
//! The constants come from one of three:
//! - typed (`c10`, `c01`, `c20`, `c30`), with the largest stretch they hold
//!   for when it is known;
//! - a tensile test (`curve`: the stretch and the nominal stress, the force
//!   over the undeformed section), to which they are fitted; the test's
//!   stretches are the range they hold for;
//! - a Shore A hardness (`shore_a`), from which only a rough neo-Hookean
//!   stiffness follows by Gent's relation (A. N. Gent, Rubber Chem.
//!   Technol. 31 (1958)).
//!
//! No rubber values are bundled: no public source with a licence that lets
//! them be given on was found for a TPU or a sealing rubber.

use mitcad_fea::rubber::{self, BULK_MODULUS, SHORE_A_RANGE};
use mitcad_fea::{Rubber, RubberKind, RubberLaw};
use serde::{Deserialize, Serialize};

/// The most points a rubber's curve may have.
pub const MAX_RUBBER_POINTS: usize = 500;

/// Where the Shore A estimate comes from, for the texts that name it.
pub const SHORE_A_SOURCE: &str =
    "A. N. Gent, Rubber Chemistry and Technology 31 (1958), pages 896 to 906";

/// A rubber's law as files and commands name it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RubberLawName {
    /// One constant, C10.
    #[default]
    NeoHookean,
    /// C10 and C01.
    MooneyRivlin,
    /// C10, C20 and C30.
    Yeoh,
}

impl RubberLawName {
    /// The laws in the order they are listed.
    pub const ALL: [Self; 3] = [Self::NeoHookean, Self::MooneyRivlin, Self::Yeoh];

    /// Its id: `neo_hookean`, `mooney_rivlin` or `yeoh`.
    pub fn id(self) -> &'static str {
        match self {
            Self::NeoHookean => "neo_hookean",
            Self::MooneyRivlin => "mooney_rivlin",
            Self::Yeoh => "yeoh",
        }
    }

    /// Its title: neo-Hookean, Mooney–Rivlin, Yeoh.
    pub fn title(self) -> &'static str {
        match self {
            Self::NeoHookean => "neo-Hookean",
            Self::MooneyRivlin => "Mooney–Rivlin",
            Self::Yeoh => "Yeoh",
        }
    }

    /// A law by its id.
    pub fn from_id(text: &str) -> Option<Self> {
        let text = text.trim();
        Self::ALL
            .into_iter()
            .find(|law| law.id().eq_ignore_ascii_case(text))
    }

    /// The solver's law.
    pub fn kind(self) -> RubberKind {
        match self {
            Self::NeoHookean => RubberKind::NeoHookean,
            Self::MooneyRivlin => RubberKind::MooneyRivlin,
            Self::Yeoh => RubberKind::Yeoh,
        }
    }
}

/// A material's rubber law and what its constants come from: typed
/// constants, a curve or a Shore A hardness, one of the three. In the
/// model's units (MPa).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RubberProperties {
    #[serde(default)]
    pub law: RubberLawName,
    /// The constants the law takes, MPa.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub c10: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub c01: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub c20: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub c30: Option<f64>,
    /// A tensile test's `[stretch, nominal stress in MPa]` points: the
    /// stretch is the length over the undeformed length (1: undeformed, 2:
    /// twice as long).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub curve: Vec<[f64; 2]>,
    /// The Shore A hardness a rough neo-Hookean stiffness is taken from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shore_a: Option<f64>,
    /// The bulk modulus, MPa; none: from the material's Poisson's ratio when
    /// that is below 0.5, else 2000 MPa.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bulk_modulus: Option<f64>,
    /// The largest stretch typed constants hold for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_stretch: Option<f64>,
}

/// What a rubber's constants came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RubberSource {
    Constants,
    Curve,
    ShoreA,
}

impl RubberSource {
    /// Its id: `constants`, `curve` or `shore_a`.
    pub fn id(self) -> &'static str {
        match self {
            Self::Constants => "constants",
            Self::Curve => "curve",
            Self::ShoreA => "shore_a",
        }
    }
}

/// A material's rubber as a study calculates it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedRubber {
    pub rubber: Rubber,
    pub source: RubberSource,
    /// The lowest and the highest stretch of the curve; none without one.
    pub range: Option<[f64; 2]>,
    /// The fit's largest deviation from a point, a share of its stress;
    /// none without a curve.
    pub deviation: Option<f64>,
    /// The largest stretch (in any direction) the material's data holds
    /// for; none when it is not known.
    pub holds_to: Option<f64>,
}

/// The keys of a rubber's numbers, and whether each is a stress.
pub const RUBBER_VALUES: [(&str, bool); 7] = [
    ("c10", true),
    ("c01", true),
    ("c20", true),
    ("c30", true),
    ("shore_a", false),
    ("bulk_modulus", true),
    ("max_stretch", false),
];

impl RubberProperties {
    /// A number by its key ([`RUBBER_VALUES`]); none for another key or one
    /// not given.
    pub fn get(&self, key: &str) -> Option<f64> {
        match key {
            "c10" => self.c10,
            "c01" => self.c01,
            "c20" => self.c20,
            "c30" => self.c30,
            "shore_a" => self.shore_a,
            "bulk_modulus" => self.bulk_modulus,
            "max_stretch" => self.max_stretch,
            _ => None,
        }
    }

    /// Sets a number by its key; false for an unknown key.
    pub fn set(&mut self, key: &str, value: Option<f64>) -> bool {
        let slot = match key {
            "c10" => &mut self.c10,
            "c01" => &mut self.c01,
            "c20" => &mut self.c20,
            "c30" => &mut self.c30,
            "shore_a" => &mut self.shore_a,
            "bulk_modulus" => &mut self.bulk_modulus,
            "max_stretch" => &mut self.max_stretch,
            _ => return false,
        };
        *slot = value;
        true
    }

    /// Whether the law, every number and the curve are `other`'s; a value
    /// converted to another unit and back is the same.
    pub fn same_values(&self, other: &RubberProperties) -> bool {
        let same = |a: f64, b: f64| (a - b).abs() <= 1e-9 * a.abs().max(b.abs());
        self.law == other.law
            && RUBBER_VALUES
                .iter()
                .all(|(key, _)| match (self.get(key), other.get(key)) {
                    (Some(a), Some(b)) => same(a, b),
                    (None, None) => true,
                    _ => false,
                })
            && self.curve.len() == other.curve.len()
            && self
                .curve
                .iter()
                .zip(&other.curve)
                .all(|(a, b)| same(a[0], b[0]) && same(a[1], b[1]))
    }

    fn constants(&self) -> [(&'static str, Option<f64>); 4] {
        [
            ("C10", self.c10),
            ("C01", self.c01),
            ("C20", self.c20),
            ("C30", self.c30),
        ]
    }

    /// Whether the values can be used, in words when not.
    pub fn check(&self) -> Result<(), String> {
        self.resolved(None)
            .map(|_| ())
            .map_err(|e| format!("The rubber's values cannot be used: {e}"))
    }

    /// The law with its constants, typed, fitted or estimated;
    /// `poissons_ratio` is the material's. In words what is wrong when there
    /// is none.
    pub fn resolved(&self, poissons_ratio: Option<f64>) -> Result<ResolvedRubber, String> {
        let typed = self.constants().iter().any(|(_, value)| value.is_some());
        let sources = [typed, !self.curve.is_empty(), self.shore_a.is_some()];
        match sources.iter().filter(|given| **given).count() {
            1 => {}
            0 => {
                return Err(
                    "give the law's constants, a curve of stretch and stress or a Shore A hardness"
                        .to_owned(),
                );
            }
            _ => {
                return Err(
                    "give the law's constants, a curve of stretch and stress or a Shore A hardness, only one of them"
                        .to_owned(),
                );
            }
        }
        if self.max_stretch.is_some() && !typed {
            return Err(
                "the largest stretch goes with typed constants: a curve gives its own".to_owned(),
            );
        }
        if let Some(stretch) = self.max_stretch
            && !(stretch.is_finite() && stretch > 1.0)
        {
            return Err("the largest stretch must be above 1, the undeformed length".to_owned());
        }
        if let Some(bulk) = self.bulk_modulus
            && !(bulk.is_finite() && bulk > 0.0)
        {
            return Err("the bulk modulus must be greater than zero".to_owned());
        }
        let (law, source, range, deviation, holds_to) = if typed {
            let law = self.typed_law()?;
            (law, RubberSource::Constants, None, None, self.max_stretch)
        } else if let Some(hardness) = self.shore_a {
            if self.law != RubberLawName::NeoHookean {
                return Err(
                    "a Shore A hardness gives only one constant: take the neo-Hookean law"
                        .to_owned(),
                );
            }
            let law = rubber::shore_a_law(hardness).ok_or_else(|| {
                let [low, high] = SHORE_A_RANGE;
                format!("the Shore A hardness must be from {low} to {high} for the estimate")
            })?;
            (law, RubberSource::ShoreA, None, None, None)
        } else {
            if self.curve.len() > MAX_RUBBER_POINTS {
                return Err(format!(
                    "the curve has more than {MAX_RUBBER_POINTS} points"
                ));
            }
            let fit = rubber::fit(self.law.kind(), &self.curve).map_err(|e| e.to_string())?;
            // A rubber pressed to a stretch below 1 is stretched across by
            // its square root's inverse.
            let across = fit.range[0].powf(-0.5);
            (
                fit.law,
                RubberSource::Curve,
                Some(fit.range),
                Some(fit.deviation),
                Some(fit.range[1].max(across)),
            )
        };
        let bulk_modulus = self.bulk_modulus.unwrap_or_else(|| {
            match poissons_ratio.filter(|nu| *nu > 0.0 && *nu < 0.5) {
                Some(nu) => Rubber::bulk_of(law, nu),
                None => BULK_MODULUS,
            }
        });
        let rubber = Rubber { law, bulk_modulus };
        rubber.check("the material").map_err(|e| e.to_string())?;
        Ok(ResolvedRubber {
            rubber,
            source,
            range,
            deviation,
            holds_to,
        })
    }

    /// The law of typed constants: those it takes and no others.
    fn typed_law(&self) -> Result<RubberLaw, String> {
        let taken: &[&str] = match self.law {
            RubberLawName::NeoHookean => &["C10"],
            RubberLawName::MooneyRivlin => &["C10", "C01"],
            RubberLawName::Yeoh => &["C10", "C20", "C30"],
        };
        let given: Vec<&str> = self
            .constants()
            .iter()
            .filter_map(|(name, value)| value.map(|_| *name))
            .collect();
        if given != taken {
            return Err(format!(
                "the {} law takes the constants {}",
                self.law.title(),
                taken.join(", ")
            ));
        }
        let value = |constant: Option<f64>| constant.unwrap_or(0.0);
        let law = match self.law {
            RubberLawName::NeoHookean => RubberLaw::NeoHookean {
                c10: value(self.c10),
            },
            RubberLawName::MooneyRivlin => RubberLaw::MooneyRivlin {
                c10: value(self.c10),
                c01: value(self.c01),
            },
            RubberLawName::Yeoh => RubberLaw::Yeoh {
                c10: value(self.c10),
                c20: value(self.c20),
                c30: value(self.c30),
            },
        };
        law.check("the material").map_err(|e| e.to_string())?;
        if !law.stable_to(self.max_stretch.unwrap_or(1.0)) {
            return Err(
                "with these constants the rubber would give way by itself: check them, or give a smaller largest stretch"
                    .to_owned(),
            );
        }
        Ok(law)
    }

    /// The fitted law's `[stretch, stress in MPa]` over the curve's range,
    /// to draw over the measured points; empty without a curve.
    pub fn drawn_curve(&self, resolved: &ResolvedRubber) -> Vec<[f64; 2]> {
        const PLACES: usize = 60;
        let Some([low, high]) = resolved.range else {
            return Vec::new();
        };
        (0..=PLACES)
            .map(|k| {
                let stretch = low + (high - low) * k as f64 / PLACES as f64;
                [stretch, resolved.rubber.law.bar_stress(stretch)]
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn constants(law: RubberLawName, c10: f64) -> RubberProperties {
        RubberProperties {
            law,
            c10: Some(c10),
            ..RubberProperties::default()
        }
    }

    #[test]
    fn typed_constants_are_the_law() {
        let mut given = constants(RubberLawName::MooneyRivlin, 0.4);
        given.c01 = Some(0.1);
        given.max_stretch = Some(2.0);
        let found = given.resolved(Some(0.5)).unwrap();
        assert_eq!(
            found.rubber.law,
            RubberLaw::MooneyRivlin { c10: 0.4, c01: 0.1 }
        );
        assert_eq!(found.source, RubberSource::Constants);
        assert_eq!(found.holds_to, Some(2.0));
        // Poisson's ratio 0.5 gives no bulk modulus; 0.49 does.
        assert_eq!(found.rubber.bulk_modulus, BULK_MODULUS);
        let softer = given.resolved(Some(0.49)).unwrap();
        assert!((softer.rubber.bulk_modulus - 2.0 * 1.49 / 0.06).abs() < 1e-9);
        let (_, nu) = softer.rubber.small_strain();
        assert!((nu - 0.49).abs() < 1e-12);
        given.bulk_modulus = Some(1500.0);
        assert_eq!(
            given.resolved(Some(0.49)).unwrap().rubber.bulk_modulus,
            1500.0
        );
    }

    #[test]
    fn a_curve_gives_the_constants_and_their_range() {
        let law = RubberLaw::MooneyRivlin { c10: 0.4, c01: 0.1 };
        let curve: Vec<[f64; 2]> = [1.0, 1.2, 1.5, 2.0, 2.5]
            .into_iter()
            .map(|stretch| [stretch, law.bar_stress(stretch)])
            .collect();
        let given = RubberProperties {
            law: RubberLawName::MooneyRivlin,
            curve,
            ..RubberProperties::default()
        };
        let found = given.resolved(None).unwrap();
        let [c10, c01, ..] = found.rubber.law.constants();
        assert!((c10 - 0.4).abs() < 1e-9 && (c01 - 0.1).abs() < 1e-9);
        assert_eq!(found.range, Some([1.0, 2.5]));
        assert_eq!(found.holds_to, Some(2.5));
        assert!(found.deviation.unwrap() < 1e-9);
        let drawn = given.drawn_curve(&found);
        assert_eq!(drawn.len(), 61);
        assert!((drawn[60][1] - law.bar_stress(2.5)).abs() < 1e-9);
        // A rubber only pressed, to 0.64 of its height, is stretched across
        // by 1.25.
        let pressed = RubberProperties {
            curve: vec![[0.64, law.bar_stress(0.64)], [0.8, law.bar_stress(0.8)]],
            ..RubberProperties::default()
        };
        let found = pressed.resolved(None).unwrap();
        assert!((found.holds_to.unwrap() - 1.25).abs() < 1e-12);
    }

    #[test]
    fn a_hardness_gives_a_rough_stiffness_and_no_range() {
        let given = RubberProperties {
            shore_a: Some(70.0),
            ..RubberProperties::default()
        };
        let found = given.resolved(None).unwrap();
        assert_eq!(found.source, RubberSource::ShoreA);
        assert_eq!(found.holds_to, None);
        // Gent's relation gives 5.52 MPa at 70 Shore A.
        let (youngs, _) = found.rubber.small_strain();
        assert!((youngs - 5.52).abs() < 0.02, "{youngs}");
    }

    #[test]
    fn what_cannot_be_used_is_said_in_words() {
        let refused = |given: RubberProperties| given.check().unwrap_err();
        assert!(refused(RubberProperties::default()).contains("give the law's constants"));
        let mut both = constants(RubberLawName::NeoHookean, 0.5);
        both.shore_a = Some(70.0);
        assert!(refused(both).contains("only one of them"));
        assert!(
            refused(constants(RubberLawName::Yeoh, 0.5))
                .ends_with("the Yeoh law takes the constants C10, C20, C30")
        );
        assert!(refused(constants(RubberLawName::NeoHookean, -0.5)).contains("no stiffness"));
        assert!(
            refused(RubberProperties {
                shore_a: Some(98.0),
                ..RubberProperties::default()
            })
            .contains("from 20 to 95")
        );
        assert!(
            refused(RubberProperties {
                law: RubberLawName::Yeoh,
                curve: vec![[1.0, 0.0], [1.5, 0.6]],
                ..RubberProperties::default()
            })
            .contains("at least 3 points")
        );
        // The Yeoh law's second constant takes the stiffness away before
        // the stretch it is said to hold for.
        let mut weak = constants(RubberLawName::Yeoh, 0.5);
        weak.c20 = Some(-0.2);
        weak.c30 = Some(0.0);
        weak.max_stretch = Some(3.0);
        assert!(refused(weak).contains("give way by itself"));
    }

    /// A material's rubber is given whole, kept by other changes and taken
    /// away by null; it makes two materials different.
    #[test]
    fn a_material_takes_and_loses_its_rubber() {
        use crate::material::{MaterialProperties, PropertiesChange};
        let change = |text: &str| -> PropertiesChange { serde_json::from_str(text).unwrap() };
        let mut properties = MaterialProperties::default();
        change(r#"{"rubber": {"shore_a": 70}}"#).apply_to(&mut properties);
        change(r#"{"tensile_strength": 14}"#).apply_to(&mut properties);
        properties.check().unwrap();
        assert!(!properties.is_empty());
        let mut copy = MaterialProperties::default();
        PropertiesChange::giving(&properties).apply_to(&mut copy);
        assert_eq!(copy, properties);
        assert!(copy.same_values(&properties));
        change(r#"{"rubber": {"law": "neo_hookean", "c10": 0.9}}"#).apply_to(&mut copy);
        assert_eq!(copy.rubber.as_ref().unwrap().shore_a, None);
        assert!(!copy.same_values(&properties));
        change(r#"{"rubber": null}"#).apply_to(&mut copy);
        assert_eq!(copy.rubber, None);
        assert!(!copy.same_values(&properties));
        change(r#"{"rubber": {"law": "yeoh"}}"#).apply_to(&mut copy);
        assert!(copy.check().unwrap_err().starts_with("The rubber's values"));
    }

    #[test]
    fn the_file_form_reads_and_writes_back() {
        let text = r#"{"law":"yeoh","c10":0.5,"c20":-0.01,"c30":0.001,"max_stretch":3.0}"#;
        let given: RubberProperties = serde_json::from_str(text).unwrap();
        assert_eq!(given.law, RubberLawName::Yeoh);
        given.check().unwrap();
        assert_eq!(serde_json::to_string(&given).unwrap(), text);
        assert!(serde_json::from_str::<RubberProperties>(r#"{"c99": 1}"#).is_err());
        for law in RubberLawName::ALL {
            assert_eq!(RubberLawName::from_id(law.id()), Some(law));
        }
    }
}
