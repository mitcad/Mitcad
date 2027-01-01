# mitcad-pump

What a centrifugal pump with one radial impeller does (mitcad#6075): the flow
it was made for, head, pressure rise, shaft power, efficiency, the suction head
it needs, and head, power and efficiency over the flow. A mean-line
calculation: no mesh, far below a second. It also reads the impeller's numbers
off its bodies. The same balance serves a fan's radial wheel in air
(mitcad#8138). No OCCT, no kernel, no model types; SI units (the reader: the
points' own unit).

```rust
let frame = SpinFrame::new([0.0; 3], [0.0, 0.0, 1.0])?;
let reading = read_impeller(&bodies, &frame, &Control::none())?;     // mm
let impeller = reading.impeller.scaled(1e-3);                         // m
let pump = Pump::of_impeller(impeller, omega, Liquid::water(20.0)?, ring, 0.25e-3, 0.05e-3);
let performance = solve(&pump, &Control::none())?;
```

## The calculation

| Step | Source | File |
|---|---|---|
| Velocities at the blades, blade blockage | Euler; Veres, NASA TM-106745 (1994), eq. 21 | `losses.rs`, `impeller.rs` |
| Slip | Wiesner, J. Eng. Power 89 (1967) 558–572 | `slip.rs` |
| Friction, diffusion, mixing, volute, nozzle | Zhang and Li, Physics of Fluids 35 (2023) 077104, eq. A4 to A26 | `losses.rs`, `friction.rs` |
| Incidence | the texts' shock loss along the circumference: 1/sin² β times that of Galvas, NASA TN D-7487 (1973), eq. B43, B44 | `losses.rs` |
| Leakage through the wear rings | Zhang and Li, eq. A28 to A35 | `leakage.rs` |
| Disk friction | Zhang and Li, eq. A36 to A42, the largest of their formulas: more than their choice (A38) on very smooth faces in water | `disk.rs` |
| Design flow: the liquid meets the blades 2° flatter than they stand (0° to 4° its range) | usual practice | `design_flow.rs` |
| A casing that suits the impeller: a throat at 0.8 of the speed behind it | Veres, figure 8 | `design_flow.rs` |
| In a given casing the best flow is the one at which the balance of the losses is the most efficient | the definition; see "A given throat" | `design_flow.rs` |
| Curves from 0.5 to 1.25 of the design flow | Veres, eq. 29, 35, 38, 39 | `curve.rs` |
| Suction head for the 3 % head drop, as a range; the larger of the values at the opening and where the blades begin | the textbooks' form (Gülich), λw 0.1 to 0.3 | `suction.rs` |
| Water by its temperature | Kell (1975); Kestin, Sokolov and Wakeham (1978) | `liquid.rs` |

Wiesner's paper was not opened: his formula is taken from two later papers that
print it.

Two notes on Zhang and Li's appendix. The hydraulic diameter is their A7; the
"simplified" A8 lacks a factor π. Where their friction and disk formulas step
between two regimes, the crate goes from one to the other over a narrow range,
so that no result jumps when an input changes a little. That range lies below
their step because one of pump A's oils sits right above it.

## What the measured pumps changed

The method was fixed and its results written down before the measurements of
the pumps D to I were opened. The head then came out within 15 % on five of
them and 18 % too high on one (G), so the method was kept. The efficiency
was 4 to 25 points too low on the good ones.

The cause: the diffusion loss (A9), 9 to 22 % of the blades' head. Taken as
head that the blades do not give, instead of head given and lost again, the
pump's head stays and the shaft's power falls. The pumps A, B, C and D (6
blades) were used to decide this; the efficiency of the others (D with other
blade counts, G, H, I) then improved from 13 points off (root mean square) to
5, and that of pump A in its seven oils from 2.0 to 1.2 points (mean). No
number was fitted, but this change was made with the measurements known: only
the first comparison was blind.

## Deviations

At the measured best flow, in a casing that suits the impeller (A in the first
row: its own):

| Pump | Outlet, blades, speed | Head | Efficiency | Best flow from the impeller alone |
|---|---|---|---|---|
| A, water | 213 mm, 5, 2950 rpm | 0 % | +4 points | −29 % (its throat given: +14 %) |
| A, seven oils, 29 to 255 mm²/s | | 0 to +2 % | −2 to +2 | |
| B | 200 mm, 7, 1500 rpm | +10 % | +2 | +17 % |
| C | 172 mm, 6, 2980 rpm | +21 % | +7 | +12 % |
| D | 163 mm, 3 to 7, 2000 rpm | −8 to −10 % | −7 to +1 | −26 to −53 % |
| E, no shroud | 130 mm, 6, 1500 rpm | −2 % | +26 | +25 % |
| F, throat a third of a suiting one | 160 mm, 6, 3000 rpm | +3 % | +9 | +118 % |
| G | 324 mm, 7, 1500 rpm | +14 % | +7 | −22 % |
| H | 140 mm, 6, 2900 rpm | +4 % | +2 | +29 % |
| I | 174 mm, 6, 2900 rpm | +3 % | −5 | −16 % |

At the best flow the calculation itself gives, which is what a user is shown
(the casing not given): head −3 to +21 % with a shroud and −11 % without one;
efficiency −13 (D, 7 blades) to +9 points, +26 for F and +30 for E without a
shroud; shaft power −32 (D, 7
blades) to +18 %, +27 % for F. Most of the power's error is the best flow's: at
the measured flow it is −17 to +10 %. The power still grows past the best flow
(pump G: 37.3 kW there, 42.4 kW measured at 398 m³/h).

- **The head is the strong side, the best flow the weak one:** from half to 1.3
  times the measured one with an ordinary casing.
- Without a shroud the gap between the blades and the casing is not counted: the
  efficiency comes out far too high.
- The curves' shape over the best point: head and efficiency within 7 % on B, H
  and I. On D, E and G the measured head rises less toward low flow than the
  computed one (up to 20 % less at half the flow).
- The table's roughness is 0.05 mm (D: 0.01), a smooth wall. New cast iron has
  0.2 to 0.6 mm: at 0.25 to 0.3 mm the efficiency falls by 7 to 18 % of itself
  and the shaft's power grows by 4 to 11 %.
- Suction head of C: measured 2.25, 2.70 and 3.50 m at 45, 59 and 92 m³/h; the
  ranges are 1.2 to 2.9, 1.5 to 3.2 and 2.5 to 4.4 m.

The sources of B to I stand at their numbers in `tests/pump/measured.rs`, with
what had to be assumed for each: only pump A is known completely.

## A given throat

The best flow used to move by the cube root of the throat's area, after
Bowerman and Acosta (Trans. ASME 79 (1957) 1057–1069): one impeller in three
volutes, throats of 1 : 1.81 : 2.89, best flows at 1 : 1.27 : 1.47. They varied
the volute's design flow only from 75 to 120 % of the impeller's. With a throat
a third of a suiting one that flow is far too large, and the volute's loss,
which grows with the square of the throat's speed, ate two thirds of pump F's
head. Now the best flow is where the balance of `losses.rs` is the most
efficient. The three pumps whose throat is known, solved with it:

| Pump | Throat over a suiting one | Best flow | Head | Efficiency | By the cube root |
|---|---|---|---|---|---|
| A | 1.62 | 36.5 m³/h (+11 %) | 48.7 m (−6 %) | 52.0 % (+4 points) | 27.2 m³/h, 54.1 m, 48.8 % |
| D, 6 blades | 2.23 | 27.3 m³/h (−7 %) | 13.4 m (−5 %) | 70.6 % (−5 points) | 20.6 m³/h, 14.8 m, 66.9 % |
| F | 0.32 | 10.4 m³/h (−9 %) | 32.9 m (−4 %) | 41.1 % (+4 points) | 17.1 m³/h, 11.7 m, 18.6 % |

Pump F's throat (177 mm², a circle of 15 mm) is not in its paper's table. Without a
throat the casing is one made for the impeller's own flow, 2° of incidence, and
the efficiency's top then lies 5 to 23 % above that flow, up to 2 points
higher.

## Limits

One radial impeller at steady speed; the liquid enters without turning; 3 to 12
plain blades; specific speeds 10 to 60 (rpm, m³/s, m); liquids up to 255 mm²/s
(checked on pump A). Not calculated: mixed-flow and axial wheels, inducers,
splitter blades (but in a fan's wheel), vaned diffusers, several stages, double suction, the backflow
at low flow, gas or solids in the liquid (air alone: a fan's wheel, below), thrust, running as a turbine, motor.

## A fan's wheel in air

`blower.rs` asks the balance of `losses.rs` for a wheel in air (mitcad#8138), in
its spiral or blowing free. The pump's curves around its design flow are not
used: a fan runs from a closed outlet to a free one. Nothing in the balance was
changed or fitted for it. The static pressure is the total one less the speed's
energy at the outlet; a free wheel loses the whole speed behind it.

Two measured fans (`tests/pump/blowers.rs`, read off figures). A shrouded wheel
of 306 mm, 9 blades, 30° to 41°, at 600 rpm (Pritz, Walter and Gabi, FAN 2018,
KITopen 1000124453), whose throat is not given and taken as one that suits it:

| Flow over π/4 D₂² u₂ | Total pressure over ρ/2 u₂², computed (measured) | Efficiency |
|---|---|---|
| 0.020 | 0.952 (1.08) | 0.535 (0.53) |
| 0.035 | 1.038 (1.08) | 0.684 (0.64) |
| 0.046 | 1.057 (1.05) | 0.757 (0.70) |
| 0.061 | 1.022 (0.96) | 0.810 (0.727) |
| 0.070 | 0.967 (0.88) | 0.814 (0.705) |
| 0.085 | 0.822 (0.70) | 0.763 (0.615) |
| 0.099 | 0.625 (0.50) | 0.635 (0.535) |
| 0.108 | 0.458 (0.35) | 0.498 (0.42) |
| 0.117 | 0.263 (0.19) | 0.308 (0.24) |

A wheel of 230 mm, 7 blades, 15° to 35°, at 1100 rpm in a spiral (War War Min Swe,
dissertation, Nagasaki University, 2017), the blades' width at the inlet read off
a drawing.

The computed numbers of both wheels are those that the tests print (the output of
`core.fan`). The tests hold the code to ranges around the measured values,
somewhat wider than these deviations:

| Flow over π D₂ b₂ u₂ | Static pressure over ρ/2 u₂², computed (measured) |
|---|---|
| 0.014 | 0.631 (1.02) |
| 0.121 | 0.755 (0.90) |
| 0.187 | 0.353 (0.55) |
| 0.237 | −0.162 (−0.05) |
| 0.260 | none: the losses take the whole head (−0.25) |

- The first's pressure is between 12 % too low and 10 % too high up to a flow of
  0.070, a little past its best one, and up to 38 % too high toward free
  delivery, where little is left of it: within 0.13 of ρ/2 u₂² everywhere. Its
  efficiency is up to 15 points too high.
- The second's is 16 % too low at 0.121 and 36 % at 0.187, within 0.20 of
  ρ/2 u₂². It ends at a flow of 0.225, measured near 0.233.
- Near a closed outlet the second comes out 38 % too low: the backflow into the
  wheel, which raises the pressure there, is not calculated.
- **Blades bent forward and wheels without a housing are compared with nothing:**
  no measured one with all its dimensions was found.
- Splitters count among the blades by the share of the others' span they have. A
  second inlet is not counted.

`spiral.rs` reads the housing: rays from the wheel's outlet meet a wall whose
distance grows round the axis and falls back at the tongue. From that come the
way the wheel has to turn, the smallest section, the width and the outlet.

## Reading an impeller

`ring_cut.rs` asks which arcs of a circle around the axis lie in the material,
over any number of closed bodies that may touch or overlap. `reader.rs` reads
from that the blade count, the channel's walls, the blades' ends, angles and
thickness, the suction opening, the ring's diameter and the direction of
rotation (the blades lean back from it, seen from the suction side). The
suction side is where the wall beside the channel ends first on the way to the
axis, also when the blades begin outside the opening. An end's angle comes from
the 40 % of the blade beside it, by a cubic: right also on a blade that goes from
24° to a radial end. Impellers built from known numbers come back to 1 % and 1°
(`tests/pump/reading.rs`).

## Tests

The ctest `core.pump`: closed solutions and laws that hold exactly
(`closed.rs`), the measured pumps (`measured.rs`), the reader (`reading.rs`),
each refusal (`refusals.rs`), and the wheels in air (`blowers.rs`, which
`core.fan` runs alone).
