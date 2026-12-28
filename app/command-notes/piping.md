<!-- SPDX-License-Identifier: MIT -->
# Piping: pipe lines from library components (mitcad#7161)

**Piping** (`build.piping`, Build tab, group Piping) and **Edit Piping**
(`build.piping_edit`) join pipes, elbows, tees, flanges and the like end by
end. Code: `commands/BuildPipingCommand.*`; the model's side is
[Piping](../../core/model-api/src/reference/build.md#piping) in the API
reference, the libraries' side
[docs/libraries.md](../../docs/libraries.md#piping-components).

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
- **Connected End goes with its component:** another component starts from
  its own first end that fits, also after F.
- **By hand:** a choice that the user made goes with the query's `by_hand`
  and stays when an end is picked. The others follow the picked end. The
  component and its options (`options`, all of them together) follow the wall
  of the welded end that is picked (mitcad#7429); after **Place** they are no
  longer by hand, so that the next one follows the wall again.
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
  Shift+click places at once.
- **To** (a pipe on a target) shows the dots of the ends on the pipe's axis
  that face it. A typed Length and To exclude each other; clearing To brings
  the typed length back.
- **After Place** the model's answer names the next end (`next`), and the
  panel picks it. Esc or Close ends the command.
- **F** over the view takes the next Connected End (`withViewKey` on a
  choice).

## Values

- **Rotate** steps by the answer's `rotate.step` and `rotate.fine`
  (`InputDef::withSteps`, the ring's `ringStep` and `ringFine`): 45° and 5°,
  between flanges one bolt hole. An angle typed between two holes shows the
  nearest whole hole once it is entered.
- **The depth** is one input whose label follows `depth.kind`. Empty is the
  component's own, shown as the field's automatic value. One typed for a
  joint is dropped when the kind changes.
- **Length** has an arrow at the pipe's free end and the component's limits.

## Tiles with names

Joint and Shape are choices with `withChoiceIcons` and `withChoiceNames`
(`framework/NamedIconTile.*`): the name under the icon, all tiles of one
size. `choiceRefused` gives the reason of a tile that cannot be chosen now;
the tile is dimmed and says it in its tooltip and to a screen reader. Tab
goes to the chosen tile, the arrow keys choose among those that can be
chosen. Joints beyond the first four show once a library has a component of
them (`withChoiceOffered`).

## When the group is shown

`cloud/PipingLibraries.*`, one for the application: a piping library for
subscribers is on this computer (`library_piping`) or MitCad Cloud lets the
account download one (`piping_libraries`). Else the command is withheld
(`CommandDef::withheld`, `CommandLayoutStore::setWithheld`): on no toolbar,
in no menu, in no list of commands, and nothing says so. It follows sign-in,
sign-out and every library got or removed; the last answers are kept in the
settings (`libraryBrowser/pipingHere`, `libraryBrowser/pipingOffered`, the
second for its account alone), so it is there at once at the next start and
offline. A library that has only versions for a newer MitCad does not count.
The JSON commands do not ask for it.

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

## Logs

| Line | When |
|---|---|
| `Piping libraries here: <ids> (<n> design(s) read)`, `Piping libraries offered: <n>`, `Piping: shown` (`hidden`) | what decides about the group |
| `Piping opened: <n> material(s), <n> end(s) in the design, <n> library design(s) read` | the panel opened |
| `Panel Piping dimmed joint: Welded \| Flanged` | the tiles that cannot be chosen now |
| `Piping: moved to the nearest possible: joint, …` | choices that were not possible |
| `Inspect Piping: <material>, <joint>, <shape>, size <size>: <component> of <library> by <end> on <component> <end>, rotate <degrees>, <depth kind> <mm>, length <mm> to an end` | the preview |
| `Piping: F steps Connected End to <end>` | the key over the view |
| `Piping placed <name> (<occurrence>): …`, `Piping flange set: …`, `Piping weld seams: <n>`, `Piping warnings: …` | placed |
| `Piping: next end <component> <end>`, `Piping: no next end` | where the line goes on |
| `Piping edits <name>: …`, `Piping changed <name> (<occurrence>): …` | the edit |

## Tests

- `app.ui-build-piping` (on Windows `app.ui-windows-build-piping`, on macOS
  `app.ui-macos-build-piping`) with
  `tools/ui-scripts/build-piping.mitcad-ui` and the test library of
  `tools/ui-scripts/piping`, which `tools/ui-piping-lib.sh` makes.
- `cli.piping`: a line in each joint with the real kernel.
- `app.unit`: `named_icon_tile`, `value_step`, `command_layout` (withheld
  commands).
- `tools/ui-build-piping-look.sh <dir>`: pictures of the panel's states in
  both layouts, on both themes and with large text.
