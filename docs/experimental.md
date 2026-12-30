# Unfinished features and `--experimental`

A feature can go into MitCad before it is finished. Until it is made public,
MitCad shows nothing of it, and `mitcad --experimental` shows it (mitcad#7998).
One option shows every unfinished feature at once. There is no preference and
no other switch.

## The list

`UNFINISHED` in `core/appinfo/src/unfinished.rs` is the one list, a row for each
feature:

| Field | What it names |
|---|---|
| `id` | the feature, in the code, the marks and the log |
| `own_rule` | true for a feature that has its own rule for when it shows: without the option that rule stands, with it the feature always shows |
| `ui_commands` | the application's commands |
| `tabs` | the toolbar's tabs, by layout name |
| `study_kinds` | the kinds of simulation studies |
| `api_commands`, `api_queries` | the commands and queries of the JSON API |
| `api_fields` | the fields only it has in the commands of simulation studies |

In the list now:

- `loudspeaker`: the loudspeaker studies and the driver data of components.
- `piping`: Piping, with its own rule. Without the option it shows when a
  piping library is at hand ([its notes](../app/command-notes/piping.md)).

**A new row hides a feature, and taking the row out makes it public.** What else
goes with it, so that nothing is left behind:

- its parts of the API reference are between the lines
  `<!-- unfinished: <id> -->` and `<!-- /unfinished -->`;
- its chapter of the user guide is in `docs/user-guide/experimental/`, linked
  from no other chapter. To make it public, move the text into the chapter it
  belongs to;
- its UI and CLI tests start MitCad with `--experimental`;
- the release notes do not name it.

## What the list hides

The program says once at its start whether it was given the option
(`unfinished::start`): the application in `app/main.cpp`, `mitcad-cli` in its
`main`. Everything below asks the list. A library that no program has told
anything, as in the unit tests, hides nothing.

- **The toolbar**: `CommandLayoutStore::apply` takes the tabs and the commands
  out of the layout, and `Ribbon` its tabs out of the menus of tabs.
- **Commands**: `CommandRegistry::withholdUnfinished` withholds them as Piping is
  withheld. They are in no menu, not in the command search, not in Keyboard
  Shortcuts or its overview, and no key starts them. A key the user gave one of
  them stays in the settings.
- **Study kinds**: New Study, its words in the command search and the reasons why
  a command is off leave them out (`MainWindowSimulate.cpp`).
- **Context menus**: an entry that opens a hidden command asks
  `unfinished::commandHidden`.
- **The API**: `core/model-api/src/unfinished.rs` refuses the commands, the
  queries, the kinds and the fields: "… is not available in this version of
  MitCad". A refusal that lists the known names leaves the hidden ones out.
- **Agents**: the lists of commands, queries, schemas and purposes, and the
  reference (`mitcad_mcp`), for the application's assistants and for
  `mitcad-cli mcp`. The published API reference is made without the option.
- **`mitcad-cli`**: `mitcad-cli --experimental <command>`, the option first. The
  usage names what it adds only with it.

The list says nothing of texts: every text of an unfinished feature is
translated like any other.

## A design that uses one

The file keeps all of it: opening, changing, copying, undoing and saving a design
never touch it. A simulation study of a hidden kind is in the Browser as
"Loudspeaker1 (cannot be opened here)", and can only be deleted.
`simulation_studies` gives its `name`, `identity`, `available` (false) and `why`.
An exported script leaves it out and says so.

## Starting it

- `mitcad --experimental`, also with a file: `mitcad --experimental part.mitcad`.
  The title of each window says *Experimental* after the version, and the log
  says `Experimental: on` or `Experimental: off, hidden: …`.
- **MitCad is already running.** On Windows and Linux every start with a file is
  a program of its own, so the new window has the features and the windows
  already open stay as they are. Only a `mitcad://` link is handed to a running
  MitCad; with `--experimental` it is not, and the new program opens it. A link
  opened without the option still goes to the program that runs.
- On macOS, the system hands a file to the running MitCad and leaves the option
  out. `open -n -a MitCad --args --experimental` starts a second one.
- A restart that MitCad offers keeps the option.

## Tests

`core/appinfo/src/unfinished.rs` (the list), `unfinished_7998_tests.rs` in
`core/model-tests/links` (the API and the design), `core/mcp/src/unfinished_tests.rs`
(what agents are told), `cli.experimental` (`mitcad-cli` and its MCP server) and
`ui-experimental` with its Docked twin (the application without and with the
option). In a Rust test, `mitcad_appinfo::unfinished::testing::started` runs a
piece of it as a program with or without the option.
