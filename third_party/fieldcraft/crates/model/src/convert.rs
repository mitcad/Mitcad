//! Every dimensional number of the model with its quantity: the model expressed in another unit
//! system ([`Model::converted`]: a deck in a chosen system, the millimetres the meshers work in)
//! and back ([`Model::from_converted`]).
//!
//! The visitors destructure every type field by field, so a new field does not compile until it
//! is given its quantity here (or said to be dimensionless).

use crate::steps::{FluidFv, ForceReference};
use crate::units::Quantity as Q;
use crate::*;

/// Calls `f` with every dimensional number of a value and its quantity.
pub(crate) trait Quantities {
    fn quantities(&mut self, f: &mut dyn FnMut(Q, &mut f64));
}

fn each(values: &mut [f64], q: Q, f: &mut dyn FnMut(Q, &mut f64)) {
    for v in values {
        f(q, v);
    }
}

impl Quantities for Material {
    fn quantities(&mut self, f: &mut dyn FnMut(Q, &mut f64)) {
        // Relative permittivity and permeability are dimensionless.
        let Material {
            elastic,
            hyperelastic,
            electromagnetic,
            density,
            fluid,
            plastic,
            damage,
            erosion,
            thermal,
            pvt,
            phase_change,
            temperature_dependent,
        } = self;
        match elastic {
            Some(Elastic::Isotropic { young, poisson: _ }) => f(Q::Pressure, young),
            Some(Elastic::EngineeringConstants { young, poisson: _, shear }) => {
                each(young, Q::Pressure, f);
                each(shear, Q::Pressure, f);
            }
            None => {}
        }
        match hyperelastic {
            Some(Hyperelastic::NeoHookean {}) | None => {}
            Some(Hyperelastic::MooneyRivlin { c01 }) => f(Q::Pressure, c01),
            Some(Hyperelastic::Yeoh { c20, c30 }) => {
                f(Q::Pressure, c20);
                f(Q::Pressure, c30);
            }
        }
        if let Some(em) = electromagnetic {
            // The permittivity and permeability are ratios.
            each(&mut em.magnetization, Q::Magnetization, f);
        }
        if let Some(rho) = density {
            f(Q::Density, rho);
        }
        match fluid {
            Some(Fluid::Newtonian { viscosity }) => f(Q::DynamicViscosity, viscosity),
            Some(Fluid::PowerLaw { consistency, index: _, reference_shear_rate }) => {
                // The consistency is the viscosity at the reference rate (1/s when left out).
                f(Q::DynamicViscosity, consistency);
                if let Some(r) = reference_shear_rate {
                    f(Q::StrainRate, r);
                }
            }
            Some(Fluid::CarreauYasuda { zero_shear_viscosity, infinite_shear_viscosity, time_constant, a: _, index: _ }) => {
                f(Q::DynamicViscosity, zero_shear_viscosity);
                f(Q::DynamicViscosity, infinite_shear_viscosity);
                f(Q::Time, time_constant);
            }
            Some(Fluid::Cross { zero_shear_viscosity, time_constant, index: _ }) => {
                f(Q::DynamicViscosity, zero_shear_viscosity);
                f(Q::Time, time_constant);
            }
            Some(Fluid::CrossWlf { d1, d2, a1: _, a2, critical_stress, index: _ }) => {
                f(Q::DynamicViscosity, d1);
                f(Q::Temperature, d2);
                f(Q::TemperatureDifference, a2);
                f(Q::Pressure, critical_stress);
            }
            None => {}
        }
        match plastic {
            Some(Plastic::Bilinear { yield_stress, hardening_modulus, hardening: _ }) => {
                f(Q::Pressure, yield_stress);
                f(Q::Pressure, hardening_modulus);
            }
            Some(Plastic::Table { points }) => {
                for HardeningPoint { strain: _, stress } in points {
                    f(Q::Pressure, stress);
                }
            }
            Some(Plastic::JohnsonCook {
                a,
                b,
                n: _,
                c: _,
                m: _,
                reference_strain_rate,
                room_temperature,
                melt_temperature,
                specific_heat,
                taylor_quinney: _,
            }) => {
                f(Q::Pressure, a);
                f(Q::Pressure, b);
                f(Q::StrainRate, reference_strain_rate);
                f(Q::Temperature, room_temperature);
                f(Q::Temperature, melt_temperature);
                if let Some(c) = specific_heat {
                    f(Q::SpecificHeat, c);
                }
            }
            None => {}
        }
        // Johnson–Cook damage constants and the erosion strain are dimensionless.
        let _: (&mut Option<Damage>, &mut Option<Erosion>) = (damage, erosion);
        if let Some(Thermal { conductivity, specific_heat, expansion, reference_temperature }) = thermal {
            directional(conductivity, Q::ThermalConductivity, f);
            if let Some(c) = specific_heat {
                f(Q::SpecificHeat, c);
            }
            directional(expansion, Q::ThermalExpansion, f);
            f(Q::Temperature, reference_temperature);
        }
        if let Some(Pvt::Tait { melt, solid, b5, b6, b7, b8, b9 }) = pvt {
            for TaitDomain { b1, b2, b3, b4 } in [melt, solid] {
                f(Q::SpecificVolume, b1);
                f(Q::SpecificVolumePerTemperature, b2);
                f(Q::Pressure, b3);
                f(Q::ThermalExpansion, b4);
            }
            f(Q::Temperature, b5);
            f(Q::TemperaturePerPressure, b6);
            f(Q::SpecificVolume, b7);
            f(Q::ThermalExpansion, b8);
            f(Q::InversePressure, b9);
        }
        if let Some(PhaseChange { latent_heat, solidus, liquidus }) = phase_change {
            f(Q::SpecificEnergy, latent_heat);
            f(Q::Temperature, solidus);
            f(Q::Temperature, liquidus);
        }
        for (q, table) in temperature_dependent.iter_mut().flat_map(|d| d.tables_mut()) {
            for [t, v] in &mut table.0 {
                f(Q::Temperature, t);
                f(q, v);
            }
        }
    }
}

fn directional(d: &mut Option<Directional>, q: Q, f: &mut dyn FnMut(Q, &mut f64)) {
    match d {
        Some(Directional::Isotropic(v)) => f(q, v),
        Some(Directional::Orthotropic(v)) => each(v, q, f),
        None => {}
    }
}

impl Quantities for Section {
    fn quantities(&mut self, f: &mut dyn FnMut(Q, &mut f64)) {
        let Section { set: _, material: _, kind, formulation: _, reference_point: _ } = self;
        match kind {
            SectionKind::Solid {} | SectionKind::Axisymmetric { .. } => {}
            SectionKind::Shell { thickness, offset: _, points: _ } => f(Q::Length, thickness),
            SectionKind::Beam { profile, orientation: _ } => match profile {
                BeamProfile::Rectangle { width, height } => {
                    f(Q::Length, width);
                    f(Q::Length, height);
                }
                BeamProfile::Circle { radius } => f(Q::Length, radius),
                BeamProfile::Pipe { radius, thickness } => {
                    f(Q::Length, radius);
                    f(Q::Length, thickness);
                }
                BeamProfile::I { height, width, web, flange } => {
                    for v in [height, width, web, flange] {
                        f(Q::Length, v);
                    }
                }
                BeamProfile::Box { width, height, thickness } => {
                    for v in [width, height, thickness] {
                        f(Q::Length, v);
                    }
                }
                BeamProfile::General { area, iy, iz, torsion, shear_y, shear_z } => {
                    for v in [area, shear_y, shear_z] {
                        f(Q::Area, v);
                    }
                    for v in [iy, iz, torsion] {
                        f(Q::SecondMomentOfArea, v);
                    }
                }
            },
            SectionKind::Rod { area } => f(Q::Area, area),
            SectionKind::PlaneStress { thickness } | SectionKind::PlaneStrain { thickness } | SectionKind::GeneralizedPlaneStrain { thickness } => {
                f(Q::Length, thickness)
            }
            SectionKind::AxisymmetricShell { thickness } => f(Q::Length, thickness),
        }
    }
}

impl Quantities for Friction {
    fn quantities(&mut self, f: &mut dyn FnMut(Q, &mut f64)) {
        let Friction { static_coefficient: _, kinetic: _, decay } = self;
        f(Q::InverseVelocity, decay);
    }
}

impl Quantities for PointMass {
    fn quantities(&mut self, f: &mut dyn FnMut(Q, &mut f64)) {
        let PointMass { target: _, mass, inertia } = self;
        match mass {
            Some(Mass::Isotropic(m)) => f(Q::Mass, m),
            Some(Mass::Directional(m)) => each(m, Q::Mass, f),
            None => {}
        }
        if let Some(i) = inertia {
            each(i, Q::RotaryInertia, f);
        }
    }
}

impl Quantities for Spring {
    fn quantities(&mut self, f: &mut dyn FnMut(Q, &mut f64)) {
        // Along degree of freedom 4 to 6 a spring is torsional.
        let torsional = |d: &Direction| matches!(d, Direction::Dof(4..=6));
        match self {
            Spring::Spring { first: _, second: _, direction, stiffness } => {
                f(if torsional(direction) { Q::RotationalStiffness } else { Q::Stiffness }, stiffness)
            }
            Spring::Dashpot { first: _, second: _, direction, coefficient } => {
                f(if torsional(direction) { Q::RotationalDamping } else { Q::Damping }, coefficient)
            }
        }
    }
}

impl Quantities for Connector {
    fn quantities(&mut self, f: &mut dyn FnMut(Q, &mut f64)) {
        let Connector { kind: _, first: _, second: _, axis: _, axis2: _, stiffness, damping } = self;
        if let Some(k) = stiffness {
            each(&mut k[..3], Q::Stiffness, f);
            each(&mut k[3..], Q::RotationalStiffness, f);
        }
        if let Some(c) = damping {
            each(&mut c[..3], Q::Damping, f);
            each(&mut c[3..], Q::RotationalDamping, f);
        }
    }
}

impl Quantities for BoundaryCondition {
    fn quantities(&mut self, f: &mut dyn FnMut(Q, &mut f64)) {
        match self {
            BoundaryCondition::Fixed { target: _ }
            | BoundaryCondition::Symmetry { target: _, plane: _ }
            | BoundaryCondition::PerfectConductor { target: _ } => {}
            // The conductivity is an electrical conductivity (stored in S/m, like every quantity in
            // SI); the permeability is a ratio.
            BoundaryCondition::Conductor { target: _, conductivity, permeability: _ } => f(Q::ElectricalConductivity, conductivity),
            BoundaryCondition::WaveguidePort { target: _, port: _ } | BoundaryCondition::Absorbing { target: _ } => {}
            // A reflection is a ratio.
            BoundaryCondition::MatchedLayer { target: _, reflection: _ } => {}
            // Three displacements, then three rotations.
            BoundaryCondition::Displacement { target: _, values } => {
                for (i, v) in values.iter_mut().enumerate() {
                    if let Some(v) = v {
                        f(if i < 3 { Q::Length } else { Q::Angle }, v);
                    }
                }
            }
            BoundaryCondition::Temperature { target: _, value } => f(Q::Temperature, value),
            BoundaryCondition::Frictionless { target: _ } => {}
            // The axis's direction is a ratio; its point and the held displacements are lengths.
            BoundaryCondition::Cylindrical { target: _, origin, axis: _, radial, axial, tangential } => {
                each(origin, Q::Length, f);
                for v in [radial, axial, tangential].into_iter().flatten() {
                    f(Q::Length, v);
                }
            }
            BoundaryCondition::MagneticPotential { target: _, value } => f(Q::MagneticVectorPotential, value),
        }
    }
}

impl Quantities for Load {
    fn quantities(&mut self, f: &mut dyn FnMut(Q, &mut f64)) {
        match self {
            Load::Force { target: _, vector, distribution: _ } => each(vector, Q::Force, f),
            Load::Moment { target: _, vector, distribution: _ } => each(vector, Q::Moment, f),
            Load::Traction { set: _, vector } => each(vector, Q::Pressure, f),
            Load::Pressure { set: _, magnitude } => f(Q::Pressure, magnitude),
            Load::Gravity { acceleration, set: _ } => each(acceleration, Q::Acceleration, f),
            Load::BodyForce { set: _, vector } => each(vector, Q::ForcePerVolume, f),
            Load::Centrifugal { angular_velocity, point, axis: _, set: _ } => {
                f(Q::AngularVelocity, angular_velocity);
                each(point, Q::Length, f);
            }
            Load::SurfaceFlux { set: _, flux } => f(Q::HeatFlux, flux),
            Load::Convection { set: _, film, sink } => {
                f(Q::HeatTransferCoefficient, film);
                f(Q::Temperature, sink);
            }
            Load::Radiation { set: _, emissivity: _, ambient } => f(Q::Temperature, ambient),
            Load::HeatSource { set: _, power } => f(Q::HeatGeneration, power),
            Load::CurrentDensity { set: _, density } => f(Q::ElectricCurrentDensity, density),
            Load::Temperature { target: _, value } => f(Q::Temperature, value),
            Load::PipePressure { set: _, internal, external } => {
                f(Q::Pressure, internal);
                f(Q::Pressure, external);
            }
            // The up direction is a direction: any length, no unit.
            Load::HydrostaticPressure { set: _, density, level, gravity, up: _ } => {
                f(Q::Density, density);
                f(Q::Length, level);
                if let Some(g) = gravity {
                    f(Q::Acceleration, g);
                }
            }
            Load::BearingLoad { set: _, origin, axis: _, force } => {
                each(origin, Q::Length, f);
                each(force, Q::Force, f);
            }
            Load::RemoteLoad { set: _, point, force, moment } => {
                each(point, Q::Length, f);
                each(force, Q::Force, f);
                each(moment, Q::Moment, f);
            }
            // The units carry no electric current: a moment is given and stored in A·m, a field in
            // V/m (as a conductor's conductivity in S/m); a direction has no unit.
            Load::Dipole { point, moment: _ } => each(point, Q::Length, f),
            Load::PlaneWave { direction: _, field: _ } => {}
        }
    }
}

fn face_condition(c: &mut FaceCondition, f: &mut dyn FnMut(Q, &mut f64)) {
    match c {
        FaceCondition::Wall {} | FaceCondition::Slip {} | FaceCondition::Symmetry {} | FaceCondition::Periodic {} => {}
        FaceCondition::MovingWall { velocity } | FaceCondition::Velocity { velocity, profile: _ } => each(velocity, Q::Velocity, f),
        FaceCondition::Pressure { pressure, .. } => f(Q::Pressure, pressure),
    }
}

fn thermal_condition(c: &mut ThermalCondition, f: &mut dyn FnMut(Q, &mut f64)) {
    match c {
        ThermalCondition::Adiabatic {} => {}
        ThermalCondition::Temperature { value } => f(Q::Temperature, value),
        ThermalCondition::Flux { value } => f(Q::HeatFlux, value),
    }
}

impl Quantities for FluidDomain {
    fn quantities(&mut self, f: &mut dyn FnMut(Q, &mut f64)) {
        let FluidDomain {
            material: _,
            min,
            max,
            spacing,
            faces,
            obstacles: _,
            surfaces,
            initial_velocity,
            acceleration,
            tolerance,
            thermal,
            porous,
            fans,
            actuator_disks,
            baffles,
            free_surface,
            layers,
            refinement,
        } = self;
        each(min, Q::Length, f);
        each(max, Q::Length, f);
        f(Q::Length, spacing);
        for Refinement { level: _, min, max } in refinement {
            each(min, Q::Length, f);
            each(max, Q::Length, f);
        }
        let BoxFaces { x_min, x_max, y_min, y_max, z_min, z_max } = faces;
        for c in [x_min, x_max, y_min, y_max, z_min, z_max] {
            face_condition(c, f);
        }
        for SurfaceBoundary { face: _, condition } in surfaces {
            match condition {
                SurfaceCondition::Wall {} => {}
                SurfaceCondition::MovingWall { velocity } => each(velocity, Q::Velocity, f),
            }
        }
        each(initial_velocity, Q::Velocity, f);
        each(acceleration, Q::Acceleration, f);
        if let Some(t) = tolerance {
            f(Q::Length, t);
        }
        for AbsorbingLayer { face: _, width, reflection: _, reference_velocity } in layers {
            f(Q::Length, width);
            if let Some(v) = reference_velocity {
                each(v, Q::Velocity, f);
            }
        }
        for ThinWall { name: _, axis: _, position, conductance } in baffles {
            f(Q::Length, position);
            f(Q::HeatTransferCoefficient, conductance);
        }
        if let Some(FluidThermal { initial_temperature, gravity, expansion, faces, surfaces, solids, contacts, temperature_zero }) = thermal {
            f(Q::Temperature, initial_temperature);
            f(Q::Temperature, temperature_zero);
            each(gravity, Q::Acceleration, f);
            if let Some(b) = expansion {
                f(Q::ThermalExpansion, b);
            }
            let BoxThermalFaces { x_min, x_max, y_min, y_max, z_min, z_max } = faces;
            for c in [x_min, x_max, y_min, y_max, z_min, z_max] {
                thermal_condition(c, f);
            }
            for SurfaceThermalBoundary { face: _, condition } in surfaces {
                thermal_condition(condition, f);
            }
            for ConductingSolid { body: _, material: _, power, limit, radiation } in solids {
                f(Q::Power, power);
                if let Some(t) = limit {
                    f(Q::Temperature, t);
                }
                if let Some(SurfaceRadiation { emissivity: _, ambient }) = radiation {
                    f(Q::Temperature, ambient);
                }
            }
            for ThermalContact { bodies: _, resistance, thickness, conductivity } in contacts {
                if let Some(r) = resistance {
                    f(Q::ThermalContactResistance, r);
                }
                if let Some(t) = thickness {
                    f(Q::Length, t);
                }
                if let Some(k) = conductivity {
                    f(Q::ThermalConductivity, k);
                }
            }
        }
        for PorousZone { name: _, min, max, axis: _, resistance } in porous {
            each(min, Q::Length, f);
            each(max, Q::Length, f);
            match resistance {
                Resistance::DarcyForchheimer { permeability, inertial } => {
                    f(Q::Area, permeability);
                    f(Q::InverseLength, inertial);
                }
                Resistance::LossCoefficient { coefficient: _ } => {}
            }
        }
        for Fan { name: _, min, max, direction: _, curve, relaxation: _ } in fans {
            each(min, Q::Length, f);
            each(max, Q::Length, f);
            for [flow, rise] in curve {
                f(Q::VolumeFlow, flow);
                f(Q::Pressure, rise);
            }
        }
        for ActuatorDisk { name: _, center, axis: _, radius, hub_radius, thickness, thrust, torque } in actuator_disks {
            each(center, Q::Length, f);
            f(Q::Length, radius);
            f(Q::Length, hub_radius);
            f(Q::Length, thickness);
            f(Q::Force, thrust);
            f(Q::Moment, torque);
        }
        if let Some(FreeSurface { liquid }) = free_surface {
            for LiquidRegion { min, max } in liquid {
                each(min, Q::Length, f);
                each(max, Q::Length, f);
            }
        }
    }
}

impl Quantities for FluidRegion {
    fn quantities(&mut self, f: &mut dyn FnMut(Q, &mut f64)) {
        let FluidRegion { material: _, bodies: _, boundaries, periodic: _, depth: _, initial_velocity, acceleration, mach: _ } = self;
        each(initial_velocity, Q::Velocity, f);
        each(acceleration, Q::Acceleration, f);
        for RegionBoundary { faces: _, condition } in boundaries {
            match condition {
                RegionCondition::Wall {} => {}
                RegionCondition::MovingWall { velocity } => each(velocity, Q::Velocity, f),
                RegionCondition::RotatingWall { spin, about } => {
                    each(spin, Q::AngularVelocity, f);
                    each(about, Q::Length, f);
                }
                RegionCondition::Inflow { velocity, gust: _ } => each(velocity, Q::Velocity, f),
                RegionCondition::Outflow { pressure } => f(Q::Pressure, pressure),
            }
        }
    }
}

impl Quantities for FluidFv {
    fn quantities(&mut self, f: &mut dyn FnMut(Q, &mut f64)) {
        let FluidFv { domain: _, end_time, time_step, frames: _, frames_from, ramp, reference, probes, vorticity_range: _ } = self;
        f(Q::Time, end_time);
        for t in [time_step, frames_from, ramp].into_iter().flatten() {
            f(Q::Time, t);
        }
        if let Some(ForceReference { speed, length, depth }) = reference {
            f(Q::Velocity, speed);
            f(Q::Length, length);
            f(Q::Length, depth);
        }
        for p in probes {
            each(p, Q::Length, f);
        }
    }
}

impl Quantities for Step {
    fn quantities(&mut self, f: &mut dyn FnMut(Q, &mut f64)) {
        let Step { name: _, procedure, output: _, boundary_conditions: _, loads: _ } = self;
        match procedure {
            Procedure::Static {} | Procedure::CoupledTemperatureDisplacement {} | Procedure::Magnetostatic {} => {}
            Procedure::Frequency { modes: _, min_hz, max_hz } | Procedure::Cavity { modes: _, min_hz, max_hz, order: _ } => {
                for v in [min_hz, max_hz].into_iter().flatten() {
                    f(Q::Frequency, v);
                }
            }
            Procedure::Driven { start_hz, stop_hz, points: _, order: _ } => {
                f(Q::Frequency, start_hz);
                f(Q::Frequency, stop_hz);
            }
            Procedure::Harmonic(h) => {
                let Harmonic { start_hz, stop_hz, points: _, spacing: _, damping, phases } = h;
                f(Q::Frequency, start_hz);
                f(Q::Frequency, stop_hz);
                // α is a rate (per time unit), β a time; the loss factor has no unit.
                let Damping { alpha, beta, structural: _ } = damping;
                f(Q::StrainRate, alpha);
                f(Q::Time, beta);
                for LoadPhase { load: _, phase } in phases {
                    f(Q::Angle, phase);
                }
            }
            // The shift is a load factor.
            Procedure::Buckle { modes: _, shift: _ } => {}
            Procedure::ExplicitDynamic(e) => {
                let ExplicitDynamic {
                    end_time,
                    dt_scale: _,
                    max_increments: _,
                    output_interval,
                    history_interval,
                    history_nodes: _,
                    initial_velocities,
                    rigid_walls,
                    hourglass: _,
                    bulk_viscosity: _,
                    nonlinear_geometry: _,
                    stress_rate: _,
                    mass_scaling,
                } = e;
                f(Q::Time, end_time);
                for v in [output_interval, history_interval].into_iter().flatten() {
                    f(Q::Time, v);
                }
                for InitialVelocity { set: _, velocity } in initial_velocities {
                    each(velocity, Q::Velocity, f);
                }
                for RigidWall { set: _, point, normal: _, friction } in rigid_walls {
                    each(point, Q::Length, f);
                    friction.quantities(f);
                }
                if let Some(MassScaling { target_increment, set: _ }) = mass_scaling {
                    f(Q::Time, target_increment);
                }
            }
            Procedure::ImplicitDynamic(d) => {
                // The HHT-α parameter has no unit; Rayleigh's α is a rate (per time unit), β a time;
                // the structural loss factor is disallowed in the time domain.
                let crate::steps::ImplicitDynamic {
                    end_time,
                    increment,
                    hht_alpha: _,
                    damping,
                    output_interval,
                    history_interval,
                    history_nodes: _,
                    initial_velocities,
                } = d;
                f(Q::Time, end_time);
                f(Q::Time, increment);
                let crate::steps::Damping { alpha, beta, structural: _ } = damping;
                f(Q::StrainRate, alpha);
                f(Q::Time, beta);
                for v in [output_interval, history_interval].into_iter().flatten() {
                    f(Q::Time, v);
                }
                for InitialVelocity { set: _, velocity } in initial_velocities {
                    each(velocity, Q::Velocity, f);
                }
            }
            Procedure::FluidFv(x) => x.quantities(f),
            Procedure::Fluid {
                domain: _,
                end_time,
                steps: _,
                time_step,
                frames: _,
                magic: _,
                sigma: _,
                collision: _,
                turbulence: _,
                steady,
                walls: _,
                inlet_ramp,
                trace_bulk_one: _,
            } => {
                for v in [end_time, time_step, inlet_ramp].into_iter().flatten() {
                    f(Q::Time, v);
                }
                if let Some(Steady { monitors: _, tolerance: _, window, min_time, divergence: _, averaging }) = steady {
                    for v in [window, min_time].into_iter().flatten() {
                        f(Q::Time, v);
                    }
                    if let Some(a) = averaging {
                        f(Q::Time, &mut a.start);
                    }
                }
            }
            Procedure::HeatTransfer { transient } => {
                if let Some(Transient { end_time, increment, theta: _, initial_temperature }) = transient {
                    f(Q::Time, end_time);
                    f(Q::Time, increment);
                    f(Q::Temperature, initial_temperature);
                }
            }
            Procedure::NonlinearStatic(n) => {
                // Increments are fractions of the step, tolerances relative, the load path load
                // factors.
                let NonlinearStatic {
                    nonlinear_geometry: _,
                    initial_increment: _,
                    min_increment: _,
                    max_increment: _,
                    max_increments: _,
                    max_iterations: _,
                    tolerances: _,
                    line_search: _,
                    load_path: _,
                    load_paths: _,
                    imperfection,
                    arc_length,
                    continues_from: _,
                } = n;
                // The buckling mode, scaled to a largest component of one, times `scale`.
                if let Some(Imperfection { step: _, mode: _, scale }) = imperfection {
                    f(Q::Length, scale);
                }
                if let Some(ArcLength {
                    constraint: _,
                    max_load_factor: _,
                    displacement_limit: Some(DisplacementLimit { node: _, direction, displacement }),
                }) = arc_length
                {
                    f(if *direction >= 4 { Q::Angle } else { Q::Length }, displacement);
                }
            }
        }
    }
}

impl Quantities for Datum {
    fn quantities(&mut self, f: &mut dyn FnMut(Q, &mut f64)) {
        match self {
            Datum::Plane { point, normal: _ } | Datum::Axis { point, direction: _ } | Datum::Point { point } => each(point, Q::Length, f),
        }
    }
}

impl Quantities for Seed {
    fn quantities(&mut self, f: &mut dyn FnMut(Q, &mut f64)) {
        let Seed { on: _, divisions, bias: _, constraint: _ } = self;
        match divisions {
            Divisions::Count(_) => {}
            Divisions::Size(h) => f(Q::Length, h),
        }
    }
}

impl Quantities for SizeControl {
    fn quantities(&mut self, f: &mut dyn FnMut(Q, &mut f64)) {
        let SizeControl { region, size } = self;
        f(Q::Length, size);
        match region {
            SizeRegion::Geometry(_) => {}
            SizeRegion::Box { min, max } => {
                each(min, Q::Length, f);
                each(max, Q::Length, f);
            }
            SizeRegion::Sphere { center, radius } => {
                each(center, Q::Length, f);
                f(Q::Length, radius);
            }
        }
    }
}

impl Quantities for Relaxation {
    fn quantities(&mut self, f: &mut dyn FnMut(Q, &mut f64)) {
        let Relaxation { bodies: _, cells, reapply: _ } = self;
        for RelaxationCell { kind: _, at, moved } in cells {
            for p in at.iter_mut().chain(moved.iter_mut()) {
                each(p, Q::Length, f);
            }
        }
    }
}

impl Quantities for MeshPlan {
    fn quantities(&mut self, f: &mut dyn FnMut(Q, &mut f64)) {
        let MeshPlan {
            body: _,
            size,
            tolerance,
            layers: _,
            mesher: _,
            direction: _,
            directions: _,
            features: _,
            cuts,
            rings,
            copies: _,
            unmapped: _,
            notes: _,
        } = self;
        f(Q::Length, size);
        if let Some(t) = tolerance {
            f(Q::Length, t);
        }
        for PlanCut { point, normal: _, role: _, feature: _, reason: _ } in cuts {
            each(point, Q::Length, f);
        }
        for PlanRing { feature: _, kind: _, center, axis: _, radius, frame, faces: _ } in rings {
            each(center, Q::Length, f);
            f(Q::Length, radius);
            f(Q::Length, frame);
        }
    }
}

impl Quantities for Amplitude {
    fn quantities(&mut self, f: &mut dyn FnMut(Q, &mut f64)) {
        // The values are factors: dimensionless.
        match self {
            Amplitude::Tabular { points } => {
                for p in points {
                    f(Q::Time, &mut p.time);
                }
            }
            Amplitude::SmoothStep { start_time, start_value: _, end_time, end_value: _ } => {
                f(Q::Time, start_time);
                f(Q::Time, end_time);
            }
            Amplitude::Periodic { frequency, start_time, a0: _, terms: _ } => {
                f(Q::AngularVelocity, frequency);
                f(Q::Time, start_time);
            }
        }
    }
}

impl Model {
    /// Every dimensional number of the model, mesh included, with its quantity.
    fn quantities(&mut self, f: &mut dyn FnMut(Q, &mut f64)) {
        // Destructured so that a new collection does not compile until it is listed here.
        let Model {
            nodes,
            elements: _,
            classification: _,
            fluid_regions,
            display_units: _,
            sets: _,
            materials,
            sections,
            reference_points,
            couplings: _,
            contacts,
            ties,
            bonds,
            masses,
            springs,
            connectors,
            boundary_conditions,
            loads,
            amplitudes,
            load_amplitudes: _,
            boundary_condition_amplitudes: _,
            initial_fields,
            fluid_domains,
            steps,
            datums,
            partitions: _,
            suppressed_datums: _,
            seeds,
            size_controls,
            size_growth: _,
            relaxations,
            mesh_plans,
            face_merges: _,
            stitches,
            face_splits: _,
            defeatures: _,
            instances,
        } = self;
        for n in nodes.values_mut() {
            each(&mut n.xyz, Q::Length, f);
        }
        materials.values_mut().for_each(|x| x.quantities(f));
        sections.values_mut().for_each(|x| x.quantities(f));
        for rp in reference_points.values_mut() {
            each(&mut rp.xyz, Q::Length, f);
        }
        contacts.values_mut().for_each(|c| c.friction.quantities(f));
        for t in ties.values_mut() {
            if let Some(p) = &mut t.position_tolerance {
                f(Q::Length, p);
            }
        }
        for b in bonds.values_mut() {
            if let Some(t) = &mut b.tolerance {
                f(Q::Length, t);
            }
        }
        masses.values_mut().for_each(|x| x.quantities(f));
        springs.values_mut().for_each(|x| x.quantities(f));
        connectors.values_mut().for_each(|x| x.quantities(f));
        boundary_conditions.values_mut().for_each(|x| x.quantities(f));
        loads.values_mut().for_each(|x| x.quantities(f));
        amplitudes.values_mut().for_each(|x| x.quantities(f));
        for field in initial_fields.values_mut() {
            match field {
                InitialField::Temperature { values, source: _ } => values.values_mut().for_each(|v| f(Q::Temperature, v)),
                InitialField::Stress { values, source: _ } => values.values_mut().for_each(|v| each(v, Q::Pressure, f)),
            }
        }
        fluid_domains.values_mut().for_each(|x| x.quantities(f));
        fluid_regions.values_mut().for_each(|x| x.quantities(f));
        steps.iter_mut().for_each(|x| x.quantities(f));
        datums.values_mut().for_each(|x| x.quantities(f));
        seeds.iter_mut().for_each(|x| x.quantities(f));
        size_controls.values_mut().for_each(|x| x.quantities(f));
        relaxations.values_mut().for_each(|x| x.quantities(f));
        mesh_plans.values_mut().for_each(|x| x.quantities(f));
        for s in stitches {
            f(Q::Length, &mut s.tolerance);
        }
        for inst in instances {
            f(Q::Length, &mut inst.transform[3]);
            f(Q::Length, &mut inst.transform[7]);
            f(Q::Length, &mut inst.transform[11]);
        }
    }

    /// The model with every dimensional number `v` of quantity `q` replaced by `convert(q, v)`:
    /// stored SI expressed in another system, or such a copy brought back to SI. Fails when a
    /// converted number is not finite.
    pub fn converted(&self, convert: &dyn Fn(Q, f64) -> Option<f64>) -> Result<Model> {
        let mut out = self.clone();
        let mut bad = None;
        out.quantities(&mut |q, v| match convert(q, *v).filter(|x| x.is_finite()) {
            Some(x) => *v = x,
            None => {
                bad.get_or_insert((q, *v));
            }
        });
        match bad {
            None => Ok(out),
            Some((q, v)) => Err(Error::Invalid(format!("the {} {v} cannot be expressed in that unit system", q.name().replace('_', " ")))),
        }
    }

    /// Bring `self`, a copy of `base` expressed in another system ([`Model::converted`] of `base`
    /// as `converted_base`) and then changed, back with `to_base`: what is unchanged since the
    /// conversion keeps `base`'s exact value (a round trip through a unit can move a value by an
    /// ulp), the rest is converted.
    pub fn from_converted(&self, converted_base: &Model, base: &Model, to_base: &dyn Fn(Q, f64) -> Option<f64>) -> Result<Model> {
        let mut out = self.converted(to_base)?;
        // Nodes, one by one.
        for (label, node) in &self.nodes {
            if converted_base.nodes.get(label) == Some(node)
                && let (Some(kept), Some(slot)) = (base.nodes.get(label), out.nodes.get_mut(label))
            {
                *slot = *kept;
            }
        }
        // Definitions, whole: one unchanged keeps its value.
        fn keep_map<T: Clone + PartialEq>(
            now: &BTreeMap<String, T>,
            was: &BTreeMap<String, T>,
            base: &BTreeMap<String, T>,
            out: &mut BTreeMap<String, T>,
        ) {
            for (name, item) in now {
                if was.get(name) == Some(item)
                    && let (Some(kept), Some(slot)) = (base.get(name), out.get_mut(name))
                {
                    *slot = kept.clone();
                }
            }
        }
        fn keep_list<T: Clone + PartialEq>(now: &[T], was: &[T], base: &[T], out: &mut [T]) {
            for (i, item) in now.iter().enumerate() {
                if was.get(i) == Some(item)
                    && let (Some(kept), Some(slot)) = (base.get(i), out.get_mut(i))
                {
                    *slot = kept.clone();
                }
            }
        }
        fn keep_by_id<T: Clone + PartialEq>(now: &[T], was: &[T], base: &[T], out: &mut [T], id_of: impl Fn(&T) -> &str) {
            let was_by_id: BTreeMap<&str, &T> = was.iter().map(|item| (id_of(item), item)).collect();
            let base_by_id: BTreeMap<&str, &T> = base.iter().map(|item| (id_of(item), item)).collect();
            for (item, slot) in now.iter().zip(out.iter_mut()) {
                let id = id_of(item);
                if was_by_id.get(id) == Some(&item)
                    && let Some(kept) = base_by_id.get(id)
                {
                    *slot = (*kept).clone();
                }
            }
        }
        let (c, b) = (converted_base, base);
        keep_map(&self.materials, &c.materials, &b.materials, &mut out.materials);
        keep_map(&self.sections, &c.sections, &b.sections, &mut out.sections);
        keep_map(&self.reference_points, &c.reference_points, &b.reference_points, &mut out.reference_points);
        keep_map(&self.contacts, &c.contacts, &b.contacts, &mut out.contacts);
        keep_map(&self.ties, &c.ties, &b.ties, &mut out.ties);
        keep_map(&self.bonds, &c.bonds, &b.bonds, &mut out.bonds);
        keep_map(&self.masses, &c.masses, &b.masses, &mut out.masses);
        keep_map(&self.springs, &c.springs, &b.springs, &mut out.springs);
        keep_map(&self.connectors, &c.connectors, &b.connectors, &mut out.connectors);
        keep_map(&self.boundary_conditions, &c.boundary_conditions, &b.boundary_conditions, &mut out.boundary_conditions);
        keep_map(&self.loads, &c.loads, &b.loads, &mut out.loads);
        keep_map(&self.amplitudes, &c.amplitudes, &b.amplitudes, &mut out.amplitudes);
        keep_map(&self.initial_fields, &c.initial_fields, &b.initial_fields, &mut out.initial_fields);
        keep_map(&self.fluid_domains, &c.fluid_domains, &b.fluid_domains, &mut out.fluid_domains);
        keep_map(&self.fluid_regions, &c.fluid_regions, &b.fluid_regions, &mut out.fluid_regions);
        keep_list(&self.steps, &c.steps, &b.steps, &mut out.steps);
        keep_map(&self.datums, &c.datums, &b.datums, &mut out.datums);
        keep_list(&self.seeds, &c.seeds, &b.seeds, &mut out.seeds);
        keep_map(&self.size_controls, &c.size_controls, &b.size_controls, &mut out.size_controls);
        keep_map(&self.relaxations, &c.relaxations, &b.relaxations, &mut out.relaxations);
        keep_map(&self.mesh_plans, &c.mesh_plans, &b.mesh_plans, &mut out.mesh_plans);
        keep_list(&self.stitches, &c.stitches, &b.stitches, &mut out.stitches);
        keep_by_id(&self.instances, &c.instances, &b.instances, &mut out.instances, |inst| inst.id.as_str());
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_keep_unchanged_values_exactly() {
        let mut m = Model::default();
        // 0.1 + 0.2 has 17 significant digits: through millimetres and back it may move by an ulp.
        for (label, x) in [(1, 0.1 + 0.2), (2, 3.97e-3), (3, 1.0 / 3.0)] {
            m.set_node(label, [x, -x, 0.0]).unwrap();
        }
        let to_mm = |q: Q, v: f64| (q == Q::Length).then_some(v * 1e3).or(Some(v));
        let to_m = |q: Q, v: f64| (q == Q::Length).then(|| v / 1e3).or(Some(v));
        let mm = m.converted(&to_mm).unwrap();
        assert!((mm.node(2).unwrap().xyz[0] - 3.97).abs() < 1e-14);
        let mut moved = mm.clone();
        moved.set_node(3, [5.0, 0.0, 0.0]).unwrap();
        let back = moved.from_converted(&mm, &m, &to_m).unwrap();
        assert_eq!(back.node(1), m.node(1));
        assert_eq!(back.node(2), m.node(2));
        assert_eq!(back.node(3).unwrap().xyz, [0.005, 0.0, 0.0]);
        assert!(m.converted(&|_, v| Some(v * f64::MAX * 4.0)).is_err());
    }

    #[test]
    fn round_trips_keep_unchanged_instances_by_id_across_reordering() {
        let make = |id: &str, tx: f64| PartInstance {
            id: id.into(),
            occurrence_path: vec![1],
            name: format!("Part:{id}"),
            path: format!("Part:{id}"),
            component: "Part".into(),
            parent: None,
            transform: [1.0, 0.0, 0.0, tx, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0],
            bodies: vec![format!("B_{id}")],
            visible: true,
            suppressed: false,
        };
        let mut m = Model::default();
        // Through millimetres and back each of these moves by an ulp, so only the by-id restore keeps them.
        let to_mm = |q: Q, v: f64| (q == Q::Length).then_some(v * 1e3).or(Some(v));
        let to_m = |q: Q, v: f64| (q == Q::Length).then(|| v / 1e3).or(Some(v));
        let (x1, x2) = (7.1e-4, 1.05e-3);
        assert_ne!(to_m(Q::Length, to_mm(Q::Length, x1).unwrap()).unwrap(), x1);
        assert_ne!(to_m(Q::Length, to_mm(Q::Length, x2).unwrap()).unwrap(), x2);
        let i1 = make("1", x1);
        let i2 = make("2", x2);
        m.set_instances(vec![i1.clone(), i2.clone()]).unwrap();
        let mm = m.converted(&to_mm).unwrap();

        let mut reordered = mm.clone();
        reordered.set_instances(vec![mm.instances()[1].clone(), mm.instances()[0].clone(), make("3", 5.0)]).unwrap();

        let back = reordered.from_converted(&mm, &m, &to_m).unwrap();
        assert_eq!(back.instances().len(), 3);
        assert_eq!(back.instances()[0], i2);
        assert_eq!(back.instances()[1], i1);
        assert_eq!(back.instances()[2].id, "3");
        assert_eq!(back.instances()[2].origin(), [0.005, 0.0, 0.0]);
    }

    #[test]
    fn a_region_converts_to_millimetres_and_back() {
        let mut m = Model::default();
        m.add_material("Air", Material { density: Some(1.2), fluid: Some(Fluid::Newtonian { viscosity: 1.8e-5 }), ..Material::default() }).unwrap();
        let inflow = RegionBoundary {
            faces: vec![GeometryRef::face("Box", "x_min").unwrap()],
            condition: RegionCondition::Inflow { velocity: [0.15, 0.0, 0.0], gust: None },
        };
        let region = FluidRegion {
            material: "Air".into(),
            bodies: vec![],
            boundaries: vec![inflow],
            periodic: vec![],
            depth: Depth::Auto,
            initial_velocity: [0.0; 3],
            acceleration: [0.0; 3],
            mach: None,
        };
        m.add_fluid_region("Wake", region).unwrap();
        let flow = FluidFv {
            domain: "Wake".into(),
            end_time: 2.0,
            time_step: None,
            frames: 10,
            frames_from: None,
            ramp: None,
            reference: None,
            probes: vec![[0.5, 0.0, 0.0]],
            vorticity_range: None,
        };
        m.add_step(Step::new("Flow", Procedure::FluidFv(flow)), None).unwrap();

        let to_mm = |q: Q, v: f64| Some(if matches!(q, Q::Length | Q::Velocity) { v * 1e3 } else { v });
        let to_m = |q: Q, v: f64| Some(if matches!(q, Q::Length | Q::Velocity) { v / 1e3 } else { v });
        let mm = m.converted(&to_mm).unwrap();
        let RegionCondition::Inflow { velocity, .. } = &mm.fluid_region("Wake").unwrap().boundaries[0].condition else { panic!("an inflow row") };
        assert!((velocity[0] - 150.0).abs() < 1e-9);
        let Procedure::FluidFv(converted) = &mm.step("Flow").unwrap().procedure else { panic!("a finite-volume step") };
        assert!((converted.probes[0][0] - 500.0).abs() < 1e-9);
        assert_eq!(converted.end_time, 2.0, "a time is not a length");
        assert_eq!(mm.from_converted(&mm, &m, &to_m).unwrap(), m);
    }

    /// A general beam profile's areas convert as areas and its second moments and torsion
    /// constant as fourth powers of a length.
    #[test]
    fn general_beam_profiles_convert_by_quantity() {
        let mut m = Model::default();
        m.set_node(1, [0.0; 3]).unwrap();
        m.set_node(2, [1.0, 0.0, 0.0]).unwrap();
        m.set_element(1, crate::ElementKind::Beam2, vec![1, 2]).unwrap();
        m.add_set("all", crate::Set { elements: vec![1], ..crate::Set::default() }).unwrap();
        let profile = BeamProfile::General { area: 1e-3, iy: 2e-6, iz: 3e-6, torsion: 4e-6, shear_y: 5e-4, shear_z: 6e-4 };
        let kind = SectionKind::Beam { profile, orientation: [0.0, 1.0, 0.0] };
        m.add_material(
            "Steel",
            crate::Material { elastic: Some(crate::Elastic::Isotropic { young: 2.1e11, poisson: 0.3 }), ..crate::Material::default() },
        )
        .unwrap();
        m.add_section(
            "b",
            Section { set: "all".into(), material: "Steel".into(), kind, formulation: crate::Formulation::default(), reference_point: None },
        )
        .unwrap();
        let mm = crate::units::DisplaySystem::new(crate::units::Preset::MmTonneS);
        let shown = m.converted(&|q, v| mm.express(q, v).ok()).unwrap();
        let SectionKind::Beam { profile, .. } = shown.section("b").unwrap().kind else { panic!("a beam section") };
        let BeamProfile::General { area, iy, iz, torsion, shear_y, shear_z } = profile else { panic!("{profile:?}") };
        let close = |a: f64, b: f64| (a / b - 1.0).abs() < 1e-12;
        assert!(close(area, 1e3) && close(shear_y, 5e2) && close(shear_z, 6e2), "{profile:?}");
        assert!(close(iy, 2e6) && close(iz, 3e6) && close(torsion, 4e6), "{profile:?}");
    }
}
