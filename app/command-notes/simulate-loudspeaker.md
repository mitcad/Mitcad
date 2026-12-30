# The Simulate workspace: loudspeaker studies (mitcad#7998)

An unfinished feature: all of it shows only with `mitcad --experimental`
([docs/experimental.md](../../docs/experimental.md)).

The **Loudspeaker** tab (`SIMULATE_LOUDSPEAKER`) after External Flow. A study
of the kind `loudspeaker` runs on the parts the flow studies share: its kind is
registered by `MainWindow::registerSimulateLoudspeakerCommands`
(`addFlowStudyKind`), so Solve, Cancel Solve, the study's eye, Keep Result,
Compare Results, Design Parameters and Parameter Range are theirs. For the user:
the guide's section "Loudspeaker: how a box with drivers sounds"
([experimental/loudspeaker.md](../../docs/user-guide/experimental/loudspeaker.md)). For the commands and
queries: "Loudspeaker studies" in the API reference
([simulation.md](../../core/model-api/src/reference/simulation.md)).

| Command | Panel | Model |
|---|---|---|
| `simulate.loudspeaker_drivers` | Drivers | `loudspeaker_box`; close only |
| `simulate.driver_data` | Driver Data | `set_driver_data`, `set_driver_cone`, `remove_driver_data`, `driver_data`, `driver_file` |
| `simulate.loudspeaker_box` | Box | `edit_simulation_study`, preview by `loudspeaker_box` |
| `simulate.loudspeaker_settings` | Loudspeaker Settings | `edit_simulation_study` |
| `simulate.loudspeaker_crossover` | Crossover | `loudspeaker_crossover` with `ways`; OK `edit_simulation_study` |
| `simulate.loudspeaker_fit` | Fit to Target | `fit_loudspeaker`; close only |
| `simulate.loudspeaker_results` | Loudspeaker Results | `simulation_results`, `loudspeaker_picture`, `tune_loudspeaker` |
| `simulate.loudspeaker_save` | Save Response | `save_loudspeaker_response` |

The panels are in `app/simulate/MainWindowSimulateLoudspeaker.cpp` (Drivers, Box,
Settings), `MainWindowSimulateLoudspeakerDriver.cpp`,
`MainWindowSimulateLoudspeakerCrossover.cpp` (Crossover, Fit, Save) and
`MainWindowSimulateLoudspeakerResults.cpp`. What they say, draw and list is in
`LoudspeakerText.cpp`, without a window, tested by
`app/tests/loudspeaker_text.cpp`.

**A study without a mesh to look at.** Box Response is worked out when it is
asked for. So a study whose box is found counts as solved (`simulation_results`,
`solved`), and Results is on from New Study. Air and Walls and Radiation are
solved by Solve; a page that is not says what is missing and offers the way
there (the note `missing`: Solve, Loudspeaker Settings… or Box…).

## Driver Data

It is the component's, not the study's, so it opens from the tab, from
Drivers and from every component's menu (`BrowserController`, in Properties ▸;
`MainWindowContextMenu`), also when no study is there. Drivers and Results
close when another panel is asked for in them (`openLoudspeakerPanel`): one
panel is open at a time. The panel holds the block
of driver data as the model has it, and `blockOf` puts the fields' values over
it: a key this version does not know stays.

- The empty fields show what follows from the typed ones (`withAutoFromModel`,
  the `driver_data` query with `data`). It is asked once for each block.
- A file is read by `driver_file` and shown beside the fields; **Take It** puts
  it into the fields, and OK is still the one command.
- **Closed at the Back** (`closed_back`): the driver's rear does not meet the
  box's air, in Box Response and in Air and Walls. A passive radiator has no
  such input.

## The crossover

The rows of the panel are two lists, driver groups and filters; a filter's row
names its group. `waysOf` makes the study's `ways` of them, or says which input
is wrong. The chart asks `loudspeaker_crossover` with these ways, so nothing is
in the design before OK. The solved radiation has the sound of each way, so a
filter needs no new solve; drivers moved to other groups need one. A filter's row
names its group by the group's row: `withOnRowRemoved` keeps it with its group when
another one is taken out (`groupAfterRemoval`). A study
without groups opens with one for each driver, on Box Response: a radiation
solved without them does not fit them.

The window says **driver group** wherever the model and the API say `way`; one
without a name is "Driver Group 1", as its row is. The **Drivers** input takes a
body however deep it lies in the driver: `driverPlace` finds the study's driver it
is in, and Driver Data does the same by `driverComponentOf`.

An empty **Parts** field shows the worked-out values
(`withPlaceholderFromModel` of a list's child). A row keeps the filter its parts
were made for (`kept`), and `settleParts` takes parts away that are another
filter's. **Put Parts in Bill of Materials** waits for OK: the panel's ways and
the kept ones are compared as the model writes both.

**Fit to Target** is an action in the panel and one undo step (the target and
the fitted filters). The study's values leave out what is usual, the whole target
too (`StudyFit::is_default`): the panel's inputs have the model's defaults, and
`init` writes only what the study gives. **Put Parts in Bill of Materials** adds
purchased items; the study keeps their names (`listed_parts`), so that the next
time they are changed instead of added.

## The results

The page (`page`) decides the charts (`curve`) and pictures (`picture`) to
choose from; `settleResults` moves a choice that is not there any more. A
picture is asked for with its frequency, and the model answers phasors:
**Animate** turns them without asking again (`loudspeakerPicture`,
`startSimulationAnimation`). The colors of a played sound pressure keep one
range over the whole turn.

**Tune To** starts at the present tuning of the port chosen; `settlePort` chooses
the first one when the box gets its first port while the panel is open. The model
looks for the length on a copy of the design, since what else follows the
parameter counts too.

A change of the design, made in the panel or beside it (the parameter table, an
agent), comes in by `modelChanged`: `followLoudspeakerResults` looks at each
refresh whether the design's revision is the one the panel read last. The panel
asks for the box again and draws it, within half a second for a design that rebuilds at once (the
log line `Loudspeaker results follow the design: N ms`).

## The log

- `Loudspeaker results of S: closed box, 3 dB down at N Hz; air and walls
  solved; radiation N of M`: after a solve, after a change, and when the results
  open.
- `Loudspeaker solving of S: <part>` while it runs, `Loudspeaker solve of S
  stopped` or `finished` at its end, `Loudspeaker estimate of S: N frequencies`
  at Check.
- `Loudspeaker picture of S: <show> at N Hz`.
- `Loudspeaker tuned: P = V, N Hz`, `Loudspeaker fit of S: …`, `Loudspeaker parts
  of S listed: N`, `Loudspeaker crossover panel: S, N driver groups, N filters`.

Tests: the UI test `ui-simulate-loudspeaker` and its Docked twin,
`app/tests/loudspeaker_text.cpp`, and on the real kernel
`cli.simulation_loudspeaker`, `cli.simulation_loudspeaker_walls`,
`cli.simulation_loudspeaker_radiation`, `cli.simulation_loudspeaker_crossover`
and `cli.simulation_loudspeaker_long`.
