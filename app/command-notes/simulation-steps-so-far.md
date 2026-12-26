<!-- SPDX-License-Identifier: MIT -->
# A study's mesh and load steps before it is solved (mitcad#6969)

A study's eye turned off could not be turned on again before the study had
results, and a nonlinear solve showed nothing until its last load step.

- **The eye of a study without results** (`simulationStudyEye`,
  `simulationMeshToShow` in `app/simulate/MainWindowSimulateEyes.cpp`) shows
  the study's mesh when one was made, as Show Mesh showed it last, else as
  Show Mesh opens; also while the study is solved. "%1 has no results yet:
  solve it first." is left for a study with nothing to show.
- **While a nonlinear study is solved** each kept load step can be looked at.
  The solve's timer reads `kept` and `kept_load` from its progress
  (`simulation.md`, "The progress of a nonlinear solve") and, while results
  are on and the study is the current one, draws the last kept step
  (`followSimulationSteps`, `showStepsSoFar`). It takes at most about a tenth
  of the time for that, however fast the steps come.
- **The queries** ask for the steps with `so_far` (`withStepsSoFar`,
  `simulation.md`, "Simulation studies: the load steps kept so far"), only
  for the nonlinear study being solved. Report and Export VTK do not ask.
- **The legend** ends with "load 30 % of the full load, still solving", the
  share the shown step carries (`ResultsMesh::soFar`).
- **Results** works from the first kept step on (`SimulationNeed::ToShow`). A
  note says how far the steps kept so far go. The **Load (%)** slider ends at
  the last one (`withSliderTo`) and goes on with it; a load chosen before it
  stays, and one typed past it shows the last kept step. Animate Steps shows
  the steps kept when it started.
- **What stays in the view**: an earlier step chosen in Results, a mesh shown
  by Show Mesh while there were steps, a running animation. A mesh from before
  the solve gives way to the first kept step.
- **The end**: the results replace the steps, in the view and in an open
  Results panel. A solve that is canceled or fails takes its steps off the
  view, and what the study had before comes back.
- **What the study's last display holds** (`m_simulationDisplays`): the marks
  `step_so_far` and `over_steps` (`app/simulate/NonlinearSteps.hpp`), dropped
  when the study is solved again.
- **Logged**: `Simulation load steps so far of Nonlinear1: 3 kept to 30 %`
  (each time the view has followed them), `Simulation results panel:
  Nonlinear1, being solved`, `Panel Results slider load to 30`.
- **Tests**: ui-simulate-steps-so-far (Linux, Floating) and
  `app.ui-windows-simulate-steps-so-far` on
  `tools/ui-scripts/simulate-steps-so-far.json`;
  ui-simulate-study-eye-reported on the reported design, when the private test
  files have it; `app.unit` (the legend); the queries in `core.model.analysis`
  (`simulation_live_steps_tests.rs`).
