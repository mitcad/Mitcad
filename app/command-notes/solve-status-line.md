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
- **A topology study's iteration**: `topologySolvingText`, "Solving Topology1:
  iteration 12, compliance 1230 N·mm, volume 35.2 %".
- **The time a study over time has reached**: `timeSolvingText`, "Solving
  Thermal1: 12.5 min of 30 min".
- **An infill's wall loops and iteration**: `infillSolvingText` in
  `simulate/InfillResults.cpp`, "Solving PrintStrength1: infill with 3 wall
  loops (2 of 3), iteration 12".
- **Load steps, contacts, bolts and radiation**: `loopSolvingText` in
  `simulate/NonlinearSteps.cpp`
  ([a solve in steps](../COMMANDS.md#the-progress-of-a-solve-in-steps-mitcad6789)).
- **An airflow**: `airflowSolvingText` in `simulate/AirflowResults.cpp`,
  "Solving Airflow1: the wind has traveled 12 body lengths, drag 0.42 N, at
  most 3 min left"; the drag and the time are left out until they are known,
  and a time under a second is "less than a second left".

Tests: `solving_text` in app.unit holds one line of each kind and that each is
one lookup in the catalogs; `meshing_text` the meshing's.
