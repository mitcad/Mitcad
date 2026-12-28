// SPDX-License-Identifier: MIT
//! Solved results as a binary file, for the results cache (mitcad#1335,
//! section 5: results are not stored in the design file but in a cache
//! keyed by a hash of their inputs). The mesh, the bodies' names and every
//! load case's displacements, strains, stresses and reactions, so that a
//! cached study shows its results without solving again.
//!
//! The format: the magic `MITCADFEA`, a version (`u32`), the key (a
//! length-prefixed UTF-8 text), then the parts in order; numbers little
//! endian, counts as `u64`. Reading checks every count against the bytes
//! left, so a damaged or cut file is refused in words, never trusted.
//! Version 2 (mitcad#2630) ends with the mesh's information (the checks
//! after meshing, a JSON text the model writes).
//! Version 3 adds two sections after the mesh's information: the modes of
//! a modal or buckling analysis (mitcad#3276), then the heat conduction's
//! results (mitcad#3277): for each a byte 0 when there are none, else 1
//! and, for the heat, the temperatures, the heat fluxes at the elements'
//! nodes, the heat of each condition and the solver's figures.
//! Version 4 (mitcad#3279) adds the nonlinear analysis' section after the
//! heat's: 0 when there is none, else 1, whether displacements were large,
//! the load case, each kept step's load factor, every increment tried
//! (from, to, converged, its residuals), why it stopped (0, or 1 and the
//! text), then each kept step's equivalent plastic strain at the elements'
//! nodes (no steps when no body is plastic).
//! Version 5 (mitcad#3278) adds a section after the nonlinear one: the contacts'
//! and bolts' results (a byte 0 when there are none, else 1 and per case
//! its name, steps and iterations, the values at the contact sides' nodes,
//! each contact's summary and each bolt's force).
//! Version 6 (mitcad#3280) adds the beams' and shells' section after the
//! contacts' (0 when there is none, else 1, each member's name, length and
//! stations per case, each shell body's name, thickness and summary per
//! case, the beam and shell bodies' surface points and triangles, and per
//! case each point's displacement and stress).
//! Version 7 (mitcad#3281) adds a section after the beams' and shells': a
//! topology optimisation's result (a byte 0 when there is none, else 1,
//! the voxel grid, each voxel's role (a byte) and density, the history per
//! iteration, how it ended, the update method, the penalty, the design
//! space's volume, the target, the supported voxels (a count and their
//! indices as `u32`), and the shape's check: 0 none, 1 and the
//! body's compliance, 2 and why it could not be analysed, then the voxels'
//! compliance and the body's volume).
//! Version 8 (mitcad#4809) adds to each member, after its length, its line
//! (start and end), its section's principal axes 1 and 2 in space and its
//! body's points among the section's points (first and end, `u32`).
//! Version 9 adds the topology section's largest stress per iteration, the
//! method of moving asymptotes and the stress limit (mitcad#4810).
//! Version 10 (mitcad#3882) adds the device the solves ran on (a text:
//! `CPU`, or the GPU's adapter with its graphics interface) after the
//! solver's memory, in the static solution and in the heat conduction's.
//! Version 19 (mitcad#7295) adds after it the GPU whose memory did not hold
//! the system, so that the CPU solved it (a text, empty when there is none).
//! (Files of version 9 without the device were written while it was made;
//! the results key holds the version, so their key differs and they are
//! solved again instead of being read with a layout they do not have.)
//! Version 11 (mitcad#5986) adds a section after the topology's: a part as
//! printed (a byte 0 when there is none, else 1, the build direction, the
//! infill density, whether the infill pattern has laws of its own (a
//! byte), the element count, each element's shell fraction, then each
//! one's relative factor, and per body its tensile strength, its tensile
//! strength across the layers, its shear strength along them and its
//! density).
//! Version 12 (mitcad#6068) adds to the printed part each element's infill
//! density (a count, 0 when it is the same everywhere) and what its infill
//! optimisation found (a byte 0 when there was none, else 1, the voxel
//! grid, each voxel's zone (a byte) and density, the zones, the wall loops
//! chosen and tried, the uniform infill compared with, the budget, the
//! member's size, the filter's radius, the compliance per iteration and
//! whether it was stopped (a byte)).
//! Version 13 (mitcad#6149) adds to each load case, after its reactions,
//! the sum of its loads: the force, then its moment about the origin.
//! Version 14 (mitcad#6152) ends the heat conduction's section with a study
//! over time's: a byte 0 when it is steady, else 1, whether it reached its
//! end and whether its step was automatic (a byte each), the end time, the
//! steps, the first-order ones of them and the factorisations, the shortest
//! and the longest step, the highest and the lowest temperature of the
//! whole time (each with its time and node), the heat stored, the heat of
//! each condition over the time, each body's conductivity, then the kept
//! times (a count) and for each its time, the nodes' temperatures and the
//! conditions' powers. The byte is 2 when the largest error of a typed step
//! follows it (mitcad#6634).
//! Version 15 adds to the printed part, after the elements' relative
//! factors, each one's strength across the layers beside the solid's (0 for
//! one wholly in a top or bottom skin).
//! Version 16 (mitcad#6433) adds a section after the printed part's: a
//! vibration analysis (a byte 0 when there is none, else 1, what shakes the
//! bodies, the range, the modes and the terms of those left out with their
//! nodes' displacements, the mass, the bodies' elastic constants, the largest
//! amplitudes by frequency and by node, and a random vibration's root mean
//! squares by node).
//! Version 17 (mitcad#6432) ends with an impact's section: a byte 0 when
//! there is none, else 1, its times, steps, elements and masses, what
//! happened to each body, the highest stress and forces, each node's moment
//! of its highest stress, the permanent change of shape, the pieces that
//! broke, the kept moments (each one's time, displacements, stresses and
//! plastic strains, as `f32`) and the curves over time.
//! Version 18 (mitcad#6645) ends a topology optimisation's section and an
//! infill optimisation's part with their search for the lightest design: a
//! byte 0 when there was none, else 1, the wanted safety factor and largest
//! displacement, the rounds (each one's iterations, whether it settled, its
//! share, and what its body's analysis found or why it could not be
//! analysed), the round chosen, how it ended, and the load cases' buckling;
//! an infill's also the study's own print.

use std::io;

use crate::analysis::{Reaction, StaticResult, StaticSolution};
use crate::applied::Applied;
use crate::beam::{BeamForces, BeamStress};
use crate::contact_analysis::{
    BoltForce, ContactCase, ContactNode, ContactResults, ContactStatus, ContactSummary,
};
use crate::error::FeaError;
use crate::mesh::{BoundaryEdge, BoundaryFace, Mesh, TaggedVertex, Tet10};
use crate::modal::{EigenKind, EigenSummary, ModeInfo};
// A vibration analysis (mitcad#6433).
use crate::modal::vibration::{
    BaseMotion, Complex, Envelope, Excitation, FrequencyPoint, Largest, RandomFields, RestTerm,
    VibrationMode, VibrationResults,
};
use crate::nonlinear::{Increment, NonlinearResults, NonlinearSummary};
use crate::printed::{PrintedResults, PrintedStrength};
use crate::solver::Method;
use crate::structural_results::{
    DisplayCase, MemberResults, MemberStation, ShellResults, ShellSummary, StructuralResults,
};
use crate::tensor::SymTensor;
use crate::thermal::{ConditionHeat, ThermalSolution};
// Impacts (mitcad#6432).
use crate::impact::{BodyImpact, BrokenElement, Energies, Frame, History, ImpactResults, Peak};
// A heat conduction over time (mitcad#6152).
use crate::transient::{Extreme, TransientResults};
// A printed part's infill optimisation (mitcad#6068).
use crate::topology::infill::lightest::LightestPrint;
use crate::topology::infill::{
    InfillResults, InfillTrial, InfillZone, SHELL, TrialOutcome, UniformInfill,
};
// The search for the lightest design (mitcad#6645).
use crate::topology::lightest::{Buckling, Found, Lightest, LightestEnd, Round, Wanted};
// Topology optimisation (mitcad#3281).
use crate::topology::{
    Role, TopologyIteration, TopologyResult, TopologyStatus, UpdateMethod, Verification, VoxelGrid,
};

const MAGIC: &[u8; 9] = b"MITCADFEA";
/// The size of the blocks [`encode_to`] gives.
pub const BLOCK: usize = 4 << 20;
/// The format's version; a file of another is not read.
/// Version 3 (mitcad#3276, mitcad#3277): the eigen section and the heat
/// conduction's after the mesh's information. Version 4 (mitcad#3279): the
/// nonlinear analysis' section after the heat's. Version 5 (mitcad#3278):
/// the contacts' and bolts' section after the nonlinear one. Version 6
/// (mitcad#3280): the beams' and shells' section after the contacts'.
/// Version 7 (mitcad#3281): the topology optimisation's section after the
/// beams' and shells'. Version 8 (mitcad#4809): each member's line, axes
/// and surface points after its length. Version 9 (mitcad#4810): the
/// topology section's largest stress per iteration, the method of moving
/// asymptotes and the stress limit. Version 10 (mitcad#3882): the solving
/// device after the solver's memory, the static and the heat conduction's.
/// Version 11 (mitcad#5986): the printed part's section after the
/// topology's. Version 12 (mitcad#6068): the printed part's infill by
/// element and its infill optimisation. Version 13 (mitcad#6149): the sum
/// of each load case's loads after its reactions. Version 14 (mitcad#6152):
/// the temperatures over time at the end of the heat conduction's section.
/// Version 15: the printed part's strength across the layers by element.
/// Version 16 (mitcad#6433): a vibration analysis' section after the printed
/// part's.
/// Version 17 (mitcad#6432): an impact's section at the end.
/// Version 18 (mitcad#6645): the search for the lightest design at the end
/// of a topology optimisation's section and of an infill optimisation's
/// part.
/// Version 19 (mitcad#7295): the GPU that was too small after the solving
/// device, the static's and the heat conduction's (empty: none).
pub const VERSION: u32 = 19;

/// What a results file holds.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredResults {
    /// The key of the inputs the results are of.
    pub key: String,
    /// The mesh of every body.
    pub mesh: Mesh,
    /// The bodies' names, by the elements' body index.
    pub bodies: Vec<String>,
    /// What the mesher's checks found (a JSON text; empty when the mesh was
    /// not made by the mesher).
    pub mesh_info: String,
    /// The solution: a static analysis' load cases, or a modal or buckling
    /// analysis' modes as cases (their shapes, see
    /// [`crate::modal::EigenSolution`]).
    pub solution: StaticSolution,
    /// A modal or buckling analysis' values (mitcad#3276): the
    /// frequencies or load multipliers, the participation factors.
    pub eigen: Option<EigenSummary>,
    /// The heat conduction's results: a thermal study's (whose `solution`
    /// has no load cases), or the temperatures a thermal stress study
    /// expanded its bodies by.
    pub thermal: Option<ThermalSolution>,
    /// A nonlinear analysis' load factors, convergence history and
    /// equivalent plastic strains (mitcad#3279); its kept steps are the
    /// `solution`'s cases.
    pub nonlinear: Option<NonlinearResults>,
    /// The contacts' and bolts' results of an analysis with contacts that
    /// open and slide or with bolt preload (mitcad#3278), one case per
    /// case of `solution`.
    pub contact: Option<ContactResults>,
    /// A mixed model's beams and shells (mitcad#3280), one display case
    /// per case of `solution` (whose mesh and cases are its solid
    /// bodies').
    pub structural: Option<StructuralResults>,
    /// A topology optimisation's densities and history (mitcad#3281); its
    /// `solution` is the static analysis of the optimised shape, on `mesh`
    /// (none when the shape could not be analysed).
    pub topology: Option<TopologyResult>,
    /// A part as printed (mitcad#5986): its elements' shell fractions and
    /// relative factors, the build direction and the bodies' strengths,
    /// for its two safety factors.
    pub printed: Option<PrintedResults>,
    /// A vibration analysis' modes and response (mitcad#6433), whose
    /// `solution` has no cases.
    pub vibration: Option<VibrationResults>,
    /// An impact's moments, curves and what it left (mitcad#6432); its
    /// `solution` has the highest stresses of the whole time and the end.
    pub impact: Option<ImpactResults>,
}

fn method_byte(method: Method) -> u8 {
    match method {
        Method::Direct => 0,
        Method::Iterative => 1,
    }
}

/// The file's bytes.
pub fn encode(results: &StoredResults) -> Vec<u8> {
    let mut bytes = Vec::new();
    encode_to(results, &mut |block| {
        bytes.extend_from_slice(block);
        Ok(())
    })
    .expect("memory takes every block");
    bytes
}

/// The file's bytes in blocks of about [`BLOCK`], each given to `to` in
/// order: the first error of `to` ends it and is returned, so a cancel is
/// looked at between two blocks (mitcad#6426).
pub fn encode_to(
    results: &StoredResults,
    to: &mut dyn FnMut(&[u8]) -> io::Result<()>,
) -> io::Result<()> {
    let mut out = Writer::new(to);
    out.bytes(MAGIC);
    out.u32(VERSION);
    out.text(&results.key);
    let mesh = &results.mesh;
    out.count(mesh.nodes.len());
    for node in &mesh.nodes {
        out.f64s(node);
    }
    out.count(mesh.elements.len());
    for element in &mesh.elements {
        for node in element.nodes {
            out.count(node);
        }
        out.count(element.body);
    }
    out.count(mesh.faces.len());
    for face in &mesh.faces {
        out.count(face.element);
        out.count(face.local);
        out.u32(face.face);
    }
    out.count(mesh.edges.len());
    for edge in &mesh.edges {
        for node in edge.nodes {
            out.count(node);
        }
        out.u32(edge.edge);
    }
    out.count(mesh.vertices.len());
    for vertex in &mesh.vertices {
        out.count(vertex.node);
        out.u32(vertex.vertex);
    }
    out.count(results.bodies.len());
    for name in &results.bodies {
        out.text(name);
    }
    let solution = &results.solution;
    out.byte(match solution.method {
        Method::Direct => 0,
        Method::Iterative => 1,
    });
    out.count(solution.dofs);
    out.u64(solution.memory);
    // Version 10 (mitcad#3882).
    out.text(&solution.device);
    // Version 19 (mitcad#7295).
    out.text(solution.gpu_full.as_deref().unwrap_or_default());
    out.count(solution.cases.len());
    for case in &solution.cases {
        out.text(&case.load_case);
        out.count(case.iterations);
        for u in &case.displacement {
            out.f64s(u);
        }
        for tensors in case.strain.iter().chain(&case.stress) {
            for tensor in tensors {
                out.f64s(&tensor.0);
            }
        }
        out.count(case.reactions.len());
        for reaction in &case.reactions {
            out.text(&reaction.support);
            out.f64s(&reaction.force);
            out.f64s(&reaction.moment);
        }
        // Version 13 (mitcad#6149).
        out.f64s(&case.applied.force);
        out.f64s(&case.applied.moment);
    }
    out.text(&results.mesh_info);
    encode_eigen(&mut out, results.eigen.as_ref());
    match &results.thermal {
        None => out.byte(0),
        Some(thermal) => {
            out.byte(1);
            out.byte(method_byte(thermal.method));
            out.count(thermal.dofs);
            out.u64(thermal.memory);
            // Version 10 (mitcad#3882).
            out.text(&thermal.device);
            // Version 19 (mitcad#7295).
            out.text(thermal.gpu_full.as_deref().unwrap_or_default());
            out.count(thermal.iterations);
            out.count(thermal.solver_iterations);
            out.count(thermal.temperature.len());
            out.f64s(&thermal.temperature);
            out.count(thermal.flux.len());
            for values in &thermal.flux {
                for value in values {
                    out.f64s(value);
                }
            }
            out.count(thermal.heat.len());
            for heat in &thermal.heat {
                out.text(&heat.condition);
                out.f64s(&[heat.heat]);
            }
            encode_transient(&mut out, thermal.transient.as_ref());
        }
    }
    encode_nonlinear(&mut out, results.nonlinear.as_ref());
    encode_contact(&mut out, results.contact.as_ref());
    encode_structural(&mut out, results.structural.as_ref());
    encode_topology(&mut out, results.topology.as_ref());
    encode_printed(&mut out, results.printed.as_ref());
    encode_vibration(&mut out, results.vibration.as_ref());
    encode_impact(&mut out, results.impact.as_ref());
    out.finish()
}

fn encode_places(out: &mut Writer<'_>, places: &[[f64; 3]]) {
    for place in places {
        out.f64s(place);
    }
}

/// The vibration section (version 16, mitcad#6433).
fn encode_vibration(out: &mut Writer<'_>, vibration: Option<&VibrationResults>) {
    let Some(vibration) = vibration else {
        out.byte(0);
        return;
    };
    out.byte(1);
    match &vibration.excitation {
        Excitation::Loads { phases } => {
            out.byte(0);
            out.count(phases.len());
            out.f64s(phases);
        }
        Excitation::Base {
            direction,
            motion,
            size,
        } => {
            out.byte(match motion {
                BaseMotion::Displacement => 1,
                BaseMotion::Speed => 2,
                BaseMotion::Acceleration => 3,
            });
            out.f64s(direction);
            out.f64s(&[*size]);
        }
        Excitation::Random {
            direction,
            spectrum,
        } => {
            out.byte(4);
            out.f64s(direction);
            out.count(spectrum.len());
            for point in spectrum {
                out.f64s(point);
            }
        }
    }
    out.f64s(&[vibration.from, vibration.to]);
    out.count(vibration.modes.len());
    for mode in &vibration.modes {
        out.f64s(&[mode.eigenvalue, mode.damping]);
        out.f64s(&mode.effective_mass);
        out.f64s(&[mode.force.re, mode.force.im]);
        encode_places(out, &mode.shape);
    }
    out.count(vibration.rest.len());
    for term in &vibration.rest {
        out.byte(u8::from(term.ahead));
        out.u32(term.order);
        encode_places(out, &term.shape);
    }
    out.f64s(&vibration.total_mass);
    out.count(vibration.elastic.len());
    for constants in &vibration.elastic {
        out.f64s(constants);
    }
    out.count(vibration.points.len());
    for point in &vibration.points {
        out.f64s(&[point.frequency]);
        for largest in [point.stress, point.displacement, point.acceleration] {
            out.f64s(&[largest.value]);
            out.count(largest.node);
        }
    }
    let envelope = &vibration.envelope;
    out.count(envelope.stress.len());
    out.f64s(&envelope.stress);
    out.f64s(&envelope.stress_frequency);
    out.f64s(&envelope.displacement);
    out.f64s(&envelope.acceleration);
    match &vibration.random {
        None => out.byte(0),
        Some(random) => {
            out.byte(1);
            out.f64s(&random.stress);
            encode_places(out, &random.displacement);
            encode_places(out, &random.acceleration);
        }
    }
}

/// The vibration section (version 16, mitcad#6433) on a mesh of `nodes`
/// nodes and `bodies` bodies.
fn decode_vibration(
    input: &mut Reader<'_>,
    nodes: usize,
    bodies: usize,
) -> Result<Option<VibrationResults>, FeaError> {
    match input.take(1)?[0] {
        0 => return Ok(None),
        1 => {}
        _ => return Err(damaged("an unknown part after the printed part's")),
    }
    let excitation = match input.take(1)?[0] {
        0 => {
            let count = input.count(8)?;
            Excitation::Loads {
                phases: input.f64s(count)?,
            }
        }
        kind @ 1..=3 => Excitation::Base {
            direction: input.vec3()?,
            motion: match kind {
                1 => BaseMotion::Displacement,
                2 => BaseMotion::Speed,
                _ => BaseMotion::Acceleration,
            },
            size: input.f64()?,
        },
        4 => {
            let direction = input.vec3()?;
            let count = input.count(16)?;
            let mut spectrum = Vec::with_capacity(count);
            for _ in 0..count {
                spectrum.push([input.f64()?, input.f64()?]);
            }
            Excitation::Random {
                direction,
                spectrum,
            }
        }
        _ => return Err(damaged("a vibration of an unknown kind")),
    };
    let (from, to) = (input.f64()?, input.f64()?);
    let six = |input: &mut Reader<'_>| -> Result<[f64; 6], FeaError> {
        let mut values = [0.0; 6];
        for value in &mut values {
            *value = input.f64()?;
        }
        Ok(values)
    };
    let count = input.count(80)?;
    let mut modes = Vec::with_capacity(count);
    for _ in 0..count {
        modes.push(VibrationMode {
            eigenvalue: input.f64()?,
            damping: input.f64()?,
            effective_mass: six(input)?,
            force: Complex::new(input.f64()?, input.f64()?),
            shape: input.vec3s(nodes)?,
        });
    }
    let count = input.count(5)?;
    let mut rest = Vec::with_capacity(count);
    for _ in 0..count {
        rest.push(RestTerm {
            ahead: input.take(1)?[0] != 0,
            order: input.u32()?,
            shape: input.vec3s(nodes)?,
        });
    }
    let total_mass = six(input)?;
    let count = input.count(16)?;
    if count != bodies {
        return Err(damaged("the elastic constants of other bodies"));
    }
    let mut elastic = Vec::with_capacity(count);
    for _ in 0..count {
        elastic.push([input.f64()?, input.f64()?]);
    }
    let count = input.count(56)?;
    let mut points = Vec::with_capacity(count);
    for _ in 0..count {
        let frequency = input.f64()?;
        let mut largest = [Largest::default(); 3];
        for own in &mut largest {
            *own = Largest {
                value: input.f64()?,
                node: input.index(nodes)?,
            };
        }
        let [stress, displacement, acceleration] = largest;
        points.push(FrequencyPoint {
            frequency,
            stress,
            displacement,
            acceleration,
        });
    }
    let count = input.count(32)?;
    if count != 0 && count != nodes {
        return Err(damaged("a vibration of another mesh"));
    }
    let envelope = Envelope {
        stress: input.f64s(count)?,
        stress_frequency: input.f64s(count)?,
        displacement: input.f64s(count)?,
        acceleration: input.f64s(count)?,
    };
    let random = match input.take(1)?[0] {
        0 => None,
        1 => Some(RandomFields {
            stress: input.f64s(nodes)?,
            displacement: input.vec3s(nodes)?,
            acceleration: input.vec3s(nodes)?,
        }),
        _ => return Err(damaged("a random vibration neither there nor not")),
    };
    Ok(Some(VibrationResults {
        excitation,
        from,
        to,
        modes,
        rest,
        total_mass,
        elastic,
        points,
        envelope,
        random,
    }))
}

/// The printed part's section (version 11, mitcad#5986).
fn encode_printed(out: &mut Writer<'_>, printed: Option<&PrintedResults>) {
    let Some(printed) = printed else {
        out.byte(0);
        return;
    };
    out.byte(1);
    out.f64s(&printed.build);
    out.f64s(&[printed.infill_density]);
    out.byte(u8::from(printed.calibrated));
    out.count(printed.fraction.len());
    out.f64s(&printed.fraction);
    out.f64s(&printed.relative);
    // Version 15: 0 for none, as every one given is above it.
    let layers: Vec<f64> = printed.layers.iter().map(|l| l.unwrap_or(0.0)).collect();
    out.f64s(&layers);
    out.count(printed.bodies.len());
    for body in &printed.bodies {
        out.f64s(&[body.tensile, body.tensile_z, body.shear_z, body.density]);
    }
    // Version 12 (mitcad#6068).
    out.count(printed.infill.len());
    out.f64s(&printed.infill);
    encode_infill(out, printed.optimised.as_deref());
}

/// A voxel grid: its origin, voxel and voxels along each axis.
fn encode_grid(out: &mut Writer<'_>, grid: &VoxelGrid) {
    out.f64s(&grid.origin);
    out.f64s(&[grid.size]);
    for cells in grid.cells {
        out.count(cells);
    }
}

fn encode_safety(out: &mut Writer<'_>, value: Option<f64>) {
    out.byte(u8::from(value.is_some()));
    out.f64s(&[value.unwrap_or(0.0)]);
}

/// An infill optimisation's part (version 12, mitcad#6068).
fn encode_infill(out: &mut Writer<'_>, infill: Option<&InfillResults>) {
    let Some(infill) = infill else {
        out.byte(0);
        return;
    };
    out.byte(1);
    encode_grid(out, &infill.grid);
    out.count(infill.level.len());
    for part in infill.level.chunks(BLOCK) {
        out.bytes(part);
    }
    out.f64s(&infill.density);
    out.count(infill.zones.len());
    for zone in &infill.zones {
        out.f64s(&[zone.density, zone.share]);
    }
    out.u32(infill.wall_loops);
    out.count(infill.trials.len());
    for trial in &infill.trials {
        out.u32(trial.wall_loops);
        out.byte(match trial.outcome {
            TrialOutcome::Solved => 0,
            TrialOutcome::NoInterior => 1,
            TrialOutcome::TooHeavy => 2,
            TrialOutcome::TooWeak => 3,
            TrialOutcome::NotLighter => 4,
        });
        out.f64s(&[trial.mean, trial.mass, trial.compliance]);
        out.count(trial.iterations);
        encode_safety(out, trial.material_safety);
        encode_safety(out, trial.layer_safety);
    }
    encode_uniform(out, &infill.uniform);
    out.f64s(&[infill.budget, infill.member_size, infill.filter_radius]);
    out.count(infill.history.len());
    out.f64s(&infill.history);
    out.byte(u8::from(infill.stopped));
    encode_lightest(out, infill.lightest.as_ref().map(|l| &l.search));
    if let Some(lightest) = &infill.lightest {
        encode_uniform(out, &lightest.own);
    }
}

fn encode_uniform(out: &mut Writer<'_>, uniform: &UniformInfill) {
    out.u32(uniform.wall_loops);
    out.f64s(&[uniform.density, uniform.mass, uniform.compliance]);
    encode_safety(out, uniform.material_safety);
    encode_safety(out, uniform.layer_safety);
}

fn decode_uniform(input: &mut Reader<'_>) -> Result<UniformInfill, FeaError> {
    Ok(UniformInfill {
        wall_loops: input.u32()?,
        density: input.f64()?,
        mass: input.f64()?,
        compliance: input.f64()?,
        material_safety: decode_safety(input)?,
        layer_safety: decode_safety(input)?,
    })
}

/// A value that may be missing (version 18).
fn encode_optional(out: &mut Writer<'_>, value: Option<f64>) {
    encode_safety(out, value);
}

/// The search for the lightest design (version 18, mitcad#6645).
fn encode_lightest(out: &mut Writer<'_>, lightest: Option<&Lightest>) {
    let Some(lightest) = lightest else {
        out.byte(0);
        return;
    };
    out.byte(1);
    out.f64s(&[lightest.wanted.safety_factor]);
    encode_optional(out, lightest.wanted.max_displacement);
    out.count(lightest.rounds.len());
    for round in &lightest.rounds {
        out.count(round.iterations);
        out.byte(u8::from(round.settled));
        out.f64s(&[round.share]);
        match &round.found {
            Ok(found) => {
                out.byte(1);
                out.f64s(&[found.amount, found.factor, found.displacement]);
                encode_optional(out, found.layer_factor);
                encode_optional(out, found.kept_factor);
            }
            Err(why) => {
                out.byte(2);
                out.text(why);
            }
        }
    }
    out.byte(u8::from(lightest.chosen.is_some()));
    out.count(lightest.chosen.unwrap_or(0));
    out.byte(match lightest.end {
        LightestEnd::Found => 0,
        LightestEnd::Rounds => 1,
        LightestEnd::Least => 2,
        LightestEnd::NotHeld => 3,
        LightestEnd::Stopped => 4,
    });
    out.count(lightest.buckling.len());
    for case in &lightest.buckling {
        out.text(&case.load_case);
        encode_optional(out, case.multiplier);
        out.byte(u8::from(case.place.is_some()));
        out.f64s(&case.place.unwrap_or([0.0; 3]));
        out.byte(u8::from(case.why.is_some()));
        out.text(case.why.as_deref().unwrap_or(""));
    }
}

/// The search for the lightest design (version 18, mitcad#6645).
fn decode_lightest(input: &mut Reader<'_>) -> Result<Option<Lightest>, FeaError> {
    match input.take(1)?[0] {
        0 => return Ok(None),
        1 => {}
        _ => return Err(damaged("an unknown search for the lightest design")),
    }
    let wanted = Wanted {
        safety_factor: input.f64()?,
        max_displacement: decode_safety(input)?,
    };
    let round_count = input.count(26)?;
    let mut rounds = Vec::with_capacity(round_count);
    for _ in 0..round_count {
        let iterations = input.u64()? as usize;
        let settled = input.take(1)?[0] != 0;
        let share = input.f64()?;
        let found = match input.take(1)?[0] {
            1 => {
                let [amount, factor, displacement] = [input.f64()?, input.f64()?, input.f64()?];
                Ok(Found {
                    amount,
                    factor,
                    displacement,
                    layer_factor: decode_safety(input)?,
                    kept_factor: decode_safety(input)?,
                })
            }
            2 => Err(input.text()?),
            _ => return Err(damaged("an unknown end of a round")),
        };
        rounds.push(Round {
            iterations,
            settled,
            share,
            found,
        });
    }
    let has_chosen = input.take(1)?[0] != 0;
    // Written also when there is none, as are the place and the reason below.
    let chosen = input.u64()? as usize;
    let chosen = has_chosen.then_some(chosen);
    if chosen.is_some_and(|round| round >= rounds.len()) {
        return Err(damaged("a chosen round that is not there"));
    }
    let end = match input.take(1)?[0] {
        0 => LightestEnd::Found,
        1 => LightestEnd::Rounds,
        2 => LightestEnd::Least,
        3 => LightestEnd::NotHeld,
        4 => LightestEnd::Stopped,
        _ => return Err(damaged("an unknown end of the rounds")),
    };
    let case_count = input.count(51)?;
    let mut buckling = Vec::with_capacity(case_count);
    for _ in 0..case_count {
        let load_case = input.text()?;
        let multiplier = decode_safety(input)?;
        let has_place = input.take(1)?[0] != 0;
        let place = input.vec3()?;
        let has_why = input.take(1)?[0] != 0;
        let why = input.text()?;
        buckling.push(Buckling {
            load_case,
            multiplier,
            place: has_place.then_some(place),
            why: has_why.then_some(why),
        });
    }
    Ok(Some(Lightest {
        wanted,
        rounds,
        chosen,
        end,
        buckling,
    }))
}

fn decode_safety(input: &mut Reader<'_>) -> Result<Option<f64>, FeaError> {
    let given = input.take(1)?[0] != 0;
    let value = input.f64()?;
    Ok(given.then_some(value))
}

/// An infill optimisation's part (version 12, mitcad#6068).
fn decode_infill(input: &mut Reader<'_>) -> Result<Option<InfillResults>, FeaError> {
    match input.take(1)?[0] {
        0 => return Ok(None),
        1 => {}
        _ => return Err(damaged("an unknown infill optimization")),
    }
    let origin = input.vec3()?;
    let size = input.f64()?;
    let cells = [
        input.u64()? as usize,
        input.u64()? as usize,
        input.u64()? as usize,
    ];
    let grid = VoxelGrid {
        origin,
        size,
        cells,
    };
    let count = input.count(9)?;
    let voxels = cells
        .iter()
        .try_fold(1usize, |product, &c| product.checked_mul(c));
    if voxels != Some(count) || count == 0 {
        return Err(damaged("the infill's voxels do not match its grid"));
    }
    let level = input.take(count)?.to_vec();
    let mut density = Vec::with_capacity(count);
    for _ in 0..count {
        density.push(input.f64()?);
    }
    let zone_count = input.count(16)?;
    let mut zones = Vec::with_capacity(zone_count);
    for _ in 0..zone_count {
        zones.push(InfillZone {
            density: input.f64()?,
            share: input.f64()?,
        });
    }
    if level
        .iter()
        .any(|&k| k < SHELL && usize::from(k) >= zones.len())
    {
        return Err(damaged("a voxel of an infill zone that is not there"));
    }
    let wall_loops = input.u32()?;
    let trial_count = input.count(55)?;
    let mut trials = Vec::with_capacity(trial_count);
    for _ in 0..trial_count {
        trials.push(InfillTrial {
            wall_loops: input.u32()?,
            outcome: match input.take(1)?[0] {
                0 => TrialOutcome::Solved,
                1 => TrialOutcome::NoInterior,
                2 => TrialOutcome::TooHeavy,
                3 => TrialOutcome::TooWeak,
                4 => TrialOutcome::NotLighter,
                _ => return Err(damaged("an unknown end of a wall count")),
            },
            mean: input.f64()?,
            mass: input.f64()?,
            compliance: input.f64()?,
            iterations: input.u64()? as usize,
            material_safety: decode_safety(input)?,
            layer_safety: decode_safety(input)?,
        });
    }
    let uniform = decode_uniform(input)?;
    let budget = input.f64()?;
    let member_size = input.f64()?;
    let filter_radius = input.f64()?;
    let steps = input.count(8)?;
    let mut history = Vec::with_capacity(steps);
    for _ in 0..steps {
        history.push(input.f64()?);
    }
    let stopped = input.take(1)?[0] != 0;
    let lightest = match decode_lightest(input)? {
        None => None,
        Some(search) => Some(LightestPrint {
            search,
            own: decode_uniform(input)?,
        }),
    };
    Ok(Some(InfillResults {
        grid,
        level,
        density,
        zones,
        wall_loops,
        trials,
        uniform,
        budget,
        member_size,
        filter_radius,
        history,
        stopped,
        lightest,
    }))
}

/// The printed part's section (version 11, mitcad#5986): one fraction and
/// relative factor per element.
fn decode_printed(
    input: &mut Reader<'_>,
    element_count: usize,
) -> Result<Option<PrintedResults>, FeaError> {
    match input.take(1)?[0] {
        0 => return Ok(None),
        1 => {}
        _ => return Err(damaged("an unknown part after the topology's")),
    }
    let build = input.vec3()?;
    let infill_density = input.f64()?;
    let calibrated = match input.take(1)?[0] {
        0 => false,
        1 => true,
        _ => {
            return Err(damaged(
                "a printed part's pattern neither calibrated nor not",
            ));
        }
    };
    let count = input.count(24)?;
    if count != element_count {
        return Err(damaged(
            "the printed part's elements and the mesh's do not match",
        ));
    }
    let mut fraction = Vec::with_capacity(count);
    for _ in 0..count {
        fraction.push(input.f64()?);
    }
    let mut relative = Vec::with_capacity(count);
    for _ in 0..count {
        relative.push(input.f64()?);
    }
    let mut layers = Vec::with_capacity(count);
    for _ in 0..count {
        layers.push(Some(input.f64()?).filter(|l| *l > 0.0));
    }
    let body_count = input.count(32)?;
    let mut bodies = Vec::with_capacity(body_count);
    for _ in 0..body_count {
        bodies.push(PrintedStrength {
            tensile: input.f64()?,
            tensile_z: input.f64()?,
            shear_z: input.f64()?,
            density: input.f64()?,
        });
    }
    // Version 12 (mitcad#6068).
    let infill_count = input.count(8)?;
    if infill_count != 0 && infill_count != element_count {
        return Err(damaged(
            "the printed part's infill and the mesh's elements do not match",
        ));
    }
    let mut infill = Vec::with_capacity(infill_count);
    for _ in 0..infill_count {
        infill.push(input.f64()?);
    }
    let optimised = decode_infill(input)?.map(Box::new);
    Ok(Some(PrintedResults {
        build,
        fraction,
        relative,
        layers,
        infill_density,
        calibrated,
        bodies,
        infill,
        optimised,
    }))
}

/// The topology section (version 7, mitcad#3281; version 9, mitcad#4810).
fn encode_topology(out: &mut Writer<'_>, topology: Option<&TopologyResult>) {
    let Some(topology) = topology else {
        out.byte(0);
        return;
    };
    out.byte(1);
    let grid = &topology.grid;
    out.f64s(&grid.origin);
    out.f64s(&[grid.size]);
    for count in grid.cells {
        out.count(count);
    }
    out.count(topology.roles.len());
    for role in &topology.roles {
        out.byte(match role {
            Role::Void => 0,
            Role::Design => 1,
            Role::Solid => 2,
        });
    }
    out.count(topology.density.len());
    out.f64s(&topology.density);
    out.count(topology.history.len());
    for step in &topology.history {
        out.f64s(&[
            step.compliance,
            step.volume_fraction,
            step.change,
            step.beta,
            step.stress,
        ]);
        out.count(step.solver_iterations);
    }
    out.byte(match topology.status {
        TopologyStatus::Converged => 0,
        TopologyStatus::IterationLimit => 1,
        TopologyStatus::Stopped => 2,
    });
    out.byte(match topology.update {
        UpdateMethod::OptimalityCriteria => 0,
        UpdateMethod::Mma => 1,
    });
    out.f64s(&[topology.penalty, topology.design_volume, topology.target]);
    match topology.stress_limit {
        None => out.byte(0),
        Some(limit) => {
            out.byte(1);
            out.f64s(&[limit]);
        }
    }
    out.count(topology.anchors.len());
    for anchor in &topology.anchors {
        out.u32(*anchor);
    }
    match &topology.verification {
        None => out.byte(0),
        Some(check) => {
            match &check.compliance {
                Ok(compliance) => {
                    out.byte(1);
                    out.f64s(&[*compliance]);
                }
                Err(why) => {
                    out.byte(2);
                    out.text(why);
                }
            }
            out.f64s(&[check.voxel_compliance, check.volume]);
        }
    }
    encode_lightest(out, topology.lightest.as_ref());
}

/// The beams' and shells' section (version 6, mitcad#3280).
fn encode_structural(out: &mut Writer<'_>, structural: Option<&StructuralResults>) {
    let Some(structural) = structural else {
        out.byte(0);
        return;
    };
    out.byte(1);
    out.count(structural.members.len());
    for member in &structural.members {
        out.text(&member.name);
        out.f64s(&[member.length]);
        // Version 8 (mitcad#4809).
        out.f64s(&member.start);
        out.f64s(&member.end);
        out.f64s(&member.axes[0]);
        out.f64s(&member.axes[1]);
        out.u32(member.surface[0]);
        out.u32(member.surface[1]);
        out.count(member.cases.len());
        for stations in &member.cases {
            out.count(stations.len());
            for s in stations {
                let f = &s.forces;
                let t = &s.stress;
                out.f64s(&[s.at, f.axial, f.shear[0], f.shear[1], f.torsion]);
                out.f64s(&[f.bending[0], f.bending[1]]);
                out.f64s(&[t.normal_max, t.normal_min, t.shear, t.equivalent]);
                out.f64s(&s.displacement);
            }
        }
    }
    out.count(structural.shells.len());
    for shell in &structural.shells {
        out.text(&shell.name);
        out.f64s(&[shell.thickness]);
        out.count(shell.cases.len());
        for case in &shell.cases {
            out.f64s(&[
                case.max_von_mises[0],
                case.max_von_mises[1],
                case.max_displacement,
            ]);
        }
    }
    out.count(structural.points.len());
    for p in &structural.points {
        out.f64s(p);
    }
    out.count(structural.triangles.len());
    for t in &structural.triangles {
        for &v in t {
            out.u32(v);
        }
    }
    out.count(structural.cases.len());
    for case in &structural.cases {
        for u in &case.displacement {
            out.f64s(u);
        }
        for s in &case.stress {
            out.f64s(&s.0);
        }
    }
}

/// The topology section (version 7, mitcad#3281; version 9, mitcad#4810).
fn decode_topology(input: &mut Reader<'_>) -> Result<Option<TopologyResult>, FeaError> {
    match input.take(1)?[0] {
        0 => return Ok(None),
        1 => {}
        _ => {
            return Err(damaged(
                "an unknown part after the beams' and shells' results",
            ));
        }
    }
    let origin = input.vec3()?;
    let size = input.f64()?;
    let cells = [input.count(0)?, input.count(0)?, input.count(0)?];
    let grid = VoxelGrid {
        origin,
        size,
        cells,
    };
    let count = cells
        .iter()
        .try_fold(1usize, |a, &b| a.checked_mul(b))
        .ok_or_else(|| damaged("a voxel grid larger than the file"))?;
    let roles_count = input.count(1)?;
    if roles_count != count {
        return Err(damaged("the voxels and their roles do not match"));
    }
    let roles = input
        .take(roles_count)?
        .iter()
        .map(|byte| match byte {
            0 => Ok(Role::Void),
            1 => Ok(Role::Design),
            2 => Ok(Role::Solid),
            _ => Err(damaged("an unknown voxel role")),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let density_count = input.count(8)?;
    if density_count != count {
        return Err(damaged("the voxels and their densities do not match"));
    }
    let mut density = Vec::with_capacity(density_count);
    for _ in 0..density_count {
        density.push(input.f64()?);
    }
    let steps = input.count(48)?;
    let mut history = Vec::with_capacity(steps);
    for _ in 0..steps {
        let [compliance, volume_fraction, change, beta, stress] = [
            input.f64()?,
            input.f64()?,
            input.f64()?,
            input.f64()?,
            input.f64()?,
        ];
        history.push(TopologyIteration {
            compliance,
            volume_fraction,
            change,
            beta,
            stress,
            solver_iterations: input.u64()? as usize,
        });
    }
    let status = match input.take(1)?[0] {
        0 => TopologyStatus::Converged,
        1 => TopologyStatus::IterationLimit,
        2 => TopologyStatus::Stopped,
        _ => return Err(damaged("an unknown end of a topology optimization")),
    };
    let update = match input.take(1)?[0] {
        0 => UpdateMethod::OptimalityCriteria,
        1 => UpdateMethod::Mma,
        _ => return Err(damaged("an unknown update method")),
    };
    let (penalty, design_volume, target) = (input.f64()?, input.f64()?, input.f64()?);
    let stress_limit = match input.take(1)?[0] {
        0 => None,
        1 => Some(input.f64()?),
        _ => return Err(damaged("an unknown stress limit")),
    };
    let anchor_count = input.count(4)?;
    let mut anchors = Vec::with_capacity(anchor_count);
    for _ in 0..anchor_count {
        let anchor = input.u32()?;
        if anchor as usize >= count {
            return Err(damaged("an anchor voxel out of range"));
        }
        anchors.push(anchor);
    }
    let verification = match input.take(1)?[0] {
        0 => None,
        kind @ (1 | 2) => {
            let compliance = if kind == 1 {
                Ok(input.f64()?)
            } else {
                Err(input.text()?)
            };
            Some(Verification {
                compliance,
                voxel_compliance: input.f64()?,
                volume: input.f64()?,
            })
        }
        _ => return Err(damaged("an unknown check of an optimized shape")),
    };
    Ok(Some(TopologyResult {
        grid,
        roles,
        density,
        history,
        status,
        update,
        penalty,
        design_volume,
        target,
        verification,
        anchors,
        stress_limit,
        lightest: decode_lightest(input)?,
    }))
}

fn decode_structural(input: &mut Reader<'_>) -> Result<StructuralResults, FeaError> {
    let mut members = Vec::new();
    for _ in 0..input.count(16)? {
        let name = input.text()?;
        let length = input.f64()?;
        // Version 8 (mitcad#4809).
        let mut point =
            || -> Result<[f64; 3], FeaError> { Ok([input.f64()?, input.f64()?, input.f64()?]) };
        let start = point()?;
        let end = point()?;
        let axes = [point()?, point()?];
        let surface = [input.u32()?, input.u32()?];
        let mut cases = Vec::new();
        for _ in 0..input.count(8)? {
            let mut stations = Vec::new();
            for _ in 0..input.count(17 * 8)? {
                let at = input.f64()?;
                let axial = input.f64()?;
                let shear = [input.f64()?, input.f64()?];
                let torsion = input.f64()?;
                let bending = [input.f64()?, input.f64()?];
                let stress = BeamStress {
                    normal_max: input.f64()?,
                    normal_min: input.f64()?,
                    shear: input.f64()?,
                    equivalent: input.f64()?,
                };
                let mut displacement = [0.0; 6];
                for value in &mut displacement {
                    *value = input.f64()?;
                }
                stations.push(MemberStation {
                    at,
                    forces: BeamForces {
                        axial,
                        shear,
                        torsion,
                        bending,
                    },
                    stress,
                    displacement,
                });
            }
            cases.push(stations);
        }
        members.push(MemberResults {
            name,
            length,
            cases,
            start,
            end,
            axes,
            surface,
        });
    }
    let mut shells = Vec::new();
    for _ in 0..input.count(16)? {
        let name = input.text()?;
        let thickness = input.f64()?;
        let mut cases = Vec::new();
        for _ in 0..input.count(24)? {
            cases.push(ShellSummary {
                max_von_mises: [input.f64()?, input.f64()?],
                max_displacement: input.f64()?,
            });
        }
        shells.push(ShellResults {
            name,
            thickness,
            cases,
        });
    }
    let point_count = input.count(24)?;
    let mut points = Vec::with_capacity(point_count);
    for _ in 0..point_count {
        points.push(input.vec3()?);
    }
    let triangle_count = input.count(12)?;
    let mut triangles = Vec::with_capacity(triangle_count);
    for _ in 0..triangle_count {
        let t = [input.u32()?, input.u32()?, input.u32()?];
        if t.iter().any(|&v| v as usize >= point_count) {
            return Err(damaged("a surface triangle names a point out of range"));
        }
        triangles.push(t);
    }
    let case_count = input.count(point_count * 72)?;
    let mut cases = Vec::with_capacity(case_count);
    for _ in 0..case_count {
        let mut displacement = Vec::with_capacity(point_count);
        for _ in 0..point_count {
            displacement.push(input.vec3()?);
        }
        let mut stress = Vec::with_capacity(point_count);
        for _ in 0..point_count {
            let mut s = [0.0; 6];
            for value in &mut s {
                *value = input.f64()?;
            }
            stress.push(SymTensor(s));
        }
        cases.push(DisplayCase {
            displacement,
            stress,
        });
    }
    Ok(StructuralResults {
        members,
        shells,
        points,
        triangles,
        cases,
    })
}

/// The nonlinear section (version 4, mitcad#3279).
fn encode_nonlinear(out: &mut Writer<'_>, nonlinear: Option<&NonlinearResults>) {
    let Some(nonlinear) = nonlinear else {
        out.byte(0);
        return;
    };
    let summary = &nonlinear.summary;
    out.byte(1);
    out.byte(u8::from(summary.large_displacements));
    out.text(&summary.load_case);
    out.count(summary.factors.len());
    out.f64s(&summary.factors);
    out.count(summary.increments.len());
    for increment in &summary.increments {
        out.f64s(&[increment.from, increment.to]);
        out.byte(u8::from(increment.converged));
        out.count(increment.residuals.len());
        out.f64s(&increment.residuals);
    }
    match &summary.stopped {
        Some(why) => {
            out.byte(1);
            out.text(why);
        }
        None => out.byte(0),
    }
    out.count(nonlinear.plastic_strain.len());
    for step in &nonlinear.plastic_strain {
        out.count(step.len());
        for values in step {
            out.f64s(values);
        }
    }
}

/// The contacts' section (mitcad#3278): 0 for none, else 1 and the cases.
fn encode_contact(out: &mut Writer<'_>, contact: Option<&ContactResults>) {
    let Some(contact) = contact else {
        out.byte(0);
        return;
    };
    // 2: with the bolts' lengths (mitcad#6634).
    out.byte(2);
    out.count(contact.cases.len());
    for case in &contact.cases {
        out.text(&case.load_case);
        out.count(case.steps);
        out.count(case.iterations);
        out.count(case.nodes.len());
        for node in &case.nodes {
            out.count(node.node);
            out.f64s(&[node.pressure, node.gap, node.sliding]);
            out.byte(node.status.code());
        }
        out.count(case.contacts.len());
        for summary in &case.contacts {
            out.text(&summary.contact);
            out.f64s(&[
                summary.normal_force,
                summary.friction_force,
                summary.max_pressure,
                summary.max_penetration,
                summary.touching_area,
                summary.sliding_area,
            ]);
        }
        out.count(case.bolts.len());
        for bolt in &case.bolts {
            out.text(&bolt.bolt);
            out.f64s(&[bolt.force, bolt.shortening, bolt.length.unwrap_or(0.0)]);
        }
    }
}

fn decode_nonlinear(
    input: &mut Reader<'_>,
    element_count: usize,
) -> Result<Option<NonlinearResults>, FeaError> {
    match input.take(1)?[0] {
        0 => return Ok(None),
        1 => {}
        _ => return Err(damaged("an unknown part after the heat's")),
    }
    let large_displacements = input.take(1)?[0] != 0;
    let load_case = input.text()?;
    let factor_count = input.count(8)?;
    let mut factors = Vec::with_capacity(factor_count);
    for _ in 0..factor_count {
        factors.push(input.f64()?);
    }
    let increment_count = input.count(25)?;
    let mut increments = Vec::with_capacity(increment_count);
    for _ in 0..increment_count {
        let from = input.f64()?;
        let to = input.f64()?;
        let converged = input.take(1)?[0] != 0;
        let residual_count = input.count(8)?;
        let mut residuals = Vec::with_capacity(residual_count);
        for _ in 0..residual_count {
            residuals.push(input.f64()?);
        }
        increments.push(Increment {
            from,
            to,
            residuals,
            converged,
        });
    }
    let stopped = match input.take(1)?[0] {
        0 => None,
        1 => Some(input.text()?),
        _ => return Err(damaged("an unknown mark of a stop")),
    };
    let step_count = input.count(8)?;
    let mut plastic_strain = Vec::with_capacity(step_count);
    for _ in 0..step_count {
        let count = input.count(80)?;
        if count != element_count {
            return Err(damaged("plastic strains of another mesh"));
        }
        let mut step = Vec::with_capacity(count);
        for _ in 0..count {
            let mut values = [0.0; 10];
            for value in &mut values {
                *value = input.f64()?;
            }
            step.push(values);
        }
        plastic_strain.push(step);
    }
    Ok(Some(NonlinearResults {
        summary: NonlinearSummary {
            large_displacements,
            load_case,
            factors,
            increments,
            stopped,
        },
        plastic_strain,
    }))
}

fn decode_contact(
    input: &mut Reader<'_>,
    node_count: usize,
    lengths: bool,
) -> Result<ContactResults, FeaError> {
    let case_count = input.count(40)?;
    let mut cases = Vec::with_capacity(case_count);
    for _ in 0..case_count {
        let load_case = input.text()?;
        let steps = input.u64()? as usize;
        let iterations = input.u64()? as usize;
        let node_total = input.count(33)?;
        let mut nodes = Vec::with_capacity(node_total);
        for _ in 0..node_total {
            let node = input.index(node_count)?;
            let pressure = input.f64()?;
            let gap = input.f64()?;
            let sliding = input.f64()?;
            let status = ContactStatus::from_code(input.take(1)?[0])
                .ok_or_else(|| damaged("an unknown contact status"))?;
            nodes.push(ContactNode {
                node,
                pressure,
                gap,
                sliding,
                status,
            });
        }
        let summary_count = input.count(56)?;
        let mut contacts = Vec::with_capacity(summary_count);
        for _ in 0..summary_count {
            let contact = input.text()?;
            let mut values = [0.0; 6];
            for value in &mut values {
                *value = input.f64()?;
            }
            contacts.push(ContactSummary {
                contact,
                normal_force: values[0],
                friction_force: values[1],
                max_pressure: values[2],
                max_penetration: values[3],
                touching_area: values[4],
                sliding_area: values[5],
            });
        }
        let bolt_count = input.count(24)?;
        let mut bolts = Vec::with_capacity(bolt_count);
        for _ in 0..bolt_count {
            let bolt = input.text()?;
            let force = input.f64()?;
            let shortening = input.f64()?;
            let length = if lengths { input.f64()? } else { 0.0 };
            bolts.push(BoltForce {
                bolt,
                force,
                shortening,
                length: (length > 0.0).then_some(length),
            });
        }
        cases.push(ContactCase {
            load_case,
            nodes,
            contacts,
            bolts,
            steps,
            iterations,
        });
    }
    Ok(ContactResults { cases })
}

/// The eigen section: 0 for none, else 1, the kind (0 modal, 1
/// buckling), the modes (eigenvalue, rigid, six participation factors,
/// six effective masses), the total masses, the centre of mass and the
/// load case's name if any.
fn encode_eigen(out: &mut Writer<'_>, eigen: Option<&EigenSummary>) {
    let Some(eigen) = eigen else {
        out.byte(0);
        return;
    };
    out.byte(1);
    out.byte(match eigen.kind {
        EigenKind::Modal => 0,
        // 1 without the bodies' stresses at the end (mitcad#6634).
        EigenKind::Buckling => 2,
    });
    out.count(eigen.modes.len());
    for mode in &eigen.modes {
        out.f64s(&[mode.eigenvalue]);
        out.byte(u8::from(mode.rigid));
        out.f64s(&mode.participation);
        out.f64s(&mode.effective_mass);
    }
    out.f64s(&eigen.total_mass);
    out.f64s(&eigen.centre);
    match &eigen.load_case {
        Some(name) => {
            out.byte(1);
            out.text(name);
        }
        None => out.byte(0),
    }
    if eigen.kind == EigenKind::Buckling {
        out.count(eigen.stress.len());
        out.f64s(&eigen.stress);
    }
}

fn decode_eigen(input: &mut Reader) -> Result<Option<EigenSummary>, FeaError> {
    match input.take(1)?[0] {
        0 => return Ok(None),
        1 => {}
        _ => return Err(damaged("an unknown section after the load cases")),
    }
    let (kind, stressed) = match input.take(1)?[0] {
        0 => (EigenKind::Modal, false),
        1 => (EigenKind::Buckling, false),
        2 => (EigenKind::Buckling, true),
        _ => return Err(damaged("the results of an unknown kind of analysis")),
    };
    let count = input.count(105)?;
    let mut modes = Vec::with_capacity(count);
    for _ in 0..count {
        let eigenvalue = input.f64()?;
        let rigid = match input.take(1)?[0] {
            0 => false,
            1 => true,
            _ => return Err(damaged("a rigid mark that is neither yes nor no")),
        };
        let mut participation = [0.0; 6];
        for value in &mut participation {
            *value = input.f64()?;
        }
        let mut effective_mass = [0.0; 6];
        for value in &mut effective_mass {
            *value = input.f64()?;
        }
        modes.push(ModeInfo {
            eigenvalue,
            rigid,
            participation,
            effective_mass,
        });
    }
    let mut total_mass = [0.0; 6];
    for value in &mut total_mass {
        *value = input.f64()?;
    }
    let centre = input.vec3()?;
    let load_case = match input.take(1)?[0] {
        0 => None,
        1 => Some(input.text()?),
        _ => return Err(damaged("a load case mark that is neither yes nor no")),
    };
    let mut stress = Vec::new();
    if stressed {
        for _ in 0..input.count(8)? {
            stress.push(input.f64()?);
        }
    }
    Ok(Some(EigenSummary {
        kind,
        modes,
        total_mass,
        centre,
        load_case,
        stress,
    }))
}

fn decode_thermal(
    input: &mut Reader<'_>,
    node_count: usize,
    element_count: usize,
) -> Result<ThermalSolution, FeaError> {
    let method = decode_method(input)?;
    let dofs = input.u64()? as usize;
    let memory = input.u64()?;
    let device = input.text()?;
    let gpu_full = Some(input.text()?).filter(|gpu| !gpu.is_empty());
    let iterations = input.u64()? as usize;
    let solver_iterations = input.u64()? as usize;
    let temperature_count = input.count(8)?;
    if temperature_count != node_count {
        return Err(damaged("temperatures of another mesh"));
    }
    let mut temperature = Vec::with_capacity(temperature_count);
    for _ in 0..temperature_count {
        temperature.push(input.f64()?);
    }
    let flux_count = input.count(240)?;
    if flux_count != element_count {
        return Err(damaged("heat fluxes of another mesh"));
    }
    let mut flux = Vec::with_capacity(flux_count);
    for _ in 0..flux_count {
        let mut values = [[0.0; 3]; 10];
        for value in &mut values {
            *value = input.vec3()?;
        }
        flux.push(values);
    }
    let heat_count = input.count(16)?;
    let mut heat = Vec::with_capacity(heat_count);
    for _ in 0..heat_count {
        let condition = input.text()?;
        let value = input.f64()?;
        heat.push(ConditionHeat {
            condition,
            heat: value,
        });
    }
    let transient = decode_transient(input, node_count, heat_count)?;
    Ok(ThermalSolution {
        temperature,
        flux,
        heat,
        iterations,
        solver_iterations,
        method,
        dofs,
        memory,
        device,
        gpu_full,
        transient,
    })
}

/// A study over time's part of the heat conduction's section (mitcad#6152).
fn encode_transient(out: &mut Writer<'_>, transient: Option<&TransientResults>) {
    let Some(transient) = transient else {
        out.byte(0);
        return;
    };
    // 2: with the largest error of a step before the rest (mitcad#6634).
    out.byte(2);
    out.f64s(&[transient.step_error]);
    out.byte(u8::from(transient.completed));
    out.byte(u8::from(transient.automatic));
    out.f64s(&[transient.end]);
    out.count(transient.steps);
    out.count(transient.first_order_steps);
    out.count(transient.factorisations);
    out.f64s(&transient.step_range);
    for extreme in [&transient.highest, &transient.lowest] {
        out.f64s(&[extreme.temperature, extreme.time]);
        out.count(extreme.node);
    }
    out.f64s(&[transient.stored]);
    out.count(transient.brought.len());
    for heat in &transient.brought {
        out.text(&heat.condition);
        out.f64s(&[heat.heat]);
    }
    out.count(transient.conductivity.len());
    out.f64s(&transient.conductivity);
    out.count(transient.times.len());
    for (time, (temperature, heat)) in transient
        .times
        .iter()
        .zip(transient.temperature.iter().zip(&transient.heat))
    {
        out.f64s(&[*time]);
        out.f64s(temperature);
        out.f64s(heat);
    }
}

fn decode_transient(
    input: &mut Reader<'_>,
    node_count: usize,
    condition_count: usize,
) -> Result<Option<TransientResults>, FeaError> {
    let step_error = match input.take(1)?[0] {
        0 => return Ok(None),
        1 => 0.0,
        2 => input.f64()?,
        _ => return Err(damaged("an unknown part after the conditions' heat")),
    };
    let mut yes = [false; 2];
    for mark in &mut yes {
        *mark = match input.take(1)?[0] {
            0 => false,
            1 => true,
            _ => return Err(damaged("a mark that is neither yes nor no")),
        };
    }
    let [completed, automatic] = yes;
    let end = input.f64()?;
    let steps = input.u64()? as usize;
    let first_order_steps = input.u64()? as usize;
    let factorisations = input.u64()? as usize;
    let step_range = [input.f64()?, input.f64()?];
    let mut extremes = [Extreme::default(); 2];
    for extreme in &mut extremes {
        extreme.temperature = input.f64()?;
        extreme.time = input.f64()?;
        extreme.node = input.index(node_count)?;
    }
    let [highest, lowest] = extremes;
    let stored = input.f64()?;
    let brought_count = input.count(16)?;
    if brought_count != condition_count {
        return Err(damaged("the heat over time of other conditions"));
    }
    let mut brought = Vec::with_capacity(brought_count);
    for _ in 0..brought_count {
        let condition = input.text()?;
        let heat = input.f64()?;
        brought.push(ConditionHeat { condition, heat });
    }
    let body_count = input.count(8)?;
    let mut conductivity = Vec::with_capacity(body_count);
    for _ in 0..body_count {
        conductivity.push(input.f64()?);
    }
    let time_count = input.count(8 * (1 + node_count + condition_count))?;
    let mut times: Vec<f64> = Vec::with_capacity(time_count);
    let mut temperature = Vec::with_capacity(time_count);
    let mut heat = Vec::with_capacity(time_count);
    for _ in 0..time_count {
        let time = input.f64()?;
        if times.last().is_some_and(|last| *last >= time) {
            return Err(damaged("times that do not rise"));
        }
        times.push(time);
        let mut row = Vec::with_capacity(node_count);
        for _ in 0..node_count {
            row.push(input.f64()?);
        }
        temperature.push(row);
        let mut powers = Vec::with_capacity(condition_count);
        for _ in 0..condition_count {
            powers.push(input.f64()?);
        }
        heat.push(powers);
    }
    if times.is_empty() {
        return Err(damaged("a study over time without times"));
    }
    Ok(Some(TransientResults {
        times,
        temperature,
        heat,
        end,
        completed,
        automatic,
        steps,
        first_order_steps,
        step_error,
        step_range,
        factorisations,
        highest,
        lowest,
        stored,
        brought,
        conductivity,
    }))
}

/// An impact's section (version 17, mitcad#6432).
fn encode_impact(out: &mut Writer<'_>, impact: Option<&ImpactResults>) {
    let Some(impact) = impact else {
        out.mark(false);
        return;
    };
    out.mark(true);
    out.f64s(&[impact.end, impact.planned]);
    out.mark(impact.automatic);
    out.mark(impact.touching);
    out.mark(impact.touched.is_some());
    out.f64s(&impact.touched.unwrap_or_default());
    out.count(impact.steps);
    out.f64s(&[impact.shortest_step]);
    out.count(impact.elements);
    out.count(impact.straightened);
    out.f64s(&[
        impact.added_mass,
        impact.mass,
        impact.estimated_seconds,
        impact.seconds,
    ]);
    let peak = |out: &mut Writer<'_>, peak: &Peak| out.f64s(&[peak.value, peak.time]);
    out.count(impact.bodies.len());
    for body in &impact.bodies {
        out.f64s(&[body.mass]);
        out.mark(body.yields);
        out.mark(body.breaks);
        out.mark(body.follows_speed);
        out.f64s(&body.elastic);
        out.f64s(&[body.plastic]);
        out.count(body.plastic_node);
        peak(out, &body.acceleration);
        out.f64s(&[body.permanent]);
        out.count(body.permanent_node);
        out.count(body.broken);
    }
    out.count(impact.highest_node);
    peak(out, &impact.highest);
    peak(out, &impact.floor_force);
    peak(out, &impact.ball_force);
    out.f32s(&impact.highest_times);
    out.mark(!impact.permanent.is_empty());
    for change in &impact.permanent {
        out.f32s(change);
    }
    out.count(impact.broken.len());
    for broken in &impact.broken {
        out.u32(broken.number);
        out.f64s(&[broken.time]);
    }
    out.count(impact.frames.len());
    for frame in &impact.frames {
        out.f64s(&[frame.time]);
        out.mark(!frame.plastic.is_empty());
        for u in &frame.displacement {
            out.f32s(u);
        }
        for stress in &frame.stress {
            out.f32s(stress);
        }
        out.f32s(&frame.plastic);
    }
    let history = &impact.history;
    out.count(history.times.len());
    for curve in [
        &history.times,
        &history.floor,
        &history.ball,
        &history.supports,
        &history.accelerations,
    ] {
        out.f64s(curve);
    }
    for energies in &history.energies {
        out.f64s(&energies.values());
    }
}

fn decode_impact(
    input: &mut Reader<'_>,
    node_count: usize,
    element_count: usize,
    body_count: usize,
) -> Result<Option<ImpactResults>, FeaError> {
    if !input.mark()? {
        return Ok(None);
    }
    let peak = |input: &mut Reader<'_>| -> Result<Peak, FeaError> {
        Ok(Peak {
            value: input.f64()?,
            time: input.f64()?,
        })
    };
    let (end, planned) = (input.f64()?, input.f64()?);
    let (automatic, touching, met) = (input.mark()?, input.mark()?, input.mark()?);
    let touched = [input.f64()?, input.f64()?];
    let steps = input.u64()? as usize;
    let shortest_step = input.f64()?;
    let elements = input.u64()? as usize;
    let straightened = input.u64()? as usize;
    let [added_mass, mass, estimated_seconds, seconds] =
        [input.f64()?, input.f64()?, input.f64()?, input.f64()?];
    if input.count(1)? != body_count {
        return Err(damaged("an impact of other bodies"));
    }
    let mut bodies = Vec::with_capacity(body_count);
    for _ in 0..body_count {
        bodies.push(BodyImpact {
            mass: input.f64()?,
            yields: input.mark()?,
            breaks: input.mark()?,
            follows_speed: input.mark()?,
            elastic: [input.f64()?, input.f64()?],
            plastic: input.f64()?,
            plastic_node: input.index(node_count)?,
            acceleration: peak(input)?,
            permanent: input.f64()?,
            permanent_node: input.index(node_count)?,
            broken: input.u64()? as usize,
        });
    }
    let highest_node = input.index(node_count)?;
    let (highest, floor_force, ball_force) = (peak(input)?, peak(input)?, peak(input)?);
    // The nodes are counted: their mesh was read.
    let mut highest_times = Vec::with_capacity(node_count);
    for _ in 0..node_count {
        let [time] = input.f32s()?;
        highest_times.push(time);
    }
    let mut permanent = Vec::new();
    if input.mark()? {
        for _ in 0..node_count {
            permanent.push(input.f32s()?);
        }
    }
    let broken_count = input.count(12)?;
    let mut broken = Vec::with_capacity(broken_count);
    for _ in 0..broken_count {
        let number = input.u32()?;
        if number as usize / 8 >= element_count {
            return Err(damaged("a broken element that is not there"));
        }
        broken.push(BrokenElement {
            number,
            time: input.f64()?,
        });
    }
    let frame_count = input.count(9 + 36 * node_count)?;
    let mut frames = Vec::with_capacity(frame_count);
    for _ in 0..frame_count {
        let time = input.f64()?;
        let plastic_kept = input.mark()?;
        let mut displacement = Vec::with_capacity(node_count);
        for _ in 0..node_count {
            displacement.push(input.f32s()?);
        }
        let mut stress = Vec::with_capacity(node_count);
        for _ in 0..node_count {
            stress.push(input.f32s()?);
        }
        let mut plastic = Vec::new();
        if plastic_kept {
            for _ in 0..node_count {
                let [strain] = input.f32s()?;
                plastic.push(strain);
            }
        }
        frames.push(Frame {
            time,
            displacement,
            stress,
            plastic,
        });
    }
    let samples = input.count(8 * (4 + body_count + 9))?;
    let curve = |input: &mut Reader<'_>, count: usize| -> Result<Vec<f64>, FeaError> {
        (0..count).map(|_| input.f64()).collect()
    };
    let times = curve(input, samples)?;
    let floor = curve(input, samples)?;
    let ball = curve(input, samples)?;
    let supports = curve(input, samples)?;
    let accelerations = curve(input, samples * body_count)?;
    let mut energies = Vec::with_capacity(samples);
    for _ in 0..samples {
        let mut values = [0.0; 9];
        for value in &mut values {
            *value = input.f64()?;
        }
        energies.push(Energies::of(values));
    }
    Ok(Some(ImpactResults {
        end,
        planned,
        automatic,
        touching,
        touched: met.then_some(touched),
        steps,
        shortest_step,
        elements,
        straightened,
        added_mass,
        mass,
        estimated_seconds,
        seconds,
        bodies,
        highest_node,
        highest,
        highest_times,
        floor_force,
        ball_force,
        permanent,
        broken,
        frames,
        history: History {
            times,
            floor,
            ball,
            supports,
            accelerations,
            energies,
        },
    }))
}

fn decode_method(input: &mut Reader<'_>) -> Result<Method, FeaError> {
    match input.take(1)?[0] {
        0 => Ok(Method::Direct),
        1 => Ok(Method::Iterative),
        other => Err(damaged(&format!("unknown solver {other}"))),
    }
}

/// Reads a file's bytes.
pub fn decode(bytes: &[u8]) -> Result<StoredResults, FeaError> {
    let mut input = Reader { bytes, at: 0 };
    if input.take(MAGIC.len())? != MAGIC {
        return Err(damaged("it is not a results file"));
    }
    let version = input.u32()?;
    if version != VERSION {
        return Err(damaged(&format!(
            "format version {version}, this one reads {VERSION}"
        )));
    }
    let key = input.text()?;
    let node_count = input.count(24)?;
    let mut nodes = Vec::with_capacity(node_count);
    for _ in 0..node_count {
        nodes.push(input.vec3()?);
    }
    let element_count = input.count(88)?;
    let mut elements = Vec::with_capacity(element_count);
    for _ in 0..element_count {
        let mut element = [0; 10];
        for node in &mut element {
            *node = input.index(node_count)?;
        }
        let body = input.u64()? as usize;
        elements.push(Tet10 {
            nodes: element,
            body,
        });
    }
    let face_count = input.count(20)?;
    let mut faces = Vec::with_capacity(face_count);
    for _ in 0..face_count {
        let element = input.index(element_count)?;
        let local = input.index(4)?;
        let face = input.u32()?;
        faces.push(BoundaryFace {
            element,
            local,
            face,
        });
    }
    let edge_count = input.count(28)?;
    let mut edges = Vec::with_capacity(edge_count);
    for _ in 0..edge_count {
        let mut segment = [0; 3];
        for node in &mut segment {
            *node = input.index(node_count)?;
        }
        let edge = input.u32()?;
        edges.push(BoundaryEdge {
            nodes: segment,
            edge,
        });
    }
    let vertex_count = input.count(12)?;
    let mut vertices = Vec::with_capacity(vertex_count);
    for _ in 0..vertex_count {
        let node = input.index(node_count)?;
        let vertex = input.u32()?;
        vertices.push(TaggedVertex { node, vertex });
    }
    let body_count = input.count(8)?;
    let mut bodies = Vec::with_capacity(body_count);
    for _ in 0..body_count {
        bodies.push(input.text()?);
    }
    if elements.iter().any(|element| element.body >= body_count) {
        return Err(damaged("an element names a body the file does not list"));
    }
    let method = match input.take(1)?[0] {
        0 => Method::Direct,
        1 => Method::Iterative,
        other => return Err(damaged(&format!("unknown solver {other}"))),
    };
    let dofs = input.u64()? as usize;
    let memory = input.u64()?;
    let device = input.text()?;
    let gpu_full = Some(input.text()?).filter(|gpu| !gpu.is_empty());
    let case_count = input.count(16)?;
    let mut cases = Vec::with_capacity(case_count);
    for _ in 0..case_count {
        let load_case = input.text()?;
        let iterations = input.u64()? as usize;
        let mut displacement = Vec::with_capacity(node_count);
        for _ in 0..node_count {
            displacement.push(input.vec3()?);
        }
        let mut fields = [Vec::new(), Vec::new()];
        for field in &mut fields {
            field.reserve(element_count.min(input.left() / 480));
            for _ in 0..element_count {
                let mut tensors = [SymTensor::default(); 10];
                for tensor in &mut tensors {
                    for value in &mut tensor.0 {
                        *value = input.f64()?;
                    }
                }
                field.push(tensors);
            }
        }
        let [strain, stress] = fields;
        let reaction_count = input.count(56)?;
        let mut reactions = Vec::with_capacity(reaction_count);
        for _ in 0..reaction_count {
            let support = input.text()?;
            let force = input.vec3()?;
            let moment = input.vec3()?;
            reactions.push(Reaction {
                support,
                force,
                moment,
            });
        }
        let applied = Applied {
            force: input.vec3()?,
            moment: input.vec3()?,
        };
        cases.push(StaticResult {
            load_case,
            displacement,
            strain,
            stress,
            reactions,
            iterations,
            applied,
        });
    }
    let mesh_info = input.text()?;
    let eigen = decode_eigen(&mut input)?;
    if eigen
        .as_ref()
        .is_some_and(|eigen| eigen.modes.len() != cases.len())
    {
        return Err(damaged("the modes and their shapes do not match"));
    }
    let thermal = match input.take(1)?[0] {
        0 => None,
        1 => Some(decode_thermal(&mut input, node_count, element_count)?),
        _ => return Err(damaged("an unknown part after the mesh's information")),
    };
    if thermal
        .as_ref()
        .and_then(|thermal| thermal.transient.as_ref())
        .is_some_and(|transient| transient.conductivity.len() != bodies.len())
    {
        return Err(damaged("the conductivities of other bodies"));
    }
    let nonlinear = decode_nonlinear(&mut input, element_count)?;
    if let Some(nonlinear) = &nonlinear {
        let plastic = nonlinear.plastic_strain.len();
        if nonlinear.summary.factors.len() != cases.len()
            || (plastic != 0 && plastic != cases.len())
        {
            return Err(damaged("the load steps and their results do not match"));
        }
    }
    let contact = match input.take(1)?[0] {
        0 => None,
        mark @ (1 | 2) => Some(decode_contact(&mut input, node_count, mark == 2)?),
        _ => return Err(damaged("an unknown part after the heat's results")),
    };
    if contact
        .as_ref()
        .is_some_and(|contact| contact.cases.len() != cases.len())
    {
        return Err(damaged("the contacts' results and the cases do not match"));
    }
    let structural = match input.take(1)?[0] {
        0 => None,
        1 => Some(decode_structural(&mut input)?),
        _ => return Err(damaged("an unknown part after the contacts' results")),
    };
    if structural.as_ref().is_some_and(|s| {
        s.cases.len() != cases.len()
            || s.members.iter().any(|m| m.cases.len() != cases.len())
            || s.shells.iter().any(|m| m.cases.len() != cases.len())
    }) {
        return Err(damaged(
            "the beams' and shells' results and the cases do not match",
        ));
    }
    let topology = decode_topology(&mut input)?;
    let printed = decode_printed(&mut input, elements.len())?;
    let vibration = decode_vibration(&mut input, node_count, bodies.len())?;
    let impact = decode_impact(&mut input, nodes.len(), elements.len(), bodies.len())?;
    if input.left() != 0 {
        return Err(damaged("bytes after the last part"));
    }
    Ok(StoredResults {
        key,
        mesh: Mesh {
            nodes,
            elements,
            faces,
            edges,
            vertices,
        },
        bodies,
        mesh_info,
        solution: StaticSolution {
            cases,
            method,
            dofs,
            memory,
            device,
            gpu_full,
        },
        eigen,
        thermal,
        nonlinear,
        contact,
        structural,
        topology,
        printed,
        vibration,
        impact,
    })
}

fn damaged(text: &str) -> FeaError {
    FeaError::Damaged(text.to_string())
}

/// Gives the bytes on in blocks; after the first block that is refused it
/// takes no more.
struct Writer<'a> {
    block: Vec<u8>,
    to: &'a mut dyn FnMut(&[u8]) -> io::Result<()>,
    ended: io::Result<()>,
}

impl<'a> Writer<'a> {
    fn new(to: &'a mut dyn FnMut(&[u8]) -> io::Result<()>) -> Self {
        Self {
            block: Vec::with_capacity(BLOCK + 64),
            to,
            ended: Ok(()),
        }
    }

    /// Gives the last block on.
    fn finish(mut self) -> io::Result<()> {
        self.give();
        self.ended
    }

    fn give(&mut self) {
        if self.ended.is_ok() && !self.block.is_empty() {
            self.ended = (self.to)(&self.block);
        }
        self.block.clear();
    }

    fn bytes(&mut self, bytes: &[u8]) {
        self.block.extend_from_slice(bytes);
        if self.block.len() >= BLOCK {
            self.give();
        }
    }

    fn byte(&mut self, value: u8) {
        self.bytes(&[value]);
    }

    fn u32(&mut self, value: u32) {
        self.bytes(&value.to_le_bytes());
    }

    fn u64(&mut self, value: u64) {
        self.bytes(&value.to_le_bytes());
    }

    fn count(&mut self, value: usize) {
        self.u64(value as u64);
    }

    fn f64s(&mut self, values: &[f64]) {
        for value in values {
            self.bytes(&value.to_le_bytes());
        }
    }

    fn f32s(&mut self, values: &[f32]) {
        for value in values {
            self.bytes(&value.to_le_bytes());
        }
    }

    fn mark(&mut self, yes: bool) {
        self.byte(u8::from(yes));
    }

    fn text(&mut self, text: &str) {
        self.count(text.len());
        self.bytes(text.as_bytes());
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn left(&self) -> usize {
        self.bytes.len() - self.at
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], FeaError> {
        if n > self.left() {
            return Err(damaged("it ends too early"));
        }
        let slice = &self.bytes[self.at..self.at + n];
        self.at += n;
        Ok(slice)
    }

    fn u32(&mut self) -> Result<u32, FeaError> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn u64(&mut self) -> Result<u64, FeaError> {
        let mut array = [0; 8];
        array.copy_from_slice(self.take(8)?);
        Ok(u64::from_le_bytes(array))
    }

    fn f64(&mut self) -> Result<f64, FeaError> {
        Ok(f64::from_bits(self.u64()?))
    }

    fn f32s<const N: usize>(&mut self) -> Result<[f32; N], FeaError> {
        let mut out = [0.0; N];
        for value in &mut out {
            *value = f32::from_bits(self.u32()?);
        }
        Ok(out)
    }

    fn mark(&mut self) -> Result<bool, FeaError> {
        match self.take(1)?[0] {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(damaged("a mark that is neither yes nor no")),
        }
    }

    fn vec3(&mut self) -> Result<[f64; 3], FeaError> {
        Ok([self.f64()?, self.f64()?, self.f64()?])
    }

    /// `count` numbers.
    fn f64s(&mut self, count: usize) -> Result<Vec<f64>, FeaError> {
        let bytes = self.take(
            count
                .checked_mul(8)
                .ok_or_else(|| damaged("too many numbers"))?,
        )?;
        let numbers = bytes.as_chunks::<8>().0.iter();
        Ok(numbers.map(|own| f64::from_le_bytes(*own)).collect())
    }

    /// `count` vectors.
    fn vec3s(&mut self, count: usize) -> Result<Vec<[f64; 3]>, FeaError> {
        let values = self.f64s(
            count
                .checked_mul(3)
                .ok_or_else(|| damaged("too many numbers"))?,
        )?;
        Ok(values.as_chunks::<3>().0.to_vec())
    }

    /// A count of items of at least `size` bytes each, no more than the
    /// bytes left hold.
    fn count(&mut self, size: usize) -> Result<usize, FeaError> {
        let count = self.u64()?;
        if count > (self.left() / size.max(1)) as u64 {
            return Err(damaged("a count larger than the file"));
        }
        Ok(count as usize)
    }

    /// An index below `limit`.
    fn index(&mut self, limit: usize) -> Result<usize, FeaError> {
        let index = self.u64()?;
        if index >= limit as u64 {
            return Err(damaged("an index out of range"));
        }
        Ok(index as usize)
    }

    fn text(&mut self) -> Result<String, FeaError> {
        let length = self.count(1)?;
        String::from_utf8(self.take(length)?.to_vec())
            .map_err(|_| damaged("a text that is not UTF-8"))
    }
}
