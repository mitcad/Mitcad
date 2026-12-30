# Surfaces: a wing of the design as the aircraft's wing (mitcad#7785)

A surface of an Aircraft study is read off its bodies, or takes its shape from
a **Wing** or a **Wing Structure** of the design. The model's side is
`reference/simulation.md` "Linked wings";
the panels are the ones of `app/COMMANDS.md` "The Simulate workspace: Aircraft"
(`simulate/MainWindowSimulateAero.cpp`), the same in the Floating and the
Docked layout. What they share is in `simulate/AircraftLink.hpp`.

- **Surfaces** (`simulate.aircraft_surfaces`): under the bodies of the Wing, the
  Tailplane and the Fin the choice **Linked Wing** (`wing_wing`,
  `tailplane_wing`, `fin_wing`): None, then every Wing and Wing Structure of the
  timeline in its order. It is shown when the design has one or the surface is
  linked; a wing that is gone since stays in the list as "A wing that is gone"
  until another is chosen. **Use Its Control Surfaces**
  (`<part>_wing_controls`, on) is shown for a Wing Structure. A linked surface
  needs no bodies picked; those picked count beside the wing's own, each once.
  Half Is Modeled counts for a wing with one half in the design.
- **What was read** has the heading "Read from the design" while a surface is
  linked, a line "Wing: the shape of Wing Structure1", and the approximations
  the model tells (a wingtip that leaves the wing's surface, a leading edge
  between two stations). A link changed and not yet accepted says "OK reads the
  wings linked and the bodies picked." Chord and Twist show "Read from the
  linked wing"; typed values stay the study's own.
- **Control Surfaces** (`simulate.aircraft_controls`): the linked wing's own are
  listed first, under "From the linked wing", and need nothing here. Turned on
  here, a control surface of the same kind takes the place of the wing's under
  the wing's name, value by value; an empty field keeps the wing's. **Flaps**
  (`flap`) are a kind of their own: both sides turn together and nothing but the
  user turns them. On a linked surface without one of that kind From, To and
  Hinge are typed.
- **Written** as the surface's `wing` (`{"feature", "occurrence",
  "controls"}`) with `edit_simulation_study`. A placement the study names
  (`occurrence`) stays while the feature does.
- **Test Flight, Results and Conditions** read the same aircraft: a change of
  the wing, its control surfaces, its parts or their materials makes the solved
  results out of date and the next flight is flown with the wing as it is.
- **Tests**: `aircraft_link` in app.unit; `cli.wing_aircraft_link` for the
  model.
