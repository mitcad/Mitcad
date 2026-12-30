<!-- SPDX-License-Identifier: MIT -->
# Piping: pipe lines from library components (mitcad#7161)

**Piping** (`build.piping`, Build tab, group Piping) and **Edit Piping**
(`build.piping_edit`) join pipes, elbows, tees, flanges and the like end by
end. Code: `commands/BuildPipingCommand.*`; the model's side is
[Piping](../../core/model-api/src/reference/build.md#piping) in the API
reference, the libraries' side
[docs/libraries.md](../../docs/libraries.md#piping-components).

**Piping Component** (`build.piping_component`, `files/MainWindowLibraries.cpp`)
is for what Piping's shapes do not have, a valve or a pump: Insert from
Library's window (`LibraryBrowser`, `piping`) with the filter **Only
components for pipes**, on at first, and then Place Component. A component on
this computer passes when `library_search` gives it `pipe_ends` (a `piping`
block, a `port` or a pipe thread in a mount frame); one of MitCad Cloud by
the words of its groups, tags and name. The window opens where it was left
itself, apart from Insert from Library, and lists the Pro and Enterprise
libraries at first. The line goes on from the component with Piping, whose
ends (`build_piping_ends`) have the pipe threads of any component.

## The panel asks, the model answers

The panel has no rules of its own. Every pick and every change of a choice or
a value runs the query `build_piping_choices`; the answer is kept in the
command's state (`piping_answer`) and is what the inputs offer
(`withChoices`, `withVisible`), what the preview draws (`insert`, as
`mount_preview` takes it) and what **Place** sends (`build_piping`,
`build_piping_edit`). `inspect` reads the kept answer only, so it can run on
the model's worker.

- **Order of narrowing:** Material, Joint, Shape, Other End, Size, Component,
  Supplier, Standard, the options, Connected End. A choice that is not
  possible after an earlier one goes to the nearest possible one; the panel
  shows it and logs it.
- **What goes to the picked end:** Joint and Shape offer only what goes there.
  Joint is then the end's own or one that the component goes on with: at a
  threaded end, Press offers the components with a thread and a press end. A
  shape that does not go there gives way to a pipe, else to the nearest one;
  `build_piping` itself is refused instead (`Chosen::unfit`).
- **A component by hand that does not fit the picked end** stays
  (mitcad#7645): `picked` is empty, `problem` says why, **Place** is off, and
  Component stays shown with it and those that fit. The material, the shape
  and the size follow the component until they are by hand themselves. A
  choice by hand that excludes the component (another shape) replaces it, and
  the one in its place is not by hand.
- **Connected End goes with its component:** another component starts from
  its own first end that fits, also after F.
- **By hand:** a choice that the user made goes with the query's `by_hand`
  and stays when an end is picked. The others follow the picked end. The
  component and its options (`options`, all of them together) follow the wall
  of the welded end that is picked (mitcad#7429); **Place** takes the two out
  of `by_hand`, so that the next one follows its own end and wall. In the
  same way an adapter's options follow the bore (DN) of the picked end: the
  28 mm pipe on a 1 in thread, both DN 25.
- **The options** are asked in the order that the answer gives them, the
  table's, without those that follow from the others.
- **No design of a library is read** for the choices: sizes, ends and
  materials are in the libraries' indexes. `Piping opened` logs the count of
  designs read since the start (`library_piping`'s `designs_read`).
- **Nothing is drawn as the panel opens** until something is picked or chosen
  by hand, and after a component was placed at the origin until then again.
- **The next panel** starts from the choice placed last while MitCad runs.
- **At the origin** the component goes with Enter when nothing is picked.

## Picks

- **Connect To** takes a pipe end, a round edge or hole, a flat face or a
  plane. The free ends (`build_piping_ends`) are dots in the view while the
  input is the active one (`withToggles`, `togglesWhileActive`). A click
  anywhere on a placed piping component is its free end nearest the click.
  At the end of a pipe drawn as a body a click on the bore, on either edge or
  on the ring is one on the pipe, where the libraries have a socket of its
  diameter; a hole that is threaded, or drilled for a thread with a wall left
  round it, is meant itself (`side_meant`).
  Shift+click places at once.
- **To Next**, the button after Length, picks To: the nearest of the ends that
  To shows and of the flat faces of the shown bodies that the axis goes in by
  (`runToNext`). A curved face there first, or nothing, is a hint in the
  message band, and the length stays as it was.
- **To** (a pipe on a target) shows the dots of the ends that the pipe
  reaches: on its axis and facing it, or as far aside as the answer's
  `allowed_angle` lets it stand in its joints (`reaches`). A click on another
  end is taken too, and the answer's `problem` says how far aside it is. A
  typed Length and To exclude each other; clearing To brings
  the typed length back.
- **After Place** the model's answer names the next end (`next`), and the
  panel picks it. Esc or Close ends the command.
- **F** over the view takes the next Connected End (`withViewKey`). With two
  ends the row is a Flip action that turns the component round, with more a
  drop-down.
- **A reducer's sizes** are offered both ways, whichever end is joined. An
  option chosen by hand that only the other way has turns the reducer; turned
  by hand it takes the sizes it has that way (its options are then no longer
  by hand).

## Values

- **Rotate** steps by the answer's `rotate.step` and `rotate.fine`
  (`InputDef::withSteps`, the ring's `ringStep` and `ringFine`): 45° and 5°,
  between flanges one bolt hole. An angle typed between two holes shows the
  nearest whole hole once it is entered.
- **The depth** is one input whose label follows `depth.kind`. Empty is the
  component's own, shown as the field's automatic value. One typed for a
  joint is dropped when the kind changes.
- **Length** has an arrow at the pipe's free end and the component's limits.
- **Allowed Angle** (`allowed_angle`, with To only) is empty for the joints'
  own limit, the field's automatic value. A pipe laid aslant has `aside` and
  `angles` in the answer's `length`, which the card tells under the name.
- **Modeled Threads** is Place Component's choice, for a component whose
  design has a cosmetic thread (the answer's `modeled_threads` is not null).
  It stays on along the line and is remembered; the preview draws the threads
  as thread data either way. An edit starts from what the component has.

## The card's rows

The card is made of the shared rows, in the order of the other cards: the
pick (**Connect To**), the component and its values, then **Position**
(Connected End, Rotate, the depth, Allowed Angle). Joint, Shape and Other End
are ordinary icon rows (`withChoiceIcons`; Other End's pictures are a socket
and a spigot, as it is asked for threads and press ends alike); `withChoices`
gives them only what the answer has as `possible`, so that one that cannot be
chosen now is hidden, not dimmed. With Preferences › Design › *Use drop-down
lists for command options* on (mitcad#7660), Joint and Shape are drop-down
lists of the same names, which leave out the same ones. A component's own
option *Material* is shown as **Grade**: the card has a Material already.

## When the group is shown

`cloud/PipingLibraries.*`, one for the application: a piping library for
subscribers is on this computer (`library_piping`) or MitCad Cloud lets the
account download one (`piping_libraries`). Else the command is withheld
(`CommandDef::withheld`, `CommandLayoutStore::setWithheld`): on no toolbar,
in no menu, in no list of commands, and nothing says so. It follows sign-in,
sign-out and every library got or removed; the last answers are kept in the
settings (`libraryBrowser/pipingHere`, `libraryBrowser/pipingOffered`, the
second for its account alone), so it is there at once at the next start and
offline. With `mitcad --experimental` it is always shown, also without a library
([docs/experimental.md](../../docs/experimental.md)). A library that has only versions for a newer MitCad does not count.
The JSON commands do not ask for it. Piping Component is shown and hidden with
Piping.

A component of a library that is not on this computer (`picked.offered`) is
not drawn; **Place** asks, gets the library (`community_library_fetch`) and
then places it. A refusal is shown in the service's words.

## The edit

A double-click on a placed piping component and **Edit Piping…** in its menu
open `build.piping_edit` with what `build_piping_part` answers. The edited
occurrence is hidden while the changed one is drawn. The target cannot be
changed there; the components at the other ends stay joined, and those whose
ends no longer fit are named in the message. So is a weld seam that can no
longer be made (mitcad#7511); the seams follow every other edit.

## The timeline's cell

What placing one component made is one cell of the strip and one row of the
History list, "Piping Press elbow": its joint, the component's own features,
its bound length, the welds with the component before it and the fasteners in
its holes. The model says what is in it (`build_piping_cells`; nothing is
stored). The app reads it as a mount's cell ([The mounts of one
operation](mount-operation-cell.md)): `pipingCell` in `browser/MountRows.*`
makes it an entry of `DocumentSnapshot::buildMounts` with `tool` `piping` and
the occurrence in place of the component, so that nothing that asks for a
mounted component finds it. A click on the cell, on its row or on a row of the
list on hover opens Edit Piping (`BrowserController::editPipingCell`, logged
`Edit the piping of Press elbow`); a component that is not in the active one
opens its joint instead. Delete runs `build_piping_remove`.

## Logs

| Line | When |
|---|---|
| `Piping libraries here: <ids> (<n> design(s) read)`, `Piping libraries offered: <n>`, `Piping: shown` (`hidden`) | what decides about the group |
| `Piping opened: <n> material(s), <n> end(s) in the design, <n> library design(s) read` | the panel opened |
| `Panel Piping options joint: Threaded \| Press` | the joints (shapes) that can be chosen now |
| `Piping: moved to the nearest possible: joint, …` | choices that were not possible |
| `Inspect Piping: <material>, <joint>, <shape>, size <size>: <component> of <library> by <end> on <component> <end>, rotate <degrees>, <depth kind> <mm>, length <mm> to an end, threads modeled` (`as data`) | the preview |
| `Piping: F steps Connected End to <end>`, `Piping: F reverses Connected End` | the key over the view |
| `Piping: turned round to <end>` | a component with two ends, by the button or the key |
| `Piping placed <name> (<occurrence>): …`, `Piping flange set: …`, `Piping weld seams: <n>`, `Piping warnings: …` | placed |
| `Piping: next end <component> <end>`, `Piping: no next end` | where the line goes on |
| `Piping edits <name>: …`, `Piping changed <name> (<occurrence>): …` | the edit |

## Tests

- `app.ui-build-piping` with
  `tools/ui-scripts/build-piping.mitcad-ui` and the test library of
  `tools/ui-scripts/piping`, which `tools/ui-piping-lib.sh` makes.
- `cli.piping`: a line in each joint with the real kernel.
- `app.unit`: `value_step`, `command_layout` (withheld
  commands).
- `tools/ui-build-piping-look.sh <dir>`: pictures of the panel's states in
  both layouts, on both themes and with large text.
