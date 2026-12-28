# mitcad-airfoil

Airfoil sections for the flow studies (mitcad#6074, mitcad#6073): one crate,
so that the propeller, aircraft and flight studies read the same section data.
No OCCT, no kernel and no model types.

## What it does

- `cut`: a closed triangulation cut where a function of the place is zero (a
  plane through a wing, a cylinder about an axis through a blade), the cut's
  pieces joined into closed loops; `weld` makes the points along shared edges
  one, `refine` halves long edges.
- `outline`: a loop's trailing edge (the end farther from where the section is
  thickest, the middle of a blunt one) and leading edge (the point farthest
  from it), chord, upper and lower side by
  the place along the chord; thickness, camber line, and by thin airfoil theory
  the angle without lift and the moment. NACA four-digit sections.
- `polar`: lift, drag and moment coefficients over ±180° by Reynolds number.
  `Polar` is the one type every source of section data fills: the trained model,
  the estimate, a measured table (`Curve::from_points`).
- `trained`: a `Polar` from the outline by a trained model, the aerodynamics
  studies' usual source for a wing (mitcad#6077).
- `estimate`: a `Polar` from the outline by formulas: the usual source for a
  tailplane, a fin and a propeller.
- `table`: a `Polar` from a table the user gives, its rows as printed.
- `flap`, `section`: a section with a control surface behind a hinge
  (`Section`, read through `SectionData`): thin airfoil theory's effect of any
  flap's chord with the shares a measured plain flap reaches (NACA Report 661,
  Abbott and Greenberg, 1938), and what a rough surface adds to the drag.
  What it takes from the highest lift is not in it: 18 to 30 % on the seven
  wings of NACA TN 1270 (tables II and III, Reynolds number 4 million, coarse
  grain on the nose), at model sizes unknown. A study with a rough surface
  warns that the real stall speed can be 10 to 20 % higher.
  `Source` names one of the two sources; nothing changes from one to the other
  by itself.
- `kulfan`: an outline as 18 shape values and back, within 0.05 % of the chord.
  Where the nearest values would have the sides cross at the trailing edge, the
  nearest ones with a closed edge.
- `air`: density, viscosity and speed of sound by height (geopotential metres,
  as the standard atmosphere and altimeters count) and temperature.

## The trained model and its deviations

A small network (six layers of 128 values) maps the 18 shape values, the angle
and the Reynolds number to lift, drag and moment. Its numbers are others' work,
under MIT (`third_party/airfoil-model`, whose README names the source); the
evaluation is written here. It is asked for the section as it is and upside
down, and the mean counts. The surface is smooth and the air calm.

- Asked every half degree from −25 to 25° at 14 Reynolds numbers from 20,000 to
  8 million, some 3,000 times. Between them the lift is within 0.005 and the
  drag within 1 % of the model's own above 100,000.
- The stall is where the next 3° add less than 0.02 to the highest lift; past it
  the curves go on as every source's (Viterna and Corrigan).
- The slope of the attached flow, with which a control surface's effect is
  counted, is read within 4° of no lift at 4 million: at small Reynolds numbers
  the lift near 0 does not follow a line.
- Trusted from a Reynolds number of 60,000. At 30,000 and below a very thick or
  bent section can have no curve; then the next one is read, and
  `Polar::trusts` says no. No curve above 60,000 is an error in words.
- `confidence` says how well it knows an outline; below `SOUND` the studies say
  so.

Against 12 measured airfoils at Reynolds numbers from 40,000 to 500,000, mean
size of the error, the estimate beside it:

| | Trained model | Estimate |
|---|---|---|
| Lowest drag | 8 % | 30 % |
| Drag at a lift of 0.3, 0.6, 0.9 | 12, 13, 14 % | 28, 31, 46 % |
| Best lift-to-drag ratio | 13 % | 35 % |
| Highest lift | 0.11, too high | 0.16, too low |
| Angle without lift | 0.4° | 1.8° |
| Lift slope of symmetric sections about 0°, per radian | 1.3 | 0.7 |

**Its weak sides.** The highest lift comes out too high, by 0.19 at 100,000: a
stall speed told too low, the unsafe side. Against 25 points of NACA Report 586
(109,000 to 450,000) that speed is 7 % too low in the mean: about 5 % with 4 to
6 % camber, 10 to 15 % with little or none (`tests/airfoil/measured.rs`). And symmetric sections, as
in a tail, lift too much at small angles from 100,000 to 200,000 and too little
at 40,000: there the estimate was the nearer one in 40 of 50 runs, so a
tailplane and a fin take it.

## The estimate and its deviations

The angle without lift and the moment are thin airfoil theory's. Lift slope,
highest lift and lowest drag are formulas fitted by least squares to table I of
NACA Report 586 (Jacobs and Sherman, 1937): ten sections 9 to 18 % thick with
up to 6 % camber, 78 points at effective Reynolds numbers from 109,000 to 8.6
million. The rounding toward stall and the drag's growth with the lift follow
the NACA 0015 of NACA Technical Note 626 (Knight and Hefner, 1937), table V.
Nothing was fitted to a propeller or an aircraft.

| Against Report 586 | Scatter (root mean square) |
|---|---|
| Highest lift, below 2 million | 0.055 |
| Lowest drag, all points | 13 % |
| Lowest drag, below 300,000 | 18 to 21 % |

The report calls its own drag below 800,000 relatively inaccurate. Below
109,000 nothing was measured there; the estimate goes on with a laminar layer's
law (drag falls with the root of the Reynolds number), and `Polar::trusts` says
where its ground ends. Past stall: Viterna and Corrigan (1982).

A control surface against Report 661 (a fifth of the chord, −20 to 45°): the
angle without lift within 0.5°, the highest lift within 0.08, the moment within
0.03. Turned away from the lift by more than some 20° it takes no more than half
of the highest lift, as measured there up to 60°. That flap's gap was closed, at a Reynolds number of 8.4 million; an open
gap and a small Reynolds number make a real one weaker.

## Tests

`tests/airfoil/`, one binary (`core.airfoil`): thin airfoil theory's published
values, chord and angle of sections read back within 0.1°, every angle of
attack without a jump, NACA Reports 586 and 661, 20 stored answers of the
trained model within 1e-5 and what it does not know, the standard atmosphere's tables.
