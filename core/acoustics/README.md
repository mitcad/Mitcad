# mitcad-acoustics

The acoustics of a loudspeaker (mitcad#7998): the response of its box, the
air and the walls inside it, the sound around it and its crossover. Our own
calculations from papers and textbooks; no OCCT, no kernel, no model types.
Meshes come in as plain arrays with a group for each face, results are plain
numbers.

**The interface is fixed by the commit "Acoustics: the crate's public
interface" (mitcad#7998).** After it a signature changes only by adding.

Units are SI (m, kg, s, N, Pa, V, Ω, Hz). Amplitudes are phasors of a time
that runs as `e^{+jωt}`, rms; a peak is √2 of one.

## A. A driver's values and its files

```rust
use mitcad_acoustics::{Air, Driver, DriverValues, Quantity, complete, driver::TOLERANCE};

let air = Air::default();
let sheet = DriverValues::new()
    .with(Quantity::Fs, 37.0).with(Quantity::Qms, 4.2).with(Quantity::Qes, 0.41)
    .with(Quantity::Vas, 0.028).with(Quantity::Sd, 0.0137).with(Quantity::Re, 5.6);
let whole = complete(&sheet, &air, TOLERANCE)?;   // .values, .derived, .contradictions
let driver = Driver::from_values(&sheet, &air)?;  // the first missing value is named

let file = mitcad_acoustics::files::read_wdr(&text)?;      // .values, .model, ...
let level = mitcad_acoustics::files::read_frd(&text)?;     // Curve: dB and degrees
let impedance = mitcad_acoustics::files::read_zma(&text)?; // Curve: Ω and degrees
```

## B. The box at once

```rust
let mut model = BoxModel::new(air);
model.chambers.push(Chamber { volume: 0.012, losses: ChamberLosses::USUAL, filling: None });
model.drivers.push(MountedDriver { driver, front: Side::Outside, rear: Side::Chamber(0), reversed: false });
model.ports.push(Port {
    from: Side::Chamber(0), to: Side::Outside, area: 1.96e-3, length: 0.12,
    ends: [PortEnd::Free, PortEnd::Flanged], count: 1, quality: Some(USUAL_PORT_Q),
});
model.channels.push(Channel { wiring: Wiring::Driver(0), source_resistance: 0.0 });
let response = model.respond(&frequencies(20.0, 20_000.0, 24))?;
let levels = response.channels[0].levels(2.83);
let tuning = model.tunings()[0].frequency;
let length = model.port_length_for(0, 42.0)?;       // refused in words when there is none
let loudest = model.loudest(&response.channels[0]);
let boxes = alignments(&driver, &air, 0.0, 7.0);
```

A closed box has no port; a passive radiator is a `MountedRadiator`; a
band-pass has chambers on both sides of the driver; drivers share a source by
`Wiring::Series` and `Wiring::Parallel`, or have a channel each.

## C. The air and the walls

```rust
let modes = air_modes(&mesh, &air, 2_000.0, &Control::none())?;
let cavity = Cavity::new(input, &control)?;          // CavityInput
let (waves, meetings) = cavity.standing_waves();     // &AirModes, &[Meeting]
let tunings = cavity.open_modes();                   // .tuning, .through: the ports' true tunings are among them
let response = cavity.respond(&frequencies, &control)?;
let pressure = cavity.pressure(&response.channels[0], at);  // at the mesh's nodes
let speeds = cavity.wall_motion(&response.channels[0], at); // at the walls' nodes
```

`AirMesh` has the finite element solver's order of nodes and faces, and
`Walls` takes the modes that solver gives: frequency, modal mass, loss factor
and shape at the nodes of the walls' surface.

The air of two chambers with a port between them is one body, and
`AirMesh::chambers` names the chamber of each element. A resonance in which each
chamber has about one pressure is a tuning, named by the port that carries the
most of its energy, also when the port joins two chambers; the others are
standing waves. A port's resistance follows from its Q at the tuning that is
its own, by the port's part of that tuning's whole energy.

## D. Radiation

```rust
let problem = RadiationProblem { air, surfaces, sources, frequencies, floors: vec![],
                                 symmetry: Symmetry::Find, points };
let settings = RadiationSettings::default();
let ahead = radiation::estimate(&problem, &settings, &control)?;   // .seconds, by frequency
let results = solve_radiation(&problem, &settings, &control,
                              RadiationResults::default(), &mut |solved| store(solved))?;
// Stopped: results.complete is false. It goes on from what is solved:
let results = solve_radiation(&problem, &settings, &control, results, &mut |_| {})?;
let whole = radiation::together(&results.solved[0], &speeds);      // by point
let watts = radiation::power(&results.solved[0], &speeds);
let around = radiation::field(&problem, surface, frequency, &points, &control)?;
let bytes = radiation::write_results(&results);                    // read_results
```

Points and what is asked of them:

```rust
let around = Directions::new(centre, front, up, 1.0)?;
let points = around.horizontal(&Directions::circle(5.0));          // problem.points
let index = radiation::directivity_index(&air, on_axis, 1.0, watts);
let [left, right] = radiation::coverage(&angles, &levels);         // −6 dB
let walls = radiation::panel_shares(&results.solved[0], &speeds, &drivers, &panels, Some(0));
// The edges' effect alone, and with it a curve measured in a baffle (A4):
let flat = radiation::baffled(&air, &surface, &cone, frequency, at, &points);
let edges = radiation::box_effect(&results.solved[0].pressure[0], &flat);
let used = curve.pressures_above(3_000.0, &frequencies, &model)?;  // impedances_above
```

A source is solved for 1 m/s, so `speeds` are the cones' and mouths' speeds
of Box Response or of `CavityChannel`; a panel's modes have theirs already
(`Motion::Walls`), so its speed there is 1. `RadiationSettings::compute`
says what the products run on: `Auto` takes the GPU where it gains and goes
on with the CPU when it stops.

## E. The crossover

```rust
let stages = Row::LowPass { family: Family::LinkwitzRiley, order: 4, frequency: 2_500.0, load: 6.0 }
    .stages()?;
let result = crossover::sum(&SumInput { frequencies, ways, volts: 2.83 })?;
let fitted = crossover::fit(&problem)?;                            // FitProblem
let sold = crossover::round_parts(&problem, &fitted, Rounding::default())?;
```

## How it is calculated

- **Box Response:** one circuit of all chambers, ports, radiators and coils
  at each frequency (Small 1972 and 1973). A port's ends add 0.61 or 0.85 of
  its radius.
- **The air inside:** quadratic tetrahedra; standing waves by a block
  Lanczos method. The coupled system is solved in a basis of these waves,
  the still answers to every moving part, and corrections from the elements'
  own residuals over the whole range of frequencies. The corrections matter:
  in a trial calculation of a tube with wool at its end, plain standing waves
  gave the pressure up to four times wrong. Damping material is a fluid of
  its own by Miki's laws (1990).
- **The walls:** the modes the finite element solver gives, coupled both ways
  with the air, the drivers' frames and the motors. The air outside does not
  load them.
- **Radiation:** Burton and Miller's equation on flat triangles with one
  pressure each. Close elements are integrated (the still part in closed
  form), far ones count by their centroids, the same in every way of
  solving. Iterative solves use GMRES with the exact integrals inside
  clusters of 64 elements as the preconditioner.
- **The GPU** works out the products in single precision, a relative error
  of about 1e-5 where 0.05 dB allow 6e-3; everything that cancels is in double
  on the CPU. The shader has its own sine and cosine, because WGSL holds the
  built-in ones to 2⁻¹¹ only. Submissions are cut to about 0.1 s, far below
  the 2 s after which a driver stops a device, and the device holds 64 bytes
  for each element and mirror image.
- **Direct or iterative:** `Method::Auto` estimates both from speeds
  measured on this computer and takes the quicker one that fits in the memory
  (`Control::with_memory`).

## What it does not know

- Whether a cone moves as one piece: `Driver::rigid_until` is a rule of thumb
  (k a = 2), not a driver's own value.
- The walls' vibration has not been compared with measurements.
- Turbulence in a port, distortion, a warm voice coil and a room are left
  out. The usual losses (`ChamberLosses::USUAL`, `USUAL_PORT_Q`,
  `USUAL_AIR_LOSS`) are starting values, not measured ones.
- The file formats have no standard. The sensitivity in a `.wdr` file may be
  given for 1 W instead of 2.83 V; `complete` names it when it differs by more
  than 2 dB.

## Beside measurements

`cli.simulation_loudspeaker_long` compares the sound around four published
boxes and baffles with what was measured of them
(`tools/cli/loudspeaker_measured.py` has the sources and what was taken from
them):

| Case | Beside | Fails unless |
|---|---|---|
| Two birch boxes, a cuboid and a drop | the measured level's course from 149 to 1000 Hz, its height left free | 3 dB root mean square |
| A round and a rectangular baffle | the measured rise of about 10 dB from the bass to 1 kHz | 3 dB |
| The round baffle | the measured dip at 2 kHz | 4 dB under 1 kHz |

The differences found, from the test's output of 30 December 2026. For the
two boxes, over the twelfths of an octave from 149 to 1000 Hz:

| Box | Root mean square | Largest | Largest over thirds of an octave |
|---|---|---|---|
| Cuboid | 2.1 dB | 3.7 dB, at 281 Hz | 2.7 dB |
| Drop | 2.2 dB | 5.9 dB, at 281 Hz | 3.4 dB |

For the two baffles, the level over that of the same source in the open. It is
0.8 dB (round) and 0.6 dB (rectangular) at 63 Hz already:

| Baffle | At 1 kHz | Measured rise | At 2 kHz |
|---|---|---|---|
| Round | 8.8 dB | about 10 dB | 1.1 dB, which is 7.7 dB under 1 kHz |
| Rectangular | 8.4 dB | about 10 dB | not compared |

The test prints six frequencies to an octave; the values at 1 and 2 kHz are
between two of them, over the logarithm of the frequency, as the test takes
them. The round baffle's dip is lowest at 1810 Hz of those, with -0.6 dB.

A fifth set of measurements is not used: a two-way loudspeaker measured all
around in steps of 5° (<https://doi.org/10.5281/zenodo.21486919>, CC BY 4.0).
Its directions follow from its outer shape, and the measures published in words
do not give that: they are the height, the width, the depth and the two
drivers' diameters. The cabinet is curved on all sides and its tweeter sits in
a waveguide; neither the curves' radii, nor the waveguide's profile, nor the
drivers' places are among them. Its maker also publishes a line drawing of the
views, which was not looked at. A box with guessed curves would compare the
guess.

## Tests

`core.acoustics` runs `tests/acoustics` and the modules' own tests:

| Case | Against | Asserted within |
|---|---|---|
| Closed, vented, passive radiator, band-pass, two drivers | Small's formulas, the circuit by hand | 0.001 dB, 1e-9 of a frequency |
| Suggested boxes | Small's B4 values, their own response | 0.5 %, 0.05 dB |
| Air in a rigid 200 × 300 × 400 mm box | the exact waves | 0.3 % |
| Tube with an open end | k tan(kL) = 1/e | 0.2 % |
| Two chambers, a port between them and one outside | the circuit, half of each port's air at either end | 5 % of both tunings, 15 % of the port's speed |
| Tube with wool and with felt | the plane waves' transfer | 1 % of the cone's speed, 2 % of the pressure |
| Panel on a tube, supported panel on a box of air | closed forms | 0.2 %, 0.4 % |
| Pulsating sphere, piston in a sphere | formula, series, also at false resonances | 0.2 dB; 1 % of the axis in deep shadow |
| Matrix and products, CPU and GPU | each other | 0.05 dB |
| Filters, ladders, corrections | their formulas | 1e-9 |

`core.acoustics_gpu` runs the GPU's comparison (`gpu_backend::`) on the
machine's adapter; `MITCAD_FEA_REQUIRE_GPU` decides as for the other solvers.

Two cases take minutes (`tests/acoustics/long.rs`): a box to 5 kHz solved both
ways, and one to 20 kHz whose power is checked against the sound around it.
They are skipped unless `MITCAD_ACOUSTICS_LONG` is set when `core.acoustics`
runs.
