# mitcad-propeller

Thrust, torque and shaft power of an open propeller in air, standing still and
in flight (mitcad#6074), what the same rotor gives as a wind turbine
(mitcad#8139), and what it does in a duct as a fan (mitcad#8138). No OCCT, no kernel and no model types: a blade comes in
as stations (radius, chord, twist, section data) or is read off the triangles of
a modelled propeller. The section data is `mitcad-airfoil`'s.

## The method

Blade element momentum theory with Prandtl's losses at tip and hub. Each of 50
rings has one unknown, the angle at which the air meets the blade, found by
bisection of an equation without a division, which holds standing still too
(`station.rs`). The rotation's delay of the stall is Snel, Houwink and
Bosschers' (1994), the air's compression Prandtl and Glauert's.

- `rotor`: thrust, torque, power, `CT`, `CP`, efficiency or figure of merit, and
  each ring's load along the blade.
- `sweep`: the curves over the flight speed, from standing to the end of the
  thrust: also the table a flight simulation takes (mitcad#6077). Past it the
  braking propeller, slower and slower down to one that stands in the wind, by
  `V² + (n D)²`, which stays finite there.
- `turbine`: the same rotor in the wind (mitcad#8139): the power, torque and
  thrust it takes from it, standing still too, its curves over the tip speed
  ratio and the wind speed, its best rotation speed, and the side the wind comes
  from: the one from which it gives more power with its leading edges ahead.
- `reader`: axis, blade count, diameter, where the blades begin, which way the
  propeller turns and pulls, chord, twist and section along the radius, from
  cuts with cylinders about the axis. The leading edge is on the thicker side
  of the sections, asked at three radii; the thinner end leads where the rear
  edge is blunt, and a note says so. Held to edges of 3 to 7 % of the chord on
  sections 6 to 12 % thick. A bent plate, as thick all along, tells it by its
  bend: it pulls to the side it is bent to, and its leading edge lies there. A
  flat one, and one read as a wind turbine's, which may be bent either way, tells
  it by its ends: the round one leads where the other is cut off square. Worked
  out apart on plates 1 to 15 % of the chord thick with up to 15 % camber, that
  held for all; thicker ones that are strongly bent may not be told so. With two
  ends alike nothing tells, and a note says so.
- `ducted`: a rotor in a duct at a given flow (mitcad#8138): the pressure it makes,
  with its tip gap, a tip ring and vanes behind it, its curve at a rotation
  speed, and the standing thrust of a ducted fan. Each ring's swirl comes from its
  own torque, and the pressure behind the rotor holds the swirl in balance along
  the radius.
- `reader/duct`: the duct round the tips, its outlet, how round its inlet is and its
  vanes, off the housing's triangles.
- `loads`: each blade's load as strips for a strength analysis.

### Strongly loaded rotors

Where a ring takes more than 0.4 of the air's speed, Glauert's empirical
relation in Buhl's form (NREL/TP-500-36834, 2005) stands in for the momentum
balance. It has the loss factor in it and joins the balance with its value and
its slope. Up to there the propeller's results are what they were, to the last
digit. Past it, only the braking propeller's change, which the flight simulation's
table has (`sweep`, `BrakePoint`). At most, worked out for blades of NACA 4412:

| Propeller of 254 mm | Braking thrust | Braking torque |
|---|---|---|
| 150 mm pitch, 2 blades 20 mm wide | 0 | 0 |
| 100 mm pitch, 3 blades 30 mm wide | +0.2 % | +0.4 % |
| 60 mm pitch, 4 blades 40 mm wide | +1.0 % | +1.9 % |

### What holds for a turbine

- Prandtl's losses in Glauert's form: as they are written.
- The delay of the stall (Snel's, measured on turbines): with the square of the
  blade's own speed by the air's, after Lindenburg, since a rotor that stands
  delays nothing; and on whichever side the blade's lift is.
- The section data past the stall: not as it is. It keeps the suction at the nose,
  and with it the 10 m rotor below had up to 3.2 times its measured power.
  In the wind that suction fades to nothing between the stall and 20°, as it does
  on the measured S809; the force square to the chord stays. A propeller keeps the
  data it was compared with.

## Against measurements

Standing still, two to five blades with their own section's measured data (NACA
Technical Note 626, 1937, pitch 6° to 12°, 16 rotors): thrust −4 to +9 %, torque
−11 to 0 %. At 2° to 4° the thrust comes out up to 26 % too high.

Whole propellers of 9 in, the sections' data estimated and not fitted to them
(Deters, Ananda and Selig, AIAA 2014-2151, and its data in the UIUC Propeller
Database, volume 2), at 5000 rpm; means of the deviations, in flight until the
thrust has fallen to 30 % of standing, and the range of the single points there:

| Propeller | Standing: thrust, power | In flight, mean: thrust, power | Single points: thrust; power |
|---|---|---|---|
| Narrow, 9 × 2.85 | −5, −4 % | −16, −6 % | −29 to −7; −10 to −3 % |
| Narrow, 9 × 4.76 | +2, +8 % | 0, +4 % | −3 to +3; 0 to +8 % |
| Narrow, 9 × 6.75 | −9, −15 % | −18, −16 % | −33 to −9; −27 to −8 % |
| Narrow, 9 × 8.95 | −12, −30 % | −11, −11 % | −22 to −6; −21 to −5 % |
| Wide, 9 × 6.75 | +4, +9 % | +3, +7 % | +2 to +4; +4 to +9 % |
| Wide, 3 blades | +3, +8 % | +4, +8 % | +2 to +8; +6 to +10 % |
| Wide, 4 blades | +3, +6 % | +2, +7 % | +1 to +3; +6 to +9 % |
| Wide at the root, 9 × 6.75 | +23, +20 % | +18, +23 % | +16 to +20; +19 to +28 % |
| The same, 3 blades | +27, +26 % | +25, +31 % | +21 to +33; +29 to +33 % |
| The same, 2 blades turned by −10° | +27, +14 % | +19, +6 % | |
| The same, turned by −5° | +25, +30 % | +19, +19 % | |
| The same, turned by +5° | +14, −7 % | +21, +27 % | |

Of the 87 single points of the first nine, thrust and power both lie within
20 % at 71 %, within 30 % at 93 % and within 35 % at all. The best efficiency
comes out 0.66, 0.62 and 0.66 for the narrow 9 × 6.75, the narrow 9 × 4.76 and
the wide 9 × 6.75, measured 0.69, 0.64 and 0.68. Why the ones wide at the
root come out high is not known; they are taken with the twist they were
designed with (with the one scanned from a blade, 2.4° more, +47 and +58 % in
flight).

A degree of twist changes the thrust in flight by 11 to 14 %, so the reader is
held to 0.1°.

### In the wind

Three rotors with their sections' data estimated from the outlines
(`tests/propeller/turbines.rs`, with the numbers and their sources; the measured
values are read from figures). Of the three, only the S809's data past the stall
has had a part in the method.

A turbine of 0.8 m, three blades, NACA 63-8xx, in water at the Reynolds numbers of
a small wind turbine (Bahaj, Batten and McCann, 2007):

| Tip speed ratio | Thrust | Power |
|---|---|---|
| 4.5 | −10 % | −18 % |
| 5.5 | −6 % | −13 % |
| 6.5 | −5 % | −11 % |
| 7.5 | −5 % | −9 % |
| 8.5 | −3 % | −11 % |

The NREL's Phase VI rotor, 10 m, two blades, S809, 72 rpm (NREL/TP-500-29955):

| Wind | Thrust | Power | Blades stalled |
|---|---|---|---|
| 7 m/s | −2 % | −9 % | 0 % |
| 10 m/s | +12 % | +33 % | 0 % |
| 13 m/s | +9 % | +63 % | 64 % |
| 15 m/s | +1 % | +65 % | 86 % |
| 20 m/s | −16 % | +19 % | 97 % |
| 25 m/s | −25 % | −9 % | 99 % |

At 10 m/s the estimate still has the flow on the blades, which has begun to come
off the real ones: the highest lift of so thick a section is estimated too high.

A propeller of 1.22 m that the wind drives, two blades, a nacelle behind it (NACA
Report 464, 1933, its blade from Report 350), at blade angles of 7° to 22° and
`nD/V` of 0.4 to 0.8: thrust −17 to −37 %, torque −31 to +48 %. It takes 1 to 4 %
of the wind's power, and nearly all of its blades are stalled.

So a turbine's power near its best speed comes out about a tenth to a sixth too
low, and where the blades stall far too high.

**The trained section model was tried and is not used here** (mitcad#6077).
Computed apart, mean deviation of thrust and power against the same
measurements:

| Propeller | Sections | Standing | In flight | Best efficiency (measured) |
|---|---|---|---|---|
| 9 x 6.75, narrow | estimate | −8, −15 % | −18, −16 % | 0.661 (0.689) |
| | trained model | 0, −18 % | −7, −11 % | 0.709 |
| 9 x 4.76, narrow | estimate | +2, +7 % | 0, +4 % | 0.622 (0.639) |
| | trained model | +9, +4 % | +14, +12 % | 0.677 |
| 9 x 6.75, wide | estimate | +4, +9 % | +4, +7 % | 0.661 (0.675) |
| | trained model | +18, +12 % | +20, +16 % | 0.718 |

Two of the three get worse, so the propeller keeps the estimate.

### In a duct

Fans whose reports give the blades (mitcad#8138; `tests/propeller/ducts.rs` has
the numbers, read off figures to about 1 to 2 %). The sections' data is
estimated from the outlines, as a study does. What the method took from
measurements is named below; everything else is as in its sources. The computed
numbers are those that the tests print (the output of `core.fan`), except in the
one row that says otherwise; the tests hold the code to ranges somewhat wider
than these deviations.

| Fan | Pressure or thrust | Power or torque | Efficiency, computed (measured) |
|---|---|---|---|
| Axial, 21 in, 24 blades, rotor alone, blade angles 15° to 35° (Bell, NACA Report 729, 1942), down to half of the highest pressure | −3 to +16 % | −2 to +11 % | |
| The same nearer to free delivery; not computed by the code but by a script with the same equations, and held by no test | up to +89 % | | |
| Axial, 380 mm, front rotor of a pair, alone (Nouri, Ravelet, Bakir, Sarraf and Rey, J. Fluids Eng. 134, 2012, arXiv 1208.6396) | +16 % | −2 % | static 0.55 (0.46) |
| Its rear rotor, alone, as its table prints it | −37 % | −30 % | |
| The same with 53° at the hub | +4 % | −1 % | 0.57 (0.54) |
| Ducted, 4 ft, 8 blades, standing (Mort, NASA TN D-3122, 1965), blade angle 11° | −30 % | −32 % | figure of merit 0.69 (0.79) |
| 15° | −19 % | −25 % | 0.74 (0.76) |
| 23° | −7 % | −11 % | 0.79 (0.78) |
| 27° | −2 % | −10 % | 0.80 (0.75) |
| 35° | −1 % | −13 % | 0.80 (0.70) |
| Ducted, 10 in, 2 blades (Martin and Tung, 2004): thrust over the open rotor's, gap 1, 2 and 4 % of the radius | −18, −19, −17 % | | |

- The rear rotor's table gives 73° at the hub, 20° more than its neighbors
  lead to; read as 53° the rotor comes out as measured. Both are kept.
- The 10-inch rotor's blade is not published: a chord of 0.2 of the radius, 6 %
  camber and the pitch that gives the open rotor's measured thrust are assumed.
  The chord of the paper's drawing, 0.155, cannot give that thrust. Its figure
  of merit over the open rotor's falls from 1.52 to 1.05 between gaps of 1 and
  4 %; computed, from 1.24 to 1.15. Most of what the duct adds to the thrust is
  missing: 12, 8 and 0 % computed, 37, 33 and 20 % measured.
- **Chosen on Bell's fan**, so its row is no test of them: the duct's walls
  block 5 % of the area; a row gives 0.8 of what its camber would alone; the
  walls' drag is half of Howell's.
- **Not fitted:** the most a row can turn the air is Lieblein's diffusion of
  0.6; the gap takes the lift over two gaps' depth, and its drag is Vavra's.
- The effect of the neighboring blades on each other's lift (a vortex lattice of
  the row) was tried and made every fan but one worse. It is left out.
- Vanes behind a rotor take out its swirl with their own losses. No measured fan
  with vanes behind and its blades published was found; Bell's stand ahead.
- A tip ring is held to laws only: it takes power and loses pressure over the
  gap outside it. A measured one with its blades published was not found.

## Limits

A propeller of 9 ft set at 17° at 75 % of the radius and stopped has a drag area
of 0.045 D² (NACA Report 464, 53.0 lb at 75 m.p.h.); with usual blade widths,
which the report does not give, the crate comes within 20 % of it. The same
one turning freely braked 33.7 lb.

A blade that runs with its rear edge ahead keeps the drag of its usual way: a
NACA 0012 has 0.025 at every Reynolds number then (SAND80-2114, table 2), so the
power is 7 % too low at 254 mm and 14 to 33 % at 1 m, and a note says so. Blades
swept back in their plane count as straight ones: a vortex lattice, worked out
apart, loses 2 to 2.5 % of the thrust with tips swept by 30°, 4 to 5 % at 45° and
8 to 10 % at 60°, and 3, 7 and 12 % of the torque.

An estimate for open propellers with the air along the axis: 1 to 30 rigid blades,
nothing in front or behind, blade tips below 0.7 times the speed of sound.
Standing still the narrowing of the stream is left out. In a duct the air comes in
evenly and without swirl. No two propellers behind each other, no wind from the side, no descent into the own
wake, no water, no noise.

## Tests

`tests/propeller/`, one binary (`core.propeller`): a second
formulation (Drela's vortex form) within 3 %, rings of every shape, Technical
Note 626, blades built and read back, refusals; in the wind Betz's limit, the
correction's beginning, both sides and three measured rotors; the ducted fans
(`core.fan` runs them alone). The measured
propellers are read from the folder `MITCAD_PROPELLER_DATA` names (its form in
`measured.rs`); without the variable that test says so and passes, and with it a
missing or empty file is a failure.
