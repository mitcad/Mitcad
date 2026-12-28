# mitcad-aero

Aerodynamics of a model aircraft (mitcad#6073): lift, drag, pitching moment,
stall speed, balance and stability of a wing with tailplane, fin and fuselage.
No OCCT, no kernel, no model types, no threads. Metres, kilograms, seconds and
radians; x aft, y to the right, z up.

## The method

One vortex lattice over all surfaces, whose strips are each corrected to the
lift, drag and moment of their own airfoil section (`mitcad-airfoil`) at their
own Reynolds number.

- `horseshoe`: the velocity around a horseshoe vortex; also for the test
  flight's downwash and an airflow's wake.
- `surface`: stations along a span, control surfaces, strips. Between two
  stations the edges run straight, and the twist follows them. Strip edges at
  equal steps of θ in `(1 − cos θ)/2`, control points at the middle θ: with
  points in the middle of the strips the induced drag comes out 3 to 12 % too
  low.
- `lattice`: the matrix, factorised once. Its legs trail along the aircraft's
  axis, so speeds, angles, turning rates, twist and deflections are only other
  sums of the same solutions. Induced drag is taken far behind the aircraft.
  In a sideslip the vortices along the chords carry a force, and the wake goes
  to the side with the air (NACA Report 1269): so a wing's lift rolls it also
  without dihedral.
- `junction`: where a fin stands on a tailplane or a wing, both begin their
  strips anew and share one point, and the vortices of the two act on each
  other in full. A vortex that only passes another surface has a core of half
  its strip's width. A fin that ends farther from the tailplane's line than a
  tenth of the tailplane's chord counts as one that stands free.
- A swept strip's section works in the air across its quarter-chord line: its
  lift and its own moment are `cos²` of the sweep times the section's. That
  air meets a chord shorter by `cos` and the same heights, so a section cut
  along the flight is made `1/cos` thicker and more bent first
  (`Surface::stretches`, at most as for 45°): the wing keeps its section's
  angle without lift, and its own moment goes with `cos`. A table the user
  gives is one of the section across the sweep.
- `coupling`: one unknown turn for each strip (Mukherjee and Gopalarathnam,
  2006), found by Newton's method, with a smoothing term past stall.
- `fuselage`: friction drag, the drag of a cut-off tail's base (Hoerner), the
  turning moment of a slender body, the drag of the flow across it.
- `aircraft`: forces of a state, trim, the highest lift, the stall speed.
- `results`: everything above as one result, with its limits and warnings in
  words, and what the test flight (mitcad#6077) takes: strips, controls, mass
  and `influence`, the velocity at each strip by a unit vortex on each strip.
- `live`: a solved aircraft at any angle, sideslip, speed and deflection from
  the matrix its solve left (mitcad#6077), for numbers that follow a slider:
  about a million multiplications near the solved flight, at most about nine
  farther off, where it goes there in parts. Refused in words outside the
  range the curves by angle cover, 15° of sideslip, 25° of deflection, a
  Reynolds number of 20,000 and 0.3 times the speed of sound.
- `advice`: which added mass to move, and how far, for a wanted stability
  margin (mitcad#6077): the neutral point stays, so a mass `m` of the whole `M`
  moves `M / m` times as far as the center of gravity must.
- `reader`: the surfaces read off the bodies' triangles. The direction of
  flight from the tail behind the wing, else from the wing's sharp edge; up
  from the fin, else from the wing's bent side. A span is cut at places
  closer toward the tip, halved where a chord, an edge or a twist does not
  run straight, and cut again across its own lean. Only the outer outline of
  a cut counts, so ribs, spars and hollow skins vanish; a wing and its
  aileron as two bodies are joined, the gap is the hinge. Stations on
  straight lines between their neighbors are left out. Its tests hold lofted
  wings to it: chord and place within 0.5 % of the chord, twist within 0.1°.

One flat lattice lies along the chords; twist, camber and control surfaces turn
only the flow at its panels. So the wake never leaves the surface and panels
need no edge at a hinge.

## Against closed solutions and measurements

| Case | Reference | Computed |
|---|---|---|
| Elliptic wing, span efficiency | 1 | 0.9998 |
| Induced drag of the lifting line series' circulation, five wings | exact | −0.1 % |
| Lift slope against the lifting line, aspect ratio 100 | 6.082 | 6.057 |
| Swept wing, 45°, aspect ratio 5, the textbook's own panels (Bertin and Smith) | 3.443 | 3.444 |
| Fin on a tailplane of about three times its height, lift slope (own lattice, refined) | 2.98 | 2.98 |
| Roll by sideslip of a flat wing, aspect ratio 8, by its lift (NACA Report 1269; own lattice) | −0.044; −0.055 | −0.053 |
| The same with 5° of dihedral at a lift of 0.4 (own lattice) | −0.096 | −0.095 |
| NACA 4415 wing, aspect ratio 12, Reynolds number 250,000 (SERI/STR-217-2559): highest lift | 1.39 | 1.36 |
| The same, lift slope per degree | 0.081 | 0.074 |
| Aspect ratio 6: highest lift | 1.18 | 1.31 |

The SERI wings use the report's own section. In its measurements the highest
lift falls from 1.39 at an aspect ratio of 9 to 1.18 at 6; no lattice does that.

**Seven tapered wings of NACA TN 1270 (1947), sections by the trained model and
by the estimate** (neither fitted to them):

| Taper, aspect ratio, root thickness | Highest lift | Model | Estimate | Lift-to-drag | Model | Estimate |
|---|---|---|---|---|---|---|
| 2.5, 8, 16 % | 1.54 | 1.67 | 1.49 | 27.8 | 30.8 | 24.9 |
| 2.5, 10, 20 % | 1.43 | 1.63 | 1.59 | 31.6 | 33.7 | 25.6 |
| 2.5, 12, 24 % | 1.27 | 1.56 | 1.68 | 33.4 | 35.6 | 25.4 |
| 2.5, 8, 24 % | 1.37 | 1.60 | 1.67 | 26.1 | 30.1 | 22.8 |
| 3.5, 8, 14.7 % | 1.54 | 1.65 | 1.46 | 29.5 | 31.0 | 25.0 |
| 3.5, 10, 18.4 % | 1.45 | 1.64 | 1.57 | 31.1 | 34.0 | 26.4 |
| 3.5, 12, 22.1 % | 1.33 | 1.61 | 1.66 | 33.0 | 36.5 | 26.9 |

The report's own calculation with measured sections came within 0.08 and 7 %.
The model puts the highest lift 7 to 23 % too high, the most with thick roots,
and the lift-to-drag ratio 5 to 15 % too high. The estimate reaches the report
in highest lift for roots up to 18 % thick; thicker ones come out up to 0.41 too
high, and its lift-to-drag ratio is 10 to 24 % too low in all seven. A section's
own table (`mitcad_airfoil::table`) takes their place.

**Airfoils at model Reynolds numbers:** the comparison of both sources with
measurements is in [the airfoil crate's README](../airfoil/README.md): the
model's drag is about 10 % off (the estimate's 30 %), its highest lift about 0.1
too high, so that the real stall speed can be about 5 % higher than told with 4 to 6 %
camber, and 10 to 15 % with little or none.

**A glider's balance by the sources** (1.6 m, 0.6 kg, center of gravity at
75 mm, no fuselage, at 8 m/s):

| | Wing by the model, tail by the estimate (usual) | All by the model | All by the estimate |
|---|---|---|---|
| Lift-to-drag ratio | 15.9 | 16.4 | 14.0 |
| Stall speed, m/s | 5.01 | 5.01 | 5.26 |
| Elevator, degrees | 1.5 | 0.3 | 0.7 |
| Neutral point, mm | 99 | 80 | 112 |
| The same, center of gravity at 61 mm | 100 | 102 | 112 |

The small symmetric tail flies at Reynolds numbers of 30,000 to 90,000, where
the model's lift near 0° is its least sure part: its neutral point moves with
the speed (79 to 110 mm from 5.5 to 12.5 m/s) and with the elevator the balance
needs. So the study takes the estimate for tailplane and fin. It gives the
neutral point by both sources all the same (`Model::neutral_point_with`, on the
same matrix), and where they lie more than 3 % of the mean chord apart, the
advice on the masses is counted from the foremost one. That one moves too: after
the mass is moved, a new solve can put it farther back. (The row for 61 mm has
trailing edges 0.6 % of the chord thick, which move the point by 1 to 5 mm.)

No measurement of a whole small aircraft with its neutral point was found. Wing
and tail are held to the textbooks' two-surface formula within 5 % of the chord.

These numbers were computed with a separate calculation of the same equations;
`tests/aero/` holds the crate to them, but for the series' induced drag, the
wing of aspect ratio 6 and the seven wings by the model, which were compared
once.

## Limits

A swept wing's camber carries less near the middle than any rule of strips
gives, which turns the nose further down. A tailless wing of 2 m swept by 25°,
with 2 % camber and 6° of washout, balances at a lift coefficient of 0.14 here;
a lattice on its bent surface, worked out apart, gave 0.08 to 0.12. So a study
of a wing swept by more than 15° without a tailplane says that the real one
flies faster or needs its elevator turned up. No measured swept tailless
aircraft was compared.

A control surface's shares of lift are those of a sealed hinge. With an open gap
of 1 % of the chord 76 % of its lift was left on a NACA 0009 with a plain flap of
30 % of the chord (Sears, "Wind-Tunnel Investigation of Control-Surface
Characteristics I", NACA, 1941); a smaller gap loses less.

`results::LIMITS` goes with every result: rigid fixed-wing models in air below
Mach 0.3 up to the first stall. A warning below a Reynolds number of 60,000 of
the mean chord, no result below 20,000.
