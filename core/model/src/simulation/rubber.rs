// SPDX-License-Identifier: MIT
//! Rubber and TPU bodies in studies (mitcad#6434): what a nonlinear study
//! needs of them, the key of their laws, and what a study's numbers assume
//! of them, in words. The law itself is the material's
//! ([`crate::material_rubber`]); the nonlinear analysis calculates by it
//! (`mitcad_fea::rubber`) and pairs its contacts on the bodies as they move
//! (`mitcad_fea`'s sliding contacts).

use mitcad_fea::Rubber;

use super::contacts::{ContactType, has_nonlinear_contacts};
use super::{SimulationStudy, SolverMethod, StudyKind};
use crate::fingerprint::Fingerprint;
use crate::material_rubber::{RubberSource, SHORE_A_SOURCE};

/// A material softer than this (MPa) stretches like rubber.
const SOFT: f64 = 100.0;

/// What a study knows of one body for its notes on rubber.
#[derive(Debug, Clone, PartialEq)]
pub struct SoftBody {
    pub name: String,
    /// Its rubber: what the constants came from and whether it is known how
    /// far they hold; none without a rubber law.
    pub rubber: Option<(RubberSource, bool)>,
    pub youngs_modulus: Option<f64>,
    /// Its material is an FDM plastic, which is printed.
    pub printed: bool,
}

/// What keeps a nonlinear study's settings from calculating rubber or
/// contacts that open and slide, in words; `rubber` are the names of its
/// bodies of rubber with whether the study has each plastic.
pub fn problems(study: &SimulationStudy, rubber: &[(String, bool)]) -> Vec<String> {
    let mut problems = Vec::new();
    for (name, plastic) in rubber {
        if *plastic {
            problems.push(format!(
                "body {name} is of rubber and cannot be plastic too: take it from the plastic bodies"
            ));
        }
        if !study.nonlinear.large_displacements {
            problems.push(format!(
                "body {name} is of rubber, which needs large displacements: turn them on"
            ));
        }
    }
    if !study.nonlinear.large_displacements {
        for contact in study
            .contacts
            .iter()
            .filter(|c| !c.suppressed && c.kind != ContactType::Bonded)
        {
            problems.push(format!(
                "contact {}: a contact that opens and slides needs large displacements in a nonlinear study; turn them on, make it bonded or suppress it",
                contact.name
            ));
        }
    }
    if study.solver.method == SolverMethod::Iterative
        && (!rubber.is_empty() || has_nonlinear_contacts(study))
    {
        problems.push(
            "a nonlinear study with rubber or with contacts that open and slide needs the direct solver: choose Automatic or Direct"
                .to_owned(),
        );
    }
    problems
}

/// A study's key with its bodies' rubber laws: `base` as it is without one.
pub fn rubber_key(base: &str, rubber: &[Option<Rubber>]) -> String {
    if rubber.iter().all(Option::is_none) {
        return base.to_owned();
    }
    let mut fingerprint = Fingerprint::new("simulation-rubber-v1");
    fingerprint.str(base);
    for body in rubber {
        let Some(rubber) = body else {
            fingerprint.u8(0);
            continue;
        };
        fingerprint.u8(1 + rubber.law.kind() as u8);
        for value in rubber
            .law
            .constants()
            .into_iter()
            .chain([rubber.bulk_modulus])
        {
            fingerprint.bytes(&value.to_bits().to_le_bytes());
        }
    }
    format!("{:032x}", fingerprint.finish())
}

/// What a study of a kind assumes of its bodies of rubber, and what it
/// leaves out, in words.
pub fn notes(kind: StudyKind, bodies: &[SoftBody]) -> Vec<String> {
    let names = |which: &dyn Fn(&SoftBody) -> bool| -> Option<String> {
        let mut found: Vec<&str> = Vec::new();
        for body in bodies.iter().filter(|body| which(body)) {
            if !found.contains(&body.name.as_str()) {
                found.push(&body.name);
            }
        }
        (!found.is_empty()).then(|| found.join(", "))
    };
    let mut notes = Vec::new();
    let nonlinear = kind == StudyKind::Nonlinear;
    if !nonlinear && let Some(names) = names(&|body| body.rubber.is_some()) {
        notes.push(format!(
            "rubber ({names}) is calculated by its stiffness at a small stretch: the results hold only where it stretches by a few percent; a nonlinear study follows its law"
        ));
    }
    if let Some(names) = names(&|body| matches!(body.rubber, Some((RubberSource::ShoreA, _)))) {
        notes.push(format!(
            "the stiffness of the rubber ({names}) is a rough estimate from its Shore A hardness ({SHORE_A_SOURCE}): give measured values for results to rely on"
        ));
    }
    if nonlinear
        && let Some(names) =
            names(&|body| matches!(body.rubber, Some((RubberSource::Constants, false))))
    {
        notes.push(format!(
            "the material of the rubber ({names}) does not say to what stretch its constants hold, so the results do not warn of a larger one"
        ));
    }
    if let Some(names) = names(&|body| body.rubber.is_some() && body.printed) {
        notes.push(format!(
            "printed rubber ({names}) is calculated as solid: its infill, walls and layers are not in this study"
        ));
    }
    if nonlinear
        && let Some(names) =
            names(&|body| body.rubber.is_none() && body.youngs_modulus.is_some_and(|e| e < SOFT))
    {
        notes.push(format!(
            "{names}: as soft as rubber, but the material gives no rubber law, so it is calculated as linear elastic. MitCad brings no rubber values, as no public source of them with a license was found: give the material the supplier's constants, a curve of stretch and stress, or its Shore A hardness"
        ));
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitcad_fea::RubberLaw;

    fn body(name: &str, rubber: Option<(RubberSource, bool)>) -> SoftBody {
        SoftBody {
            name: name.to_owned(),
            rubber,
            youngs_modulus: Some(5.0),
            printed: false,
        }
    }

    #[test]
    fn the_notes_say_what_is_assumed_of_rubber() {
        let curve = [body("Seal", Some((RubberSource::Curve, true)))];
        let said = notes(StudyKind::Static, &curve);
        assert_eq!(said.len(), 1);
        assert!(said[0].contains("(Seal)") && said[0].contains("a few percent"));
        assert!(notes(StudyKind::Nonlinear, &curve).is_empty());

        let mut printed = body("Foot", Some((RubberSource::ShoreA, false)));
        printed.printed = true;
        let said = notes(StudyKind::Nonlinear, &[printed.clone(), printed]);
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(said[0].contains("(Foot)") && said[0].contains("rough estimate"));
        assert!(said[0].contains("Gent"));
        assert!(said[1].contains("infill, walls"));

        let typed = [body("Seal", Some((RubberSource::Constants, false)))];
        assert!(notes(StudyKind::Nonlinear, &typed)[0].contains("to what stretch"));

        // No rubber law: said only where a study would follow one.
        let none = [body("Pad", None)];
        assert!(notes(StudyKind::Static, &none).is_empty());
        let said = notes(StudyKind::Nonlinear, &none);
        assert!(said[0].starts_with("Pad: as soft as rubber"), "{said:?}");
        let steel = SoftBody {
            youngs_modulus: Some(210_000.0),
            ..body("Plate", None)
        };
        assert!(notes(StudyKind::Nonlinear, &[steel]).is_empty());
    }

    #[test]
    fn the_key_follows_the_constants() {
        let rubber = |c10: f64, bulk_modulus: f64| {
            Some(Rubber {
                law: RubberLaw::NeoHookean { c10 },
                bulk_modulus,
            })
        };
        assert_eq!(rubber_key("base", &[]), "base");
        assert_eq!(rubber_key("base", &[None]), "base");
        let one = rubber_key("base", &[None, rubber(0.5, 2000.0)]);
        assert_ne!(one, "base");
        assert_eq!(one, rubber_key("base", &[None, rubber(0.5, 2000.0)]));
        for other in [
            [None, rubber(0.6, 2000.0)],
            [None, rubber(0.5, 1500.0)],
            [rubber(0.5, 2000.0), None],
        ] {
            assert_ne!(one, rubber_key("base", &other));
        }
    }
}
