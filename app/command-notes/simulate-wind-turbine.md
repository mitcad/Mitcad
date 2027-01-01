<!-- SPDX-License-Identifier: MIT -->
# The Simulate workspace: wind turbine studies (mitcad#8139)

The **Wind Turbine** tab (`SIMULATE_WIND_TURBINE`) after Propeller. A study of
the kind `wind_turbine` is a flow study: its kind is registered by
`MainWindow::registerSimulateWindTurbineCommands` (`addFlowStudyKind`), so Solve,
the study's eye, Keep Result, Compare Results, Design Parameters and Parameter
Range are the shared ones. For the user: the guide's section [Wind turbine
studies](../../docs/user-guide/simulation.md#wind-turbine-studies-power-from-the-wind).
The model: `reference/simulation.md`, "Simulation: wind turbine performance".

| Command | Panel | Model |
|---|---|---|
| `simulate.wind_turbine_point` | Wind Turbine Operating Point | `simulation_blade` with `wind_turbine`; OK `edit_simulation_study` |
| `simulate.wind_turbine_results` | Wind Turbine Results | `simulation_results`, `simulation_field` |

- **The rows are a propeller study's** (`app/simulate/RotorPanels.hpp`, used by
  both): Wind Speed and Rotation Speed, Air, Blades as read with the Sections,
  Set right. **Wind from the Other Side** is the one row of its own, after Turns
  the Other Way.
- **Read as set, before OK**: a change under Set right asks `simulation_blade`
  with the panel's own `wind_turbine`, so the blades, the direction of rotation
  and what is said about the camber are those the study gets with OK. A typed
  Blade Start is asked for when its field is left. A propeller study's panel
  shows them after OK, as it did.
- **The view**, in both panels: the wind's arrow, which ends before the rotor,
  and a piece of a circle outside the tips with an arrow at its end for the
  rotation (`simulate::addWind`), captioned with both speeds. Clockwise is as
  seen from behind the rotor, looking into the wind. In the Operating Point they
  come once both speeds are given.
- **Results** colors the blades by Power along the Blade or Angle of Attack. The
  curves: the power coefficient and the thrust coefficient over the tip speed
  ratio; over the wind speed the shaft power at the given rotation speed, the
  shaft power at each wind's best speed, and that speed.
- **Log**: "Wind turbine blades of WindTurbine1: 3 blades, clockwise, 32
  sections, wind to 0 0 -1"; "Wind turbine operating point of <study>: {…}";
  "Wind turbine solved: <study> power 70.1 W, torque 0.744 N·m, thrust 18.2 N";
  "Simulation scene: <study> 2 arrows [Wind 8.00 m/s; 900 rpm], 1 lines, 0
  marks".
- **Tests**: `tools/ui-simulate-wind-turbine-test.sh` (Linux, Floating and
  Docked) on `tools/ui-scripts/simulate-wind-turbine.json`; `flow_study` in
  app.unit; the numbers in `cli.simulation_wind_turbine` and `core.propeller`.
