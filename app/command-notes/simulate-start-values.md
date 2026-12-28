<!-- SPDX-License-Identifier: MIT -->
# Start values of the Simulate panels (mitcad#7325)

`simulate/SimulationUnits.*` (the texts, plain Qt Core),
`simulate/KeptInUnit.*` (the panels' hooks) and the panels'
`simulate/MainWindowSimulate*.cpp`. The units themselves:
[thermal units of an inch
design](../COMMANDS-2.md#the-simulate-workspace-thermal-units-of-an-inch-design-mitcad3332).

A Simulate field such as **Pressure (MPa)** is a plain number whose unit the
design gives: MPa in a metric design, psi in an inch design. Its start and
its made default are the same quantity in both.

## Built-in start values

`InputDef::withDefaultInUnit` with `simulate::startsIn` converts the metric
start and rounds it to three significant digits:

| Panel, field | Metric design | Inch design |
|---|---|---|
| Pressure | 1 MPa | 145 psi |
| Force and Remote Load, Force Z | -100 N | -22.5 lbf |
| Force along a direction | 100 N | 22.5 lbf |
| Moment | 1000 N·mm | 8.85 lbf·in |
| Elastic Support, Stiffness | 1000 N/mm | 5710 lbf/in |
| Elastic Support, Stiffness per area | 1000 N/mm³ | 3680000 lbf/in³ |
| Point Mass, Mass | 1 kg | 2.2 lb |
| Bolt Preload, Force | 10000 N | 2250 lbf |
| Shaking, Speed | 10 mm/s | 0.394 in/s |

Drop Test starts an inch design at usual values of its own, 15 ft/s and a
ball of 1 lb.

- **Pressure** starts at 0 as a **Liquid** and at its uniform start again as
  **Uniform**, while the field has the other one's start.
- **Stiffness** changes its unit with **Stiffness Of**. While the field has
  its start (the built-in or the made one), it starts in the new unit too
  (`simulate::followStart`); a number typed stays as typed.

## Made defaults and Repeat

`InputDef::withKept` with `simulate::keptIn` keeps a field in the model's
unit (N, MPa, °C, …), so Make Default and Repeat give the same quantity in
every design: 22 °C starts an inch design at 71.6 °F. An expression in
parameters is kept with the conversion (`load * 2` typed in lbf as `(load *
2) * 4.4482216152605`) and is itself again in the unit it was typed in. Every
Simulate field whose label names the design's unit has it; a field whose unit
is the same in every design (Hz, %, minutes, a topology's kg) needs none.

**Lowest** and **Highest** of the Results panels' fixed range are in the
legend's unit, which follows **Result** (`simulate::legendUnit`). Their made
default is kept in the model's unit of the shown quantity, and follows a
change of **Result** as Stiffness does (`simulate::followRange`).

A default made before mitcad#7325 was kept as typed, without its unit. It is
read as the metric quantity: one made in an inch design has to be made again.

## Tests

- `app.unit`: `simulation_units.cpp` (the starts, the kept texts both ways,
  a changed unit, the legend's units), `panel_defaults.cpp` (a length typed
  without a unit).
- `tools/ui-simulate-start-values-test.sh`: the panels opened in a metric and
  in an inch design; defaults made in each and read in the other.
