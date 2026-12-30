<!-- SPDX-License-Identifier: MIT -->
# The Simulate workspace: the target Lightest (mitcad#6645)

The lightest shape (Topology Settings) and the lightest print (Optimize
Infill) that carry the loads with a wanted safety factor (the model:
[Simulation: the lightest shape and print](../../core/model-api/src/reference/simulation.md#simulation-the-lightest-shape-and-print);
the user guide's topology and Optimize Infill chapters). The code the two
share: `simulate/LightestInputs.*` (the choice, the two rows, their checks)
and `simulate/LightestResults.*` (the results in words, plain Qt Core,
`lightest_results` in app.unit).

- **Topology Settings**: **Target**'s third choice **Lightest**. **Volume
  (%)** and **Mass (kg)** are hidden; **Minimum Safety Factor** (2 at first,
  needed) and **Largest Displacement** (a length; empty: `not limited`) stand
  right under Target. The optional **Minimum Safety Factor** of the other
  targets is hidden, and **Check the Shape** is on and cannot be turned off.
- **Optimize Infill**: **Target** is the first row under **Optimize When
  Solving**: **Stiffest** (as before, also of an older study) or **Lightest**,
  with which the same two rows stand in the place of **Mean Infill (%)**.
- **Refused in the panel**: an empty factor or one that is not above 0, a
  displacement that is not above 0. The model refuses clashing settings.
- **Solve**: the status line says the round, the step, the mass so far and
  the safety factor: "Solving Topology1: round 2 of 5, iteration 34, 0.042 kg
  so far, safety factor 2.10", "… round 2 of 5, checking the shape as a body,
  …", "… round 3 of 5, checking for buckling, …", for a print first "… prints
  of one infill density, …", each a whole sentence to translate
  ([the status line of a solve](solve-status-line.md)). The message band then
  says whether it holds and gives the numbers of Results: a success only when
  it holds and was looked for to the end, a warning when it does not hold or a
  thin member can buckle, whose place is painted while the pointer is over the
  message.
- **Results**: a note with the mass and the share of the design space (or the
  mean infill), the lowest safety factor beside the wanted one (a print's
  material and layer adhesion each), the lowest in the kept regions, the
  displacement beside its limit and a shape's buckling multiplier per load
  case; under it how the search ended. A thin member that can buckle is a row
  of its own that paints the place while the pointer is over it. A print's
  infill note says besides how much less plastic it takes than the study's own
  print settings and than the lightest uniform infill that holds, and lists
  every wall loop count with its mass and whether it holds.
- **Optimization History** of a lightest shape lists each iteration's volume
  and highest stress ("12: volume 35.2 %, highest stress 118 MPa") and after
  each round what the check found ("Round 2 (chosen): 0.042 kg, lowest safety
  factor 2.04, holds"), one whole text for each case (mitcad#7225).
- **What the voxels change** (mitcad#6634) is told as with the other targets,
  after the lines above, in the message band and in Optimization History, and
  makes both a warning: voxels that hold more than 2 % more or less than the
  bodies, the flat wall whose thickness they round the most, holes and gaps
  they fill and an overhang held at another angle than asked
  (`topologyVoxelLines` of `simulate/OptimizedShapeText.*`,
  `optimized_shape_text` in app.unit).
- **A design that had not settled** when its iterations ended is a warning
  with every target, in the message band and in Optimization History: more
  iterations may find a better one.
- **Logs**: "Simulation lightest rows: safety factor 2, displacement none"
  (the panel read back), "Simulation lightest <study> is at round 2 check",
  "Simulation lightest of <study>: holds yes, end found, mass 0.042, safety
  2.04 of 2, displacement 0.11 of 0.5, buckling 14.2, rounds 3".
- **Tests**: `tools/ui-simulate-lightest-test.sh` (Linux), on
  `tools/ui-scripts/simulate-lightest.json`: `simulate-lightest.mitcad-ui` in
  the Floating layout (the whole scenario, with pictures of both cards and both
  results in light and dark), then `simulate-lightest-docked.mitcad-ui` in the
  Docked one, whose Solve finds the first pass's results in the cache.
