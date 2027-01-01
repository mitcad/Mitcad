# mitcad-flight: test flight of a model aircraft

A rigid aircraft with six degrees of freedom, flown by its controls, whose
air forces come from the strips of its wings and tail (mitcad#6077). No
OCCT, no kernel, no model types, no threads; metres, kilograms, seconds,
radians. Body axes: x forward, y right, z down, at the centre of mass.

| File | What |
|---|---|
| `body.rs` | state, mass and inertia, equations of motion, one Runge–Kutta step |
| `air.rs` | the trait `AirModel`: forces for a flow and the controls, with a memory that moves once a step |
| `strips.rs` | the strips' model: section data, induced velocity with a lag, smoothing past stall |
| `aero.rs` | the aerodynamics study's aircraft made one that flies |
| `linear.rs` | stability derivatives, the model with published motions; not for flying |
| `thrust.rs`, `wind.rs` | a propeller at its place; a steady wind by height |
| `aircraft.rs` | mass, air and propellers together |
| `trim.rs`, `modes.rs` | the steady flight and the neutral point; the motions about it |
| `session.rs`, `script.rs` | a flight with its clock and events; a flight by control inputs over time |

## The method

- **Step.** 1/480 s whatever the caller's frames are, so the same inputs give
  the same flight. It is halved while the fastest damping times the step is
  above 0.5 (a long, light wing in a dive).
- **A strip's force** comes from its own speed and angle in the plane across
  its span and its section's data. `ω × r` in that speed is the damping; no
  derivatives are typed in. A swept strip's section works in the air across the
  quarter-chord line; its own moment turns about the way across the aircraft's
  axis, and its drag goes along the air, as in the study.
- **Turning.** The air's angle then changes along a strip's chord: the section
  reads it at three quarters of the chord and has the moment `−π/8 c ω / V` of
  its own (Katz and Plotkin, chapter 5), most of the pitch damping of a wing
  without a tail.
- **Induced velocity.** Horseshoe vortices on all strips, their influence on
  each other as a matrix computed once. It follows its steady value with a
  lag: half a chord's way for a surface on itself, the way between them for
  one surface on another. A surface's own part is solved at the end of the
  step (one linear system per surface), as a plain step would swing up for
  narrow strips at a high speed. In a steady flight the strips rest on the
  lifting line's solution.
- **Past stall** a smoothing `μ d²Γ/dy²` on the stalled strips, with `μ` twice
  the least that lets every wave along the span die out (`strips.rs` derives
  it). Its length is a part of a chord, whatever the number of strips.
- **Trim** starts from a search over the angle of attack, which says in words
  why there is no balance, and ends with Newton's method. Hands off, angles at
  which a part is stalled or the strips do not come to rest are left out, and
  another center of gravity is advised only when the moments found show that it
  gives a stable balance.
- **Motions** are the roots of the linearised equations; the downwash's lag to
  the tail enters as the forces that go with the rates, the tail answering it
  with a finite wing's slope. The fast motion of a model aircraft is about as
  quick as that lag, so its period is a guide only. Each has its shape, the
  eigenvector as a way and a turning in the six body directions with their
  phases, for a moving picture: with the root `λ`, the turning is `ω / λ` and
  the way `(v + ω / λ × V) / λ`.
- **The stick's middle is the trimmed flight:** an input is added to the
  trimmed elevator.

## Where the aircraft comes from

- **The aerodynamics study** (`core/aero`, mitcad#6073): `from_aerodynamics`
  takes its model whole: strips, sections (`mitcad_airfoil::SectionData`, over
  ±180°), controls, fuselage, mass, centre of gravity and inertia. A strip's
  section sees the velocity `w − B Γ + Γ / (π c k)`, with `B` the inverse of the
  study's lattice response, so a flight in a steady flow rests on the study's own
  solution, tail and fin of a low aspect ratio included. The force is turned by
  half the wake's velocity far behind its own surface, whose induced drag so
  does not change with the sweep (Munk, NACA Report 121), and by the lifting
  line's downwash of the others. Along the aircraft the others' vortices lie
  spread over their chords: a fin's strip close to a tailplane meets the bounded
  velocity beside a surface, not that of a line. In a sideslip the vortices
  along the chords carry their force and the wake goes to the side as in the
  study, so the lift rolls the wing out of the wind. A full
  input turns a control surface by the study's largest deflection. An elevator
  turns one way all along, the one that raises the nose in the study's solution
  for a small turn: on a swept wing without a tail its inner strips lie ahead of
  the center of gravity and still go up.
  The first of its strips' edges and its fuselage's cuts that reaches the
  ground ends a flight.
- **The propeller study** (`core/propeller`, mitcad#6074): `PropellerCurves`
  reads its curves by the advance ratio at any rotation, and past their end
  the braking propeller's down to a standing one; an `Engine` puts it at its
  place, with the torque's reaction and the rotor's spin. With the throttle
  closed it stands still: at 9 m/s one of 254 mm brakes a glider by about
  0.2 N. A propeller that turns freely or folds is not told apart.

## Limits

Rigid fixed-wing models at low speed (below about 100 m/s). Quasi-steady
stall: stall and spin are indicative and spins are not validated. The
downwash keeps the aircraft's reference direction: good to about 15 to 20° of
angle of attack. The mass of the air moved with the wing is left out
(`AirModel::moved_air` gives it). No ground effect, take-off, landing roll,
propeller wash or gusts.

## Tests (`tests/flight`, ctest `core.flight`)

| Case | Held against |
|---|---|
| a tumbling brick | its energy and angular momentum stay |
| the slow pitching motion without drag | `T = π √2 V / g`: 4.5305 s at 10 m/s; 4.5324 s and 4.5492 s for swings from 10 % and 30 % more speed |
| a transport aircraft | Etkin and Reid (1996), sections 6.2 and 6.7: −0.003289 ± 0.06723i, −0.3719 ± 0.8875i; −0.0073, −0.5625, −0.0330 ± 0.9465i |
| the shapes of its motions | the same book's eigenvectors (speed 0.62 at 92.4° and angle of attack 0.036 at 82.8° of the slow one's pitch; 0.029 at 57.4° and 1.08 at 19.2° of the fast one's) |
| the simulated motion of it and of a four-seat aeroplane (Nelson 1998) | their roots, 2 % |
| elliptic and rectangular wings | the lifting line, 1 % |
| wings past stall, 20, 40 and 80 strips | no saw-tooth, steady loads, autorotation past stall only |
| a glider given as the aerodynamics study takes it | the study: angle 0.3°, elevator 1°, neutral point 2 % of the chord; lift of the settled strips 1 %, 2 % with a swept wing, their moment 2 % of the lift on a chord, their drag 10 % |
| a glider hands off, its fin on, just over, under and away from the tailplane | the study's own balance: 0.5°, 0.3 m/s |
| wings swept by −20° to 35° | the wake's induced drag, 2 %; a flying wing's glide of 14.6 by a lattice worked out apart, 2 % |
| the pitch damping of a straight and a swept wing without a tail | 0.0390 and 0.0825 N·m·s by a lattice worked out apart, 8 % and 11 % |
| an elevator on a swept wing without a tail, on 40, 60 and 100 % of the span | two lattices worked out apart: moment of a full input 0.085, 0.154, 0.314 in the study; in flight the study's, 2 % of the chord for the lift it changes |
| a glider, centre of gravity 5 % of the chord ahead of the neutral point | a small disturbance moves as the linear motion, 5 %, for 20 s |
| the same, 5 % behind it | a disturbance grows |
