# mitcad-propeller

Thrust, torque and shaft power of an open propeller in air, standing still and
in flight (mitcad#6074). No OCCT, no kernel and no model types: a blade comes in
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
- `reader`: axis, blade count, diameter, where the blades begin, which way the
  propeller turns and pulls, chord, twist and section along the radius, from
  cuts with cylinders about the axis. The leading edge is on the thicker side
  of the sections, asked at three radii; the thinner end leads where the rear
  edge is blunt, and a note says so. Held to edges of 3 to 7 % of the chord on
  sections 6 to 12 % thick.
- `loads`: each blade's load as strips for a strength analysis.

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
Standing still the narrowing of the stream is left out. No ducts, no two
propellers behind each other, no wind from the side, no descent into the own
wake, no water, no noise.

## Tests

`tests/propeller/`, one binary (`core.propeller`): a second
formulation (Drela's vortex form) within 3 %, rings of every shape, Technical
Note 626, blades built and read back, refusals. The measured
propellers are read from the folder `MITCAD_PROPELLER_DATA` names (its form in
`measured.rs`); without the variable that test says so and passes, and with it a
missing or empty file is a failure.
