# Aircraft Load, and a static study over angles and sizes (mitcad#8144)

A strength study takes the air's loads from an Aircraft study, and a static
study lists parameters, keeps results and solves a range as the flow studies do.
The model's side is `reference/simulation.md` "Simulation: aircraft loads".

- **Aircraft Load** (`simulate.aircraft_load`,
  `simulate/MainWindowSimulateAircraftLoad.cpp`): after Propeller Load in the
  Loads group's menu on the same six tabs, unavailable where that one is and for
  the same reasons. Inputs: **Aircraft Study** (the last
  one at first), **Flight** (Solved Flight, Own Flight), **Speed** and **Angle of
  Attack** of an own flight, which start at the solved one, and the load case. It
  picks no faces.
- **The flight's numbers** (`flight_note`) are the first lines of
  `aeroFlightLines`, asked with `simulation_air_forces` (`aircraftForces`): the
  whole aircraft's lift, drag and load factor. While the aircraft study is not
  solved for the design as it is, the note says so and **Solve** solves it from
  the panel; OK works without it. A flight outside the method's range is refused
  in `build` with the aircraft study's own words.
- **The arrows** come from `simulation_glyphs` as every load's
  (`previewSimulationItem`): one for each strip, in the force's direction, longer
  where it is larger. There are none while the aircraft study is not solved.
- **Nothing is copied.** The load has the study's name and, for an own flight,
  `speed` and `angle`. A rename is followed by the model.
- **Static in the flow studies' commands**: `simulate.flow_parameters`,
  `simulate.flow_range`, `simulate.cancel_range`, `simulate.keep_result` and
  `simulate.compare_results` stand in the Static tab's Study, Solve and Results
  groups. They are rows of the groups' menus there, not buttons: the tab fits a
  window of 1024 px only so (`tools/ui-simulate-bar-test.sh`).
- **Parameter Range** offers the design's parameters and each Aircraft Load's
  "Aircraft1: Angle of Attack" and "Aircraft1: Speed"
  (`MainWindow::aircraftLoadParameters`; the names for the model are
  `Aircraft1.angle` and `Aircraft1.speed`). They are never added to the study's
  design parameters. At first the range goes 3° or a fifth of the speed to both
  sides of the load's flight.
- **Its chart**: a static study has no curves, so `FlowComparison::rangeChart`
  draws a chosen number over the first value, one line for each value of the
  second. Best By starts at the first load case's largest displacement, lowest.
- **Names**: the model's `<load case>.max_displacement`, `<load>.lift` and so on
  are said by `staticName` in `simulate/FlowStudy.cpp` ("Load Case 1: Largest
  displacement").
- **Tests**: app.unit `static_range` (table and chart) and `command_layout` (the
  Static tab's commands); part 7 of
  `tools/ui-scripts/simulate-aerodynamics.mitcad-ui`;
  `cli.simulation_aircraft_load` for the forces.
