<!-- SPDX-License-Identifier: MIT -->
# The Simulate workspace: stopping a solve (mitcad#6426)

A solve, a meshing (Generate Mesh) or a parameter range is stopped where
the user sees it (`simulate/MainWindowSimulateCancel.cpp`; the progress row
with Cancel of mitcad#1335 section 14):

- **Solve's button stands in for Cancel Solve** while the shown tab's study
  is solved or meshed, and for **Cancel Range** while its parameter range is
  solved (`CommandDef::standIn` and `standIns`, `Ribbon::applyStandIns`).
  It runs and shows that command, enabled as it is, in the same place, with
  its icon and tooltip and the word **Cancel** under the icon
  (`CommandDef::standInLabel`): the whole name would widen the button, and
  the Modal and Print Strength tabs would not fit at 1024 px. Its width is
  the same in every state, so nothing on the row moves. The command ids,
  Solve's menu rows and its search entry stay. Both cancels work while a
  panel is open (`CommandDef::duringCommands`): Parameter Range is itself
  open as its range starts. They also work while the model computes
  (`whileModelBusy`), as Cancel beside the progress does; the open flow
  panel then reads the design again once it can. The second click of a
  double-click on Solve, or a press within the system's double-click time
  of the change, is held back (`Ribbon::holdsStandInClick`); so is the
  second click of a double-click on Cancel when the work has stopped in
  between, which would start a new solve. Logged:
  `Ribbon button simulate.solve shows simulate.cancel: Cancel, 36 px`,
  `Ribbon button simulate.solve held back a click 120 ms after it showed
  simulate.cancel`.
- **One at a time.** On another study's tab Solve (and Generate Mesh) is
  disabled, its tooltip naming the work: `Static1 is being solved`, `… is
  being meshed`, `…'s parameter range is being solved`. A parameter range
  does not start while a solve or a meshing runs: it says so in the same
  words.
- **The Browser.** The study's row has Solve's icon as a badge on its own
  and the work first in its tooltip; its menu has Cancel Solve (or Cancel
  Range) in place of Solve (`DocumentHost::simulationCancelName`). Logged:
  `Browser study working: Static1 is being solved` (`none`).
- **Cancel beside the progress** (`showSimulationProgress`): the progress
  line is a message with a button, **Cancel**, in the Floating band and the
  Docked status line, so the work is stopped from any workspace. No new
  kind of message: the next progress line of the same work replaces it
  (`MessageLog::add`, `showFeatureStatus`), a hint does not. While another
  message with a button waits for its answer, that one stays with its own
  buttons, in the band and in the Docked status line, and the progress goes
  to the history; the work is then stopped by Solve's button or in the
  Browser.
- **Canceling.** A click says `Canceling Static1…` at once (a solve in its
  factorization: that it stops once that stage has ended), and Cancel
  Solve, Cancel Range and the progress's Cancel stay off until the worker
  has stopped. Logged: `Simulation work canceling: Canceling Static1…`.
- **What is kept**, said when it has stopped: an external flow, a topology
  optimization, a thermal study over time and an infill optimization keep
  what they have so far (their own end texts); any other study keeps
  nothing of the stopped solve, written to no cache: `Solving Static1 was
  canceled: nothing of this solve is kept, and its earlier results stay.`
  (`nothing of it is kept.` without earlier results). An external flow stopped
  before the flow has traveled its first five body lengths keeps nothing
  either.
- **A deleted study's work** goes on and is named `Static1 (deleted)`
  ([its note](simulation-study-identity.md), mitcad#7414).
- **Closing.** Closing the design (Open, New, Close) or MitCad while a
  simulation runs stops it and waits for its worker no longer than its
  stage takes to stop (at most 3 s; a stage that does not stop is left to
  end alone, logged `Simulation work … still running after 3000 ms`). Such
  a run is let go (`detachSimulationWork`): the next design can be solved at
  once, and the late end says and changes nothing there, logged `Simulation
  solve … ended after its design closed`.

Every stage of an external flow solve stops within 2 s of the cancel: the bodies'
triangles, made in the solve's own job (`AirflowSolveJob::run`, OCCT's
mesher interrupted through `Kernel::interruptible`), and in core/flow the
cells' filling, the device's start, the GPU and CPU steps at every Detail,
the boxes read while it runs and the final results.

The other studies stop within that time too, their meshing and the element
estimate included: a tetrahedralization that does not look at the cancel is
left to end on a thread of its own, its result dropped (`unless_cancelled`
in core/tetmesh). The bodies' triangles and names, a topology study's
obstacles, and the surfaces of the propeller, pump and aerodynamics studies
are read in the job from copies of the shapes with a kernel of its own
(`Document::job_reading`), so the design is free from the start and the
cancel stops OCCT's mesher; so are Generate Mesh's. The results' file is
made and written in blocks of 4 MB, the cancel looked at before each and
before the file takes its place (`ResultsFolder::write_until`): the earlier
results stay, with no part of the new file. The part a stopped study keeps
is written if that takes at most a second, else it is in the session only.
One stage runs to its end first: a direct solver's sparse factorization,
which the text says.

Tests: `ui-simulate-stop` (three platforms: the button before,
during and after, a double-click on Solve and on Cancel, `Canceling`, the
progress's Cancel from the Design workspace, the Browser menu, new solves
afterwards, Solve off on the Static tab, Cancel Solve on with a panel open, a
static study stopped as its meshing begins, and a solve left running as the
app ends), `ui-simulate-propeller-range` (with the Parameter Range panel
open: Cancel Range on Solve's button, then Cancel beside the progress),
app.unit's `simulationProgressCancelTests`
(also a waiting message's buttons while progress with Cancel comes),
core/flow's
`a_long_step_stops_inside_and_its_flow_is_not_kept` and
`a_cooling_cancelled_at_any_time_ends_within_two_seconds`, core/tetmesh's
`a_cancel_leaves_work_that_does_not_stop` and the model tests
`a_solve_cancelled_at_any_time_ends_within_two_seconds_unwritten`,
`a_cancel_stops_the_reading_of_the_bodies`,
`a_cancel_stops_the_reading_of_solid_bodies`,
`obstacles_are_read_in_the_job`, `a_stopped_write_keeps_the_earlier_results`
and `a_cancel_before_the_results_are_kept_leaves_the_earlier_ones`.
