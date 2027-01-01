// SPDX-License-Identifier: MIT
//! What a static study's result gives to keep and compare (mitcad#8144): for
//! each load case the largest displacement, the largest von Mises stress and
//! the lowest safety factor, the bodies' mass, and the flight of each Aircraft
//! Load. The numbers are those `simulation_results` gives.

use mitcad_fea::store::StoredResults;

use super::aircraft_load::AirLoad;
use super::kept::{Compared, KeptCurve, KeptNumber};

/// The yield strengths (MPa) of the results' bodies; none where a material
/// does not give it.
#[derive(Debug, Clone, Default)]
pub struct Yields {
    /// By the mesh's body numbers.
    pub solids: Vec<Option<f64>>,
    /// By the results' members and shells.
    pub members: Vec<Option<f64>>,
    pub shells: Vec<Option<f64>>,
}

/// A static study's results with what they are measured against.
pub struct StaticNumbers<'a> {
    pub results: &'a StoredResults,
    pub yields: Yields,
    /// kg.
    pub mass: Option<f64>,
}

impl StaticNumbers<'_> {
    /// The lowest yield strength over the von Mises stress in a load case;
    /// none when no body gives a yield strength or nothing is stressed.
    fn safety_factor(&self, case: usize) -> Option<f64> {
        let results = self.results;
        let bodies = results.mesh.node_bodies();
        let nodal = results.solution.cases[case].nodal_stress(&results.mesh);
        let solids = nodal.iter().zip(&bodies).map(|(tensor, body)| {
            let strength = self.yields.solids.get(*body).copied().flatten();
            (strength, tensor.von_mises())
        });
        let structural = results.structural.as_ref();
        let members = structural
            .into_iter()
            .flat_map(|s| s.members.iter().zip(&self.yields.members))
            .flat_map(|(member, strength)| {
                let stations = member.cases.get(case).into_iter().flatten();
                stations.map(|station| (*strength, station.stress.equivalent))
            });
        let shells = structural
            .into_iter()
            .flat_map(|s| s.shells.iter().zip(&self.yields.shells))
            .filter_map(|(shell, strength)| {
                let [bottom, top] = shell.cases.get(case)?.max_von_mises;
                Some((*strength, bottom.max(top)))
            });
        solids
            .chain(members)
            .chain(shells)
            .filter(|(_, stress)| *stress > 0.0)
            .filter_map(|(strength, stress)| Some(strength? / stress))
            .reduce(f64::min)
    }
}

impl Compared for StaticNumbers<'_> {
    fn numbers(&self) -> Vec<KeptNumber> {
        let results = self.results;
        let mut found: Vec<(String, &str, Option<f64>)> = Vec::new();
        for (i, case) in results.solution.cases.iter().enumerate() {
            let name = &case.load_case;
            // The largest of the solid bodies and of the beams and shells.
            let others = |pick: fn(&mitcad_fea::StructuralResults, usize) -> Option<f64>| {
                results.structural.as_ref().and_then(|s| pick(s, i))
            };
            let moved = others(|s, i| s.max_displacement(i).map(|(_, value)| value));
            let stressed = others(|s, i| s.max_von_mises(i).map(|(_, value)| value));
            let largest = |own: f64, other: Option<f64>| other.map_or(own, |o| own.max(o));
            found.push((
                format!("{name}.max_displacement"),
                "mm",
                Some(largest(case.max_displacement().1, moved)),
            ));
            found.push((
                format!("{name}.max_von_mises"),
                "MPa",
                Some(largest(case.max_von_mises(&results.mesh).1, stressed)),
            ));
            found.push((
                format!("{name}.min_safety_factor"),
                "",
                self.safety_factor(i),
            ));
        }
        found.push(("mass".to_owned(), "kg", self.mass));
        for air in AirLoad::all_of(results) {
            let load = &air.load;
            found.push((format!("{load}.lift"), "N", Some(air.lift)));
            found.push((format!("{load}.drag"), "N", Some(air.drag)));
            found.push((
                format!("{load}.lift_coefficient"),
                "",
                Some(air.lift_coefficient),
            ));
            found.push((
                format!("{load}.drag_coefficient"),
                "",
                Some(air.drag_coefficient),
            ));
            found.push((format!("{load}.load_factor"), "", air.load_factor));
        }
        found
            .into_iter()
            .filter_map(|(name, unit, value)| {
                Some(KeptNumber {
                    name,
                    unit: unit.to_owned(),
                    value: value.filter(|v| v.is_finite())?,
                })
            })
            .collect()
    }

    /// A static study has no curve of its own.
    fn curves(&self) -> Vec<KeptCurve> {
        Vec::new()
    }

    fn warnings(&self) -> Vec<String> {
        AirLoad::all_of(self.results)
            .iter()
            .flat_map(AirLoad::told)
            .collect()
    }
}
