<!-- SPDX-License-Identifier: MIT -->
# Simulation results belong to the study, not to its name (mitcad#7414)

A deleted study's name is free again. What the session keeps for a study
used to go by its name, so a study made under the name showed the deleted
one's results. It goes by the study's identity now: a number that the study
gets when it is made or read from a file (`core/model/src/simulation/study_identity.rs`),
keeps through edits, a new name, Undo and Redo, and that no other study gets.
`simulation_studies` has it as `identity`; no file does.

- **In the model**: the results of every kind of study, a nonlinear one's
  load steps while it is solved, Generate Mesh's mesh, a parameter range and
  the time a solve took. A solve, a meshing or a range that ends late leaves
  what it made to the study it was started for.
- **A new study starts unsolved**, a copied one and one made again with the
  same setup too, although the results folder may hold results of the same
  inputs: its Results are off and its eye says that it has none. Solve takes
  those (`Simulation solved Static1: 1 load case(s), from the cache`). A study
  of an opened design reads its results from the folder as before.
- **In the window** (`simulate/MainWindowSimulateStudies.cpp`,
  `followSimulationStudies`, after each change of the design): what a study
  showed last, its report views and a drop's moment are put aside when its
  name is no longer its own, and are back with the study after Undo.
  Results in the view whose study is another one now leave it: `Simulation
  results of Static1 taken off: the study is another one` (`the study is
  gone` when there is none of the name).
- **Work that runs for a deleted study** goes on, as Undo may bring the study
  back, and is named `Static1 (deleted)` in the progress, in Solve's tooltip
  and in `Canceling Static1 (deleted)…`. A new Static1 has no Cancel Solve for
  it, shows nothing of it and is solved after it: one at a time, as always.
  Cancel beside the progress stops it. At its end the message is
  `Static1 was deleted meanwhile: Undo brings it back with its results.`
  Logged: `Simulation work of Static1: its study is deleted` (`there` after
  Undo), `Simulation solve Static1 ended after its study was deleted: solved`.
- **Unchanged**: an edited study shows its own out-of-date results, and so does
  one that has a new name.
- **Tests**: `core.model.analysis` (`study_made_again_7414_tests`: a static study
  made again, typed, copied, renamed, opened, with and without the results
  folder; `airflow_study_tests`: an external flow whose solve ends after its
  study was deleted; `simulation_range_tests`), and in the window
  `simulate-airflow` (the report's scenario), `simulate-result-eyes` (the eye,
  Results, the solve from the cache, Undo, the study beside it, in both
  layouts) and `simulate-stop` (deleted while it is solved, in both layouts),
  on Linux, Windows and macOS.
