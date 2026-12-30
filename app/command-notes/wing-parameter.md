# Wing Parameter (mitcad#7785)

Inspect › Wing Parameter (`inspect.wing_parameter`,
`commands/WingParameterCommand.cpp`), in Solid's Inspect group after Check
Geometry, keeps a value of a wing in a read-only parameter that later features'
formulas use. It adds a Measured Parameter with a `wing`
(`reference/construction-measure.md` "Measured Parameter"), as Make Parameter…
in Measure adds one with picks.

- **Wing**: the Wings and Wing Structures of the active component; at first the
  newest Wing Structure, else the newest Wing. Without one a hint says to
  make a wing first, and OK is off.
- **Value**: Span, Planform area, Aspect ratio and Mean aerodynamic chord; of a
  Wing Structure also Number of ribs, Total spar length, Structure volume,
  Structure mass and Center of gravity X, Y and Z. The line under it says what
  the value counts (which halves, the wingtips, its unit).
- **Name**: the first free name of the value's kind (`wingspan1`,
  `structure_mass1`), proposed anew with another Value until the user types one.
  Not shown while an existing one is edited: the parameter's name and value are
  shown read-only then, and it is renamed in Edit Parameters.
- **Editing**: Edit Feature on a Measured Parameter with a `wing` opens this
  panel, on one with picks the Measured Parameter panel (`canEdit` of both).
- A feature before it that would use the parameter, the wing itself among them,
  is refused by the model in words.
- Its label under a toolbar icon is "Parameter", a word of its name: the whole
  name is wider than the room, and "Wing" is Wing's on the Solid tab
  (Parameters is on the Manage tab). Help opens the user guide's "Wing
  Structure".
- **Logged** by its description: "Wing parameter wingspan1: wingspan of Wing1".
- **Tests**: `cli.wing_aircraft_link` and `measured_wing_7785_tests.rs` (the
  values and the refusals, in the model); `app/tests/wing_parameter.cpp` (the
  panel without a wing).
