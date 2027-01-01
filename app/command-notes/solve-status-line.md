<!-- SPDX-License-Identifier: MIT -->
# The status line of a solve (mitcad#6951)

Four times a second the status line says how far a running solve of the
Simulate workspace is (`solveSimulationInBackground`,
`app/simulate/MainWindowSimulate.cpp`). Each line is one whole sentence to
translate, "Solving %1: …": its places take the study, a body or a load case,
numbers, and values with their units ("12.5 min", "0.42 N"), never another
translated text, and a count beside its word takes Qt's plural forms (`%n`,
or `%Ln` with its digits grouped). A new line gets a sentence of its own in
the function that writes it:

- **Meshing**: `solveMeshingText` in `simulate/MeshingText.cpp`
  ([how far a meshing is](../COMMANDS.md#the-simulate-workspace-how-far-a-meshing-is)).
- **A stage with its percent**: `stageSolvingText` in
  `simulate/SolvingText.cpp`, "Solving Bracket: factorizing 40%"; the stages
  are checking, assembling, factorizing, solving, optimizing, counting the
  damage and computing the stresses.
- **A topology optimization's iteration**: `topologySolvingText`, "Solving Topology1:
  iteration 12, compliance 1230 N·mm, volume 35.2 %".
- **The time a study over time has reached**: `timeSolvingText`, "Solving
  Thermal1: 12.5 min of 30 min".
- **An infill's wall loops and iteration**: `infillSolvingText` in
  `simulate/InfillResults.cpp`, "Solving PrintStrength1: infill with 3 wall
  loops (2 of 3), iteration 12"; the lightest print's has the round, the mass
  and the safety factor too.
- **The search for the lightest shape**: `lightestSolvingText` in
  `simulate/LightestResults.cpp`, "Solving Topology1: round 2 of 5, iteration
  34, 0.042 kg so far, safety factor 2.10"; the mass and the factor are left
  out while they are not known.
- **Load steps, contacts, bolts and radiation**: `loopSolvingText` in
  `simulate/NonlinearSteps.cpp`
  ([a solve in steps](../COMMANDS.md#the-progress-of-a-solve-in-steps-mitcad6789)).
- **An external flow**: `airflowSolvingText` in `simulate/AirflowResults.cpp`,
  "Solving ExternalFlow1: the flow has traveled 12 body lengths, drag 0.42 N, at
  most 3 min left"; the drag and the time are left out until they are known,
  and a time under a second is "less than a second left".
- **A drop study's impact**: `dropSolvingText` in `simulate/DropResults.cpp`,
  "Solving DropTest1: 45%, about 3 min left", or "up to about 3 min left" when
  the solve may end before its planned time; the time is left out until it is
  known, and a time under a second is "less than a second left".

Tests: `meshing_text` in app.unit holds the meshing's lines and that each is
one lookup in the catalogs.
