<!-- SPDX-License-Identifier: MIT -->
# The Simulate workspace: drop studies (mitcad#7011)

Bodies that fall on a hard floor or are knocked by a hard ball, a study of
`kind` `drop` on the tab `SIMULATE_DROP`, after Fatigue. The model's side is
*Simulation: drop* in `core/model-api/src/reference/simulation.md`
and *Drop studies* in `docs/architecture.md`. The owner decided the tab, the
panels and what is shown first on 26.12.2026, and the same day its name: the
app calls the study **Drop Test**, a new one DropTest1. The kind `drop`, the
command ids, the tab's key, the inputs and the log lines keep "drop", and a
study that is called Drop1 keeps its name.

- **The tab:** Study (New Study, **Drop Test**), Materials, Supports,
  Contacts, Mesh, Solve and Results. A drop study takes no loads, so there is
  no Loads group and the loads' commands are disabled
  (`SimulationNeed::Loaded`: "a drop test takes no loads: Drop Test sets the
  fall or the knock"). Supports are for a knock; for a fall they are disabled
  (`SimulationNeed::Held`).
- **Drop Test** (`simulate.drop`, `simulate/MainWindowSimulateDrop.cpp`): one panel
  for both kinds.
  - **Impact** (`impact`): Fall or Knock. **Given As** (`given`): Height
    (`height`) or Speed (`speed`, m/s or ft/s). With a height the note `hits`
    says "Hits at 4.43 m/s."
  - **Ball** (Knock): `mass`, `diameter` (empty: a steel ball of that mass, its
    diameter shown), **Hits** (`at`: a face, an edge or a corner) and **Flies**
    (`flies`: Square into the Surface, an axis, or Custom with `flies_x`,
    `flies_y`, `flies_z`).
  - **Floor**: **Floor under the Bodies** (`floor`, Knock; a fall always has
    one), **Way Down** (`by`): What Hits First (`first`, "Stands On" under a
    knock) or Direction (`down`, Custom with `down_x`, `down_y`, `down_z`),
    and **Friction** (empty: 0.3).
  - **Solving**: **Time (ms)** (empty: found by the solver), **Moments Kept**
    (empty: 40) and **Mass Scaling**, off by default; on, **Time Step (µs)**
    and, once solved, how much mass it added.
  - OK writes the study's whole `drop`. What the panel does not show (the
    bodies' own laws, a ball's exact point) stays, and so does the exact value
    of a number whose text was left alone, in another unit too: OK without a
    change leaves the results current.
  - Logs "Drop panel: DropTest1 fall", "Drop values of DropTest1: {…}" and "Drop study
    DropTest1 refused: …".
- **How long a solve takes** is told before it starts: **Check**, and Drop
  Test's OK, which checks, count it on a worker thread (`simulation_mesh_estimate`,
  `tellDropEstimate`): "DropTest1 is ready to solve. Solving takes about 12 min:
  1.3 ms of the impact in 30000 steps." While **Time** is empty it is "up to
  about 12 min, less when the impact is over sooner" (`automatic`,
  mitcad#8063). More memory than there is is said there too. Logs "Drop estimate of DropTest1: …".
- **Solve** counts it beside the meshing (`beginDropSolve`, "Drop solve of
  DropTest1: …"). The status line then says "Solving DropTest1: 45%, about 3 min
  left" ("up to about 3 min left" while **Time** is empty, and so beside the
  meshing), at first by the estimate, then by the time it has taken
  (`dropSolving`, `simulate::dropSolvingText`), with **Cancel** beside it
  ([stopping a solve](simulate-stop.md)). **Cancel Solve** works in every
  stage and keeps nothing of the solve. The end is said in words: "DropTest1
  solved. The highest stress is 41.3 MPa in Body1, after 0.42 ms. Body1 has
  yielded by 0.21 ms." (`simulate::dropVerdict`, "Drop solved: DropTest1: …").
- **The first picture:** Solve turns the results on and shows the highest stress
  of the whole time, each place's own, its largest place marked. New results
  start there again (`forgetDropDisplay`).
- **Drop Test Results** (`simulate.drop_results`): Quantity (`quantity`: the highest
  stress, the permanent deformation, and the stress, the displacement or the
  plastic strain at the moment of the player; the two of yielding only when a
  body can yield), Palette, a line with **Solve** when the design changed
  (`stale`), the verdict, the solver's warnings, the largest values with their
  moments (`numbers`), a column for each body (`bodies`), the added mass
  (`added`), the force on the floor, the ball and the supports (`forces`) and
  each body's deceleration in g (`decelerations`) over the time, and the
  section **Energies** (`energies`, `energy_table`), folded, its line saying
  how much is missing at most. The tables and charts are made in
  `simulate/DropResults.cpp`. A chart's curve has at most 400 points; of each
  stretch of time its lowest and highest value stay, so no spike is lost.
  Logs "Simulation results panel: DropTest1, solved" (`not solved`, `out of date`)
  and "Drop verdict of DropTest1: …".
- **The colors** have one range for a quantity, from 0 to its largest value of
  the whole time, so that a color means the same in every picture. "Drop
  picture of DropTest1: von_mises, Von Mises stress at 0.42 ms" is logged for a
  still picture.
- **The motion** (`simulate/DropPlayerDock.cpp`, the dock `dropPlayerDock` under
  the view): `dropPlayerStart`, `dropPlayerPlay` (Play or Pause),
  `dropPlayerEnd`, `dropPlayerSlider` and `dropPlayerTime` ("0.42 of 1.3 ms").
  The buttons are icons (`player-to-start`, `render-resume` or `render-pause`,
  `player-to-end`; mitcad#7256). Play's `text` is not drawn: it is its name for
  assistive technology and for the UI tests. The tooltips name the keys as the
  system writes them.
  It is there while a drop study's results are shown, and only then
  (`setSimulationShown` hides it for any other picture). Closed by hand it
  stays away until the results are shown anew. Play goes through the moments
  once in about four seconds. Left, Right, Home, End, Space and Escape work
  while it has the focus. A moment chosen while the whole time is shown turns
  Quantity to the stress at the moment. The pictures are kept once drawn, up to
  256 MB (`dropPicture`), so the second play asks the model for nothing. Logs
  "Drop player: DropTest1, 40 moments to 1.3 ms", "Drop player: hidden" (`closed`)
  and "Drop motion: playing" (`stopped`).
- **Browser:** the study's row's tooltip says "DropTest1: drop test of 1 body",
  with what keeps it from being solved. **Edit Study** (a double-click on the
  row) changes its name and bodies only, so what Drop Test, a script or an
  assistant gave stays.
- **Tests:**, on Linux `tools/ui-simulate-drop-test.sh`, with the shared steps
  `tools/ui-scripts/simulate-drop.mitcad-ui`; the unit test
  `dropResultsTests` for the words, the tables and the charts;
  `simulation_drop_6432_tests` for the answers and `cli.simulation_drop` for
  the numbers.
