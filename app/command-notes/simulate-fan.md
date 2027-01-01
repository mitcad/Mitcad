<!-- SPDX-License-Identifier: MIT -->
# The Simulate workspace: fan studies (mitcad#8138)

The **Fan** tab (`SIMULATE_FAN`) between Wind Turbine and Pump. A study of the
kind `fan` is a flow study: its kind is registered by
`MainWindow::registerSimulateFanCommands` (`addFlowStudyKind`), so Solve, the
study's eye, Keep Result, Compare Results, Design Parameters and Parameter Range
are the shared ones. For the user: the guide's section [Fan
studies](../../docs/user-guide/simulation.md#fan-studies-pressure-flow-and-thrust).
The model: `reference/simulation.md`, "Simulation: fan performance".

| Command | Panel | Model |
|---|---|---|
| `simulate.fan_point` | Fan Operating Point | `simulation_fan` with `fan`; OK `edit_simulation_study` |
| `simulate.fan_results` | Fan Results | `simulation_results` |

- **The rows** are those of the other studies of a rotor
  (`app/simulate/RotorPanels.hpp`): Rotation Speed, Air, Set right. In place of
  the blades and their sections stands **Fan as read**, a table: the type, the
  blades, the diameter and the gap; for an axial fan the blades' angle at the hub
  and at the tip, the outlet's free area and the vanes or struts; for a blower
  the blades' angles, the width at the outlet and the spiral's smallest section.
  **Gap** under Set right is empty while the housing's own counts, which it then
  shows as its hint.
- **Read as set, before OK**: a change under Set right asks `simulation_fan` with
  the panel's own `fan`. A typed gap is asked for when its field is left.
- **The view**, in both panels: an arrow where the air enters and a piece of a
  circle for the rotation (`simulate::addWind`), both just before the fan
  (`entry` of the answer), where the housing hides neither. In Fan Results the
  arrow has the best flow. The bodies are not colored.
- **Units** in an inch design: the air's flow in cfm and its pressure in inches
  of water (`flowUnit` for this kind), as fans are sold there; a pump's stay gpm
  and psi.
- **A cooling study** can take the fan study's curve (`study` of its fan). It has
  no tab yet, so this is for `mitcad-cli` and agents.
- **Log**: "Fan of Fan1: axial, 7 blades, clockwise"; "Fan operating point of
  <study>: {…}"; "Fan solved: <study> flow 60.1 m³/h, pressure 21.3 Pa, power
  1.05 W"; "Simulation scene: <study> 2 arrows [Air; 2000 rpm], 1 lines, 0
  marks".
- **Tests**: step 3 of `tools/ui-scripts/fan-generator.mitcad-ui`
  (`tools/ui-fan-generator-test.sh`, Floating and Docked); `flow_study` in
  app.unit; the numbers in `cli.fan_study_geometry` and `core.fan`.
